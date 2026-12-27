//! Standalone Ratatui TUI with live Rex agent attention bar and OSC 7501 emission.

use crate::attention::{jump_to_pane, spawn_rex_watcher, AgentWatch, AttentionBoard, APP};
use crate::engine::{render_sparkline, visible_rows, CharState, TypingEngine};
use crate::prompts::PromptMode;
use crate::stats::StatsStore;
use crossterm::event::{
    self, DisableFocusChange, EnableFocusChange, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Margin};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Gauge, Paragraph};
use ratatui::Terminal;
use rexkit::osc::{ProgramStatus, StatusState};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Runs the interactive Ratatui typing test inside any terminal or Rex pane.
pub async fn run_tui(
    initial_mode: PromptMode,
    demo_mode: bool,
    repo_root: Option<PathBuf>,
) -> io::Result<()> {
    let board = Arc::new(Mutex::new(if demo_mode {
        AttentionBoard::demo()
    } else {
        AttentionBoard::new()
    }));

    if !demo_mode {
        spawn_rex_watcher(Arc::clone(&board));
    }

    let _ = ProgramStatus::new(StatusState::Idle)
        .with_app(APP)
        .with_message("Ready for a typing sprint")
        .emit_to_stdout_if_tty();

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    stdout.execute(EnableFocusChange)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(7, |d| d.as_secs());
    let mut engine = TypingEngine::new(initial_mode, seed, repo_root.as_deref());
    let mut stats = StatsStore::load();
    let mut recorded_finish = false;
    let mut last_tick = Instant::now();
    let mut last_alert_count = 0usize;
    let mut watch = AgentWatch::default();

    let run_result: io::Result<()> = loop {
        let now = Instant::now();
        let delta_ms = now.duration_since(last_tick).as_millis() as u64;
        last_tick = now;
        engine.tick(delta_ms);

        let board_snapshot = board
            .lock()
            .map_or_else(|_| AttentionBoard::new(), |g| g.clone());

        let alerts_now = board_snapshot.attention_count();
        if !demo_mode
            && engine.mode() != PromptMode::Agents
            && alerts_now > last_alert_count
            && engine.is_started()
            && !engine.is_finished()
        {
            engine.pause();
        }
        last_alert_count = alerts_now;
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        if watch.update(board_snapshot.states(), now_ms) && engine.mode() == PromptMode::Agents {
            engine.finish();
        }

        if engine.is_finished() && !recorded_finish {
            let summary = engine.summary();
            stats.record(&summary);
            recorded_finish = true;
            let _ = ProgramStatus::new(StatusState::Done)
                .with_app(APP)
                .with_message(format!(
                    "{:.0} WPM · {:.1}% accuracy ({})",
                    summary.wpm,
                    summary.accuracy,
                    summary.mode.label()
                ))
                .emit_to_stdout_if_tty();
        }

        terminal.draw(|f| draw_ui(f, &engine, &stats, &board_snapshot))?;

        if event::poll(Duration::from_millis(50))? {
            let event = event::read()?;
            if event == Event::FocusLost {
                engine.pause();
            }
            if let Event::Key(key) = event {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    break Ok(());
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('j') {
                    if let Some(alert) = board_snapshot.top_alert() {
                        engine.pause();
                        let _ = jump_to_pane(alert).await;
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Esc => {
                        if engine.is_started() && !engine.is_paused() && !engine.is_finished() {
                            engine.pause();
                        } else {
                            break Ok(());
                        }
                    }
                    KeyCode::Tab => {
                        seed = seed.wrapping_add(1);
                        engine = TypingEngine::new(engine.mode(), seed, repo_root.as_deref());
                        recorded_finish = false;
                    }
                    KeyCode::F(1) => {
                        seed = seed.wrapping_add(1);
                        engine = TypingEngine::new(PromptMode::Words15, seed, repo_root.as_deref());
                        recorded_finish = false;
                    }
                    KeyCode::F(2) => {
                        seed = seed.wrapping_add(1);
                        engine = TypingEngine::new(PromptMode::Words60, seed, repo_root.as_deref());
                        recorded_finish = false;
                    }
                    KeyCode::F(3) => {
                        seed = seed.wrapping_add(1);
                        engine =
                            TypingEngine::new(PromptMode::CodeRust, seed, repo_root.as_deref());
                        recorded_finish = false;
                    }
                    KeyCode::F(4) => {
                        seed = seed.wrapping_add(1);
                        engine = TypingEngine::new(PromptMode::Repo, seed, repo_root.as_deref());
                        recorded_finish = false;
                    }
                    KeyCode::F(5) => {
                        seed = seed.wrapping_add(1);
                        engine = TypingEngine::new(PromptMode::Agents, seed, repo_root.as_deref());
                        recorded_finish = false;
                    }
                    KeyCode::Backspace => engine.backspace(),
                    // There would be nothing to end this sprint.
                    KeyCode::Char(_)
                        if engine.mode() == PromptMode::Agents
                            && !engine.is_started()
                            && !watch.is_working() => {}
                    KeyCode::Char(c)
                        if !key.modifiers.contains(KeyModifiers::CONTROL)
                            && !key.modifiers.contains(KeyModifiers::ALT) =>
                    {
                        let was_started = engine.is_started();
                        engine.push_char(c);
                        if !was_started && engine.is_started() {
                            let _ = ProgramStatus::new(StatusState::Working)
                                .with_app(APP)
                                .with_message(format!("Typing ({})", engine.mode().label()))
                                .emit_to_stdout_if_tty();
                        }
                    }
                    _ => {}
                }
            }
        }
    };

    let _ = ProgramStatus::new(StatusState::Clear)
        .with_app(APP)
        .emit_to_stdout_if_tty();
    disable_raw_mode()?;
    terminal.backend_mut().execute(DisableFocusChange)?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    run_result
}

fn draw_ui(
    f: &mut ratatui::Frame<'_>,
    engine: &TypingEngine,
    stats: &StatsStore,
    board: &AttentionBoard,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(7),
            Constraint::Length(4),
            Constraint::Length(2),
        ])
        .split(f.area());

    // 1. Rex Agent Attention Bar
    let has_alert = board.attention_count() > 0;
    let banner_color = if has_alert {
        Color::Yellow
    } else if board.is_connected() {
        Color::Green
    } else {
        Color::DarkGray
    };
    let attention = Paragraph::new(board.summary_line())
        .style(
            Style::default()
                .fg(banner_color)
                .add_modifier(Modifier::BOLD),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Rex Attention "),
        );
    f.render_widget(attention, chunks[0]);

    // 2. Live HUD + Progress Gauge
    let timer = engine.remaining_secs().map_or_else(
        || format!("{:.1}s", engine.elapsed_ms() as f64 / 1000.0),
        |s| format!("{s}s left"),
    );
    let pb = stats
        .best_for(engine.mode().slug())
        .map_or_else(|| "—".to_owned(), |v| format!("{v:.0} WPM"));
    let hud_label = format!(
        " {}  ·  {:.0} WPM  ·  {:.1}% acc  ·  streak {}  ·  {}  ·  PB {} ",
        engine.mode().label(),
        engine.net_wpm(),
        engine.accuracy(),
        engine.current_streak(),
        timer,
        pb
    );
    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::ALL).title(" rex-wpm "))
        .gauge_style(Style::default().fg(Color::Cyan).bg(Color::Black))
        .ratio(engine.progress())
        .label(hud_label);
    f.render_widget(gauge, chunks[1]);

    // 3. Typing Canvas
    let inner = chunks[2].inner(Margin::new(1, 1));
    let chars = engine.char_states();
    let lines: Vec<Line<'static>> = visible_rows(&chars, inner.width.into(), inner.height.into())
        .into_iter()
        .map(|row| {
            row.iter()
                .map(|&(ch, st)| {
                    let text = ch.to_string();
                    match st {
                        CharState::Correct => Span::styled(text, Style::default().fg(Color::Green)),
                        CharState::Incorrect => Span::styled(
                            text,
                            Style::default()
                                .fg(Color::White)
                                .bg(Color::Red)
                                .add_modifier(Modifier::BOLD),
                        ),
                        CharState::Cursor => Span::styled(
                            text,
                            Style::default()
                                .fg(Color::Black)
                                .bg(Color::Yellow)
                                .add_modifier(Modifier::BOLD),
                        ),
                        CharState::Pending => {
                            Span::styled(text, Style::default().fg(Color::DarkGray))
                        }
                    }
                })
                .collect()
        })
        .collect();

    let title = if engine.is_paused() {
        " PAUSED — type any character to resume ".to_owned()
    } else if engine.is_finished() {
        engine.summary().rank().map_or_else(
            || " SPRINT COMPLETE — press Tab for a new sprint ".to_owned(),
            |rank| format!(" SPRINT COMPLETE — {rank} — press Tab for a new sprint "),
        )
    } else {
        " Type below ".to_owned()
    };
    let canvas = Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title(title));
    f.render_widget(canvas, chunks[2]);

    // 4. Results / Sparkline / Weak Keys
    let summary = engine.summary();
    let spark = render_sparkline(&summary.wpm_samples);
    let weak = stats
        .top_weak_keys(4)
        .into_iter()
        .map(|(k, c)| format!("{k}({c})"))
        .collect::<Vec<_>>()
        .join("  ");
    let weak_display = if weak.is_empty() {
        "none yet".to_owned()
    } else {
        weak
    };
    let footer_lines = vec![
        Line::from(vec![
            Span::styled("WPM Trend: ", Style::default().fg(Color::DarkGray)),
            Span::styled(spark, Style::default().fg(Color::Cyan)),
            Span::styled(
                format!(
                    "   Raw: {:.0} WPM   Best Streak: {}",
                    summary.raw_wpm, summary.best_streak
                ),
                Style::default().fg(Color::Gray),
            ),
        ]),
        Line::from(vec![
            Span::styled("Weak Keys: ", Style::default().fg(Color::DarkGray)),
            Span::styled(weak_display, Style::default().fg(Color::Yellow)),
            Span::styled(
                format!("   Sprints: {}", stats.total_sprints),
                Style::default().fg(Color::DarkGray),
            ),
        ]),
    ];
    let stats_box = Paragraph::new(footer_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Session Analytics "),
    );
    f.render_widget(stats_box, chunks[3]);

    // 5. Key Hints
    let hints = Paragraph::new(
        " Tab restart · F1 15s · F2 60s · F3 Rust · F4 Repo · F5 agents · ^J jump · Esc quit ",
    )
    .style(Style::default().fg(Color::DarkGray));
    f.render_widget(hints, chunks[4]);
}
