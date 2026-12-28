//! Native Rex `1.1.0-preview.2+` custom non-terminal block implementation powered by `rex-block`.

use crate::attention::{AgentWatch, APP};
use crate::engine::{render_sparkline, visible_rows, CharState, TypingEngine};
use crate::prompts::PromptMode;
use crate::stats::StatsStore;
use rexkit::block::{
    AgentStatus, BlockMethodSpec, BlockSpec, Frame, KeyEvent, RexBlock, Span, Style,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Custom non-terminal Rex block hosting [`TypingEngine`] with persistent state and callable methods.
pub struct WpmBlock {
    engine: TypingEngine,
    stats: StatsStore,
    seed: u64,
    recorded_finish: bool,
    clock_ms: u64,
    watch: AgentWatch,
}

/// Everything about a sprint. Rex runs a new process for each event, so all of it is saved.
#[derive(Serialize, Deserialize)]
struct Saved {
    engine: TypingEngine,
    seed: u64,
    recorded_finish: bool,
    /// When the engine's timer last advanced, in Unix milliseconds.
    clock_ms: u64,
    #[serde(default)]
    watch: AgentWatch,
}

impl WpmBlock {
    /// Creates a new custom block instance.
    pub fn new() -> Self {
        let seed = now_seed();
        Self {
            engine: TypingEngine::new(PromptMode::Words15, seed, None),
            stats: StatsStore::load(),
            seed,
            recorded_finish: false,
            clock_ms: now_ms(),
            watch: AgentWatch::default(),
        }
    }

    /// Advances the engine's timer to now, and records the sprint if that or a key finished it.
    fn catch_up(&mut self) {
        let now = now_ms();
        self.engine.tick(now.saturating_sub(self.clock_ms));
        self.clock_ms = now;
        self.record_finish();
    }

    fn record_finish(&mut self) {
        if self.engine.is_finished() && !self.recorded_finish {
            self.stats.record(&self.engine.summary());
            self.recorded_finish = true;
        }
    }

    fn restart(&mut self, mode: PromptMode) {
        self.seed = self.seed.wrapping_add(1);
        self.engine = TypingEngine::new(mode, self.seed, None);
        self.recorded_finish = false;
    }

    /// Static [`BlockSpec`] used both at runtime and for `--emit-lua`.
    pub fn block_spec() -> BlockSpec {
        let mut start_args = BTreeMap::new();
        start_args.insert("mode".to_owned(), "string?".to_owned());

        let mut mode_args = BTreeMap::new();
        mode_args.insert("mode".to_owned(), "string".to_owned());

        BlockSpec {
            flavor: "dev.rexrs.wpm".to_owned(),
            plugin_name: "rex_wpm".to_owned(),
            action_name: "rex_wpm_open".to_owned(),
            title: "Rex WPM".to_owned(),
            category: "Games".to_owned(),
            keywords: "wpm typing test speed monkeytype break".to_owned(),
            description: "Attention-aware WPM typing test block for while coding agents run."
                .to_owned(),
            binary_name: "rex-wpm".to_owned(),
            daemon_args: vec!["--block-daemon".to_owned()],
            methods: vec![
                BlockMethodSpec {
                    name: "start".to_owned(),
                    description: "Start a fresh typing sprint (optional mode: words-15, words-60, agents, rust, code, repo).".to_owned(),
                    args: start_args,
                    keys: Some("Tab".to_owned()),
                },
                BlockMethodSpec {
                    name: "mode".to_owned(),
                    description: "Switch typing mode (words-15, words-60, agents, rust, code, repo)."
                        .to_owned(),
                    args: mode_args,
                    keys: None,
                },
                BlockMethodSpec {
                    name: "pause".to_owned(),
                    description: "Pause the current sprint timer.".to_owned(),
                    args: BTreeMap::new(),
                    keys: None,
                },
                BlockMethodSpec {
                    name: "resume".to_owned(),
                    description: "Resume a paused sprint timer.".to_owned(),
                    args: BTreeMap::new(),
                    keys: None,
                },
                BlockMethodSpec {
                    name: "stats".to_owned(),
                    description: "Return live sprint metrics and personal bests as JSON."
                        .to_owned(),
                    args: BTreeMap::new(),
                    keys: None,
                },
            ],
        }
    }
}

impl Default for WpmBlock {
    fn default() -> Self {
        Self::new()
    }
}

impl RexBlock for WpmBlock {
    fn spec(&self) -> BlockSpec {
        Self::block_spec()
    }

    fn on_init(&mut self, state: Option<Value>) {
        if let Some(saved) = state.and_then(|s| serde_json::from_value::<Saved>(s).ok()) {
            self.engine = saved.engine;
            self.seed = saved.seed;
            self.recorded_finish = saved.recorded_finish;
            self.clock_ms = saved.clock_ms;
            self.watch = saved.watch;
        }
    }

    fn render(&self, frame: &mut Frame) {
        let title_style = Style::plain().fg("#6fc28b").bold();
        let dim = Style::plain().dim();
        let correct_st = Style::plain().fg("#6fc28b");
        let wrong_st = Style::plain().fg("#ffffff").bg("#c2504a").bold();
        let cursor_st = Style::plain().fg("#0c1116").bg("#e0a050").bold();

        let timer = self.engine.remaining_secs().map_or_else(
            || format!("{:.1}s", self.engine.elapsed_ms() as f64 / 1000.0),
            |s| format!("{s}s left"),
        );
        let pb = self
            .stats
            .best_for(self.engine.mode().slug())
            .map_or_else(|| "—".to_owned(), |v| format!("{v:.0} WPM"));

        frame.print(
            2,
            1,
            vec![
                Span::styled("REX WPM", title_style),
                Span::styled(
                    format!(
                        "  ·  {}  ·  {:.0} WPM  ·  {:.1}% acc  ·  {}  ·  PB {}",
                        self.engine.mode().label(),
                        self.engine.net_wpm(),
                        self.engine.accuracy(),
                        timer,
                        pb
                    ),
                    dim.clone(),
                ),
            ],
        );

        let max_cols = usize::from(frame.width.saturating_sub(4)).max(20);
        let max_rows = usize::from(frame.height.saturating_sub(6)).max(1);
        let states = self.engine.char_states();
        let mut row: u16 = 3;
        for chunk in visible_rows(&states, max_cols, max_rows) {
            let spans: Vec<Span> = chunk
                .iter()
                .map(|&(ch, st)| {
                    let s = ch.to_string();
                    match st {
                        CharState::Correct => Span::styled(s, correct_st.clone()),
                        CharState::Incorrect => Span::styled(s, wrong_st.clone()),
                        CharState::Cursor => Span::styled(s, cursor_st.clone()),
                        CharState::Pending => Span::styled(s, dim.clone()),
                    }
                })
                .collect();
            frame.print(2, row, spans);
            row = row.saturating_add(1);
        }

        if self.engine.is_finished() {
            let summary = self.engine.summary();
            let spark = render_sparkline(&summary.wpm_samples);
            let done = if self.engine.mode() == PromptMode::Agents {
                "AGENTS FINISHED"
            } else {
                "DONE"
            };
            frame.print(
                2,
                frame.height.saturating_sub(2),
                vec![Span::styled(
                    format!(
                        "{} · {:.1} WPM{} · {:.1}% acc · raw {:.1} · streak {} · {}",
                        done,
                        summary.wpm,
                        summary
                            .rank()
                            .map_or_else(String::new, |rank| format!(" · {rank}")),
                        summary.accuracy,
                        summary.raw_wpm,
                        summary.best_streak,
                        spark
                    ),
                    Style::plain().fg("#6fc28b").bold(),
                )],
            );
        } else if self.engine.is_paused() {
            frame.print_styled(
                2,
                frame.height.saturating_sub(2),
                "PAUSED — start typing to resume",
                Style::plain().fg("#e0a050").bold(),
            );
        } else if self.engine.mode() == PromptMode::Agents {
            let hint = if self.engine.is_started() || self.watch.is_working() {
                "the sprint ends when they stop"
            } else {
                "start one first, or press Ctrl+M for another mode"
            };
            frame.print_styled(
                2,
                frame.height.saturating_sub(2),
                format!("{} · {hint}", self.watch.summary()),
                dim.clone(),
            );
        }

        frame.print_styled(
            2,
            frame.height,
            "Tab restart · Ctrl+M switch mode · Esc pause",
            dim,
        );
    }

    fn on_focus(&mut self, focused: bool) {
        if !focused {
            self.catch_up();
            self.engine.pause();
        }
    }

    fn on_key(&mut self, event: KeyEvent) {
        self.catch_up();
        if event.ctrl && event.key.eq_ignore_ascii_case("m") {
            let next = self.engine.mode().next();
            self.restart(next);
            return;
        }
        match event.key.as_str() {
            "Tab" => self.restart(self.engine.mode()),
            "Esc" | "Escape" => self.engine.pause(),
            "Backspace" => self.engine.backspace(),
            // There would be nothing to end this sprint.
            _ if self.engine.mode() == PromptMode::Agents
                && !self.engine.is_started()
                && !self.watch.is_working() => {}
            "Space" => {
                self.engine.push_char(' ');
            }
            s if s.chars().count() == 1 && !event.ctrl && !event.alt => {
                if let Some(ch) = s.chars().next() {
                    self.engine.push_char(ch);
                }
            }
            _ => {}
        }

        self.record_finish();
    }

    fn on_tick(&mut self, _elapsed_ms: u64) {
        self.catch_up();
    }

    fn on_agents(&mut self, agents: &[AgentStatus]) {
        let others = agents.iter().filter(|a| a.app.as_deref() != Some(APP));
        let states = others.map(|a| a.state.as_str());
        let stopped = self.watch.update(states, now_ms());
        if stopped && self.engine.mode() == PromptMode::Agents && !self.engine.is_finished() {
            self.catch_up();
            self.engine.finish();
            self.record_finish();
        }
    }

    fn on_method(&mut self, name: &str, args: Value) -> Result<Value, String> {
        self.catch_up();
        match name {
            "start" => {
                let mode = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(PromptMode::parse)
                    .unwrap_or_else(|| self.engine.mode());
                self.restart(mode);
                Ok(json!({ "started": true, "mode": mode.slug() }))
            }
            "mode" => {
                let raw = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing required 'mode' string".to_owned())?;
                let mode = PromptMode::parse(raw).ok_or_else(|| {
                    format!(
                        "unknown mode '{raw}' (use words-15, words-60, agents, rust, code, repo)"
                    )
                })?;
                self.restart(mode);
                Ok(json!({ "mode": mode.slug() }))
            }
            "pause" => {
                self.engine.pause();
                Ok(json!({ "paused": self.engine.is_paused() }))
            }
            "resume" => {
                self.engine.resume();
                Ok(json!({ "paused": self.engine.is_paused() }))
            }
            "stats" => Ok(json!({
                "current": self.engine.summary(),
                "rank": self.engine.is_finished().then(|| self.engine.summary().rank()).flatten(),
                "total_sprints": self.stats.total_sprints,
                "best_wpm_by_mode": self.stats.best_wpm_by_mode,
            })),
            _ => Err(format!("unknown method: {name}")),
        }
    }

    fn save_state(&self) -> Option<Value> {
        serde_json::to_value(Saved {
            engine: self.engine.clone(),
            seed: self.seed,
            recorded_finish: self.recorded_finish,
            clock_ms: self.clock_ms,
            watch: self.watch.clone(),
        })
        .ok()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn now_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(42, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str) -> KeyEvent {
        KeyEvent {
            key: key.to_owned(),
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    #[test]
    fn a_sprint_ends_when_the_agents_stop() {
        let status = |app: &str, state: &str| AgentStatus {
            app: Some(app.to_owned()),
            state: state.to_owned(),
            ..AgentStatus::default()
        };
        let mut block = WpmBlock::new();
        // Never recorded, so that the test leaves the user's stats alone.
        block.recorded_finish = true;
        block.engine = TypingEngine::new(PromptMode::Agents, 1, None);
        block.on_agents(&[status("claude-code", "working")]);
        block.on_key(key("a"));
        block.on_agents(&[status("claude-code", "working"), status(APP, "done")]);
        assert!(!block.engine.is_finished());
        let later = [status("claude-code", "done"), status(APP, "working")];
        block.on_agents(&later);
        assert!(!block.engine.is_finished());
        let mut watch = serde_json::to_value(&block.watch).expect("watch");
        watch["quiet_since"] = json!(now_ms() - 3000);
        block.watch = serde_json::from_value(watch).expect("watch");
        block.on_agents(&later);
        assert!(block.engine.is_finished());

        // Nothing would end a sprint without a working agent, so none starts.
        block.engine = TypingEngine::new(PromptMode::Agents, 2, None);
        block.on_key(key("a"));
        assert!(!block.engine.is_started());
    }

    #[test]
    fn a_finished_sprint_shows_where_you_stand() {
        let draw = |mode| {
            let mut block = WpmBlock::new();
            block.recorded_finish = true; // leaves the user's stats alone
            block.engine = TypingEngine::from_prompt(mode, &"a".repeat(126));
            for _ in 0..125 {
                block.engine.push_char('a');
            }
            block.engine.tick(15_000); // 25 words in 15 seconds
            block.engine.finish();
            let mut frame = Frame::new(100, 24);
            block.render(&mut frame);
            serde_json::to_string(&frame).expect("frame")
        };
        let shown = draw(PromptMode::Words15);
        assert!(shown.contains("100.0 WPM · top 2% of typists"), "{shown}");
        assert!(!draw(PromptMode::CodeRust).contains("typists"));
    }

    #[test]
    fn a_sprint_pauses_when_the_block_loses_focus() {
        let mut block = WpmBlock::new();
        block.engine = TypingEngine::from_prompt(PromptMode::CodeRust, "a b c");
        block.on_focus(false);
        assert!(!block.engine.is_paused(), "it hadn't started");
        block.on_key(key("a"));
        block.on_focus(false);
        block.on_focus(true);
        assert!(block.engine.is_paused());
        let paused_at = block.engine.elapsed_ms();
        block.clock_ms -= 5000;
        block.on_tick(250);
        assert_eq!(block.engine.elapsed_ms(), paused_at);
        block.on_key(key("Space"));
        assert!(!block.engine.is_paused());
    }

    #[test]
    fn a_sprint_continues_in_the_next_process() {
        let mut first = WpmBlock::new();
        first.engine = TypingEngine::from_prompt(PromptMode::CodeRust, "a b");
        first.on_key(key("a"));
        let mut state = first.save_state().expect("state");
        state["clock_ms"] = json!(now_ms() - 2000);

        let mut second = WpmBlock::new();
        second.on_init(Some(state));
        second.on_key(key("Space"));
        assert!(!second.engine.is_finished());
        assert_eq!(second.engine.correct_chars_now(), 2);
        assert!((2000..3000).contains(&second.engine.elapsed_ms()));
    }
}
