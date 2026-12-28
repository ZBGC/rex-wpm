//! Core pure-Rust typing test engine with live WPM, accuracy, sparkline, and pause/resume.

use crate::prompts::{generate_prompt, sample_words, PromptMode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Visual state of a single character in the target prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharState {
    /// Typed accurately.
    Correct,
    /// Typed with a mismatch.
    Incorrect,
    /// Current cursor position awaiting input.
    Cursor,
    /// Not yet reached.
    Pending,
}

/// Summary metrics for a completed or active sprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SprintSummary {
    /// Mode used for the sprint.
    pub mode: PromptMode,
    /// Net words per minute (correct chars / 5 / minutes).
    pub wpm: f64,
    /// Raw words per minute (all keystrokes / 5 / minutes).
    pub raw_wpm: f64,
    /// Accuracy percentage (`0.0..=100.0`).
    pub accuracy: f64,
    /// Longest consecutive correct character streak.
    pub best_streak: usize,
    /// Elapsed active milliseconds (excluding pauses).
    pub elapsed_ms: u64,
    /// Per-second WPM snapshots for sparkline rendering.
    pub wpm_samples: Vec<u16>,
    /// Missed target characters mapped to miss count.
    pub missed_keys: BTreeMap<char, u32>,
}

impl SprintSummary {
    /// Where this speed stands among other people's, such as `top 9% of typists`.
    pub fn rank(&self) -> Option<String> {
        // People in the study typed prose, so code and lines of a repository don't compare.
        let prose = matches!(
            self.mode,
            PromptMode::Words15 | PromptMode::Words60 | PromptMode::Agents
        );
        prose
            .then(|| crate::rank::rank(self.wpm, self.accuracy, self.elapsed_ms))
            .flatten()
    }
}

/// Stateful typing test session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingEngine {
    mode: PromptMode,
    target: Vec<char>,
    typed: Vec<char>,
    started: bool,
    paused: bool,
    finished: bool,
    elapsed_ms: u64,
    total_keystrokes: usize,
    correct_keystrokes: usize,
    current_streak: usize,
    best_streak: usize,
    last_sample_sec: u64,
    wpm_samples: Vec<u16>,
    missed_keys: BTreeMap<char, u32>,
}

impl TypingEngine {
    /// Creates a new typing sprint for `mode`.
    pub fn new(mode: PromptMode, seed: u64, repo_root: Option<&Path>) -> Self {
        let prompt = generate_prompt(mode, seed, repo_root);
        Self::from_prompt(mode, &prompt)
    }

    /// Creates a sprint with an explicit prompt string (useful for tests).
    pub fn from_prompt(mode: PromptMode, prompt: &str) -> Self {
        Self {
            mode,
            target: prompt.chars().collect(),
            typed: Vec::with_capacity(prompt.len()),
            started: false,
            paused: false,
            finished: false,
            elapsed_ms: 0,
            total_keystrokes: 0,
            correct_keystrokes: 0,
            current_streak: 0,
            best_streak: 0,
            last_sample_sec: 0,
            wpm_samples: Vec::new(),
            missed_keys: BTreeMap::new(),
        }
    }

    /// Active prompt mode.
    pub const fn mode(&self) -> PromptMode {
        self.mode
    }

    /// Returns whether the user has typed at least one character.
    pub const fn is_started(&self) -> bool {
        self.started
    }

    /// Returns whether the timer is currently paused (e.g. while checking a Rex agent).
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Returns whether the sprint has completed.
    pub const fn is_finished(&self) -> bool {
        self.finished
    }

    /// Active elapsed time in milliseconds.
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Remaining seconds for time-boxed modes, if any.
    pub fn remaining_secs(&self) -> Option<u64> {
        let limit = self.mode.time_limit_secs()?;
        let elapsed_secs = self.elapsed_ms / 1000;
        Some(limit.saturating_sub(elapsed_secs))
    }

    /// Ends the sprint now, if it has started.
    pub const fn finish(&mut self) {
        if self.started {
            self.finished = true;
        }
    }

    /// Current correct character streak.
    pub const fn current_streak(&self) -> usize {
        self.current_streak
    }

    /// Pauses the sprint timer (preserving progress when jumping to a Rex agent pane).
    pub const fn pause(&mut self) {
        if self.started && !self.finished {
            self.paused = true;
        }
    }

    /// Resumes a paused sprint.
    pub const fn resume(&mut self) {
        if !self.finished {
            self.paused = false;
        }
    }

    /// Advances the active timer by `delta_ms` and records per-second WPM samples.
    pub fn tick(&mut self, delta_ms: u64) {
        if !self.started || self.paused || self.finished {
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);

        let sec = self.elapsed_ms / 1000;
        if sec > self.last_sample_sec {
            self.last_sample_sec = sec;
            let sample = self.net_wpm().round().clamp(0.0, f64::from(u16::MAX)) as u16;
            self.wpm_samples.push(sample);
        }

        if let Some(limit_secs) = self.mode.time_limit_secs() {
            if self.elapsed_ms >= limit_secs.saturating_mul(1000) {
                self.finished = true;
            }
        }
    }

    /// Processes a typed character.
    pub fn push_char(&mut self, ch: char) {
        if self.finished {
            return;
        }
        if self.paused {
            self.paused = false;
        }
        if !self.started {
            self.started = true;
        }

        let pos = self.typed.len();
        if pos >= self.target.len() {
            self.finished = true;
            return;
        }

        let expected = self.target[pos];
        self.typed.push(ch);
        self.total_keystrokes = self.total_keystrokes.saturating_add(1);

        if ch == expected {
            self.correct_keystrokes = self.correct_keystrokes.saturating_add(1);
            self.current_streak = self.current_streak.saturating_add(1);
            if self.current_streak > self.best_streak {
                self.best_streak = self.current_streak;
            }
        } else {
            self.current_streak = 0;
            *self.missed_keys.entry(expected).or_insert(0) += 1;
        }

        if self.mode == PromptMode::Agents {
            self.extend_target();
        }
        if self.typed.len() >= self.target.len() {
            self.finished = true;
        }
    }

    /// Adds words before the typist runs out, since only the agents end this mode.
    fn extend_target(&mut self) {
        const AHEAD: usize = 200;
        if self.target.len() - self.typed.len() < AHEAD {
            self.target.push(' ');
            let words = sample_words(self.target.len() as u64, 60);
            self.target.extend(words.chars());
        }
    }

    /// Deletes the most recently typed character.
    pub fn backspace(&mut self) {
        if self.finished || self.paused {
            return;
        }
        self.typed.pop();
    }

    /// Returns the visual state of each character in the prompt.
    pub fn char_states(&self) -> Vec<(char, CharState)> {
        let cursor = self.typed.len();
        self.target
            .iter()
            .enumerate()
            .map(|(i, &ch)| {
                let state = if i < self.typed.len() {
                    if self.typed[i] == ch {
                        CharState::Correct
                    } else {
                        CharState::Incorrect
                    }
                } else if i == cursor && !self.finished {
                    CharState::Cursor
                } else {
                    CharState::Pending
                };
                (ch, state)
            })
            .collect()
    }

    /// Counts currently matching characters in `typed`.
    pub fn correct_chars_now(&self) -> usize {
        self.typed
            .iter()
            .zip(self.target.iter())
            .filter(|(a, b)| a == b)
            .count()
    }

    /// Net WPM based on currently correct characters.
    pub fn net_wpm(&self) -> f64 {
        let mins = self.elapsed_ms as f64 / 60_000.0;
        if mins <= 0.0001 {
            return 0.0;
        }
        (self.correct_chars_now() as f64 / 5.0) / mins
    }

    /// Raw WPM based on all keystrokes.
    pub fn raw_wpm(&self) -> f64 {
        let mins = self.elapsed_ms as f64 / 60_000.0;
        if mins <= 0.0001 {
            return 0.0;
        }
        (self.total_keystrokes as f64 / 5.0) / mins
    }

    /// Typing accuracy percentage (`0.0..=100.0`).
    pub fn accuracy(&self) -> f64 {
        if self.total_keystrokes == 0 {
            return 100.0;
        }
        (self.correct_keystrokes as f64 / self.total_keystrokes as f64) * 100.0
    }

    /// Progress fraction (`0.0..=1.0`).
    pub fn progress(&self) -> f64 {
        if self.mode == PromptMode::Agents {
            return 0.0;
        }
        if let Some(limit) = self.mode.time_limit_secs() {
            let denom = (limit.saturating_mul(1000)) as f64;
            if denom > 0.0 {
                return (self.elapsed_ms as f64 / denom).clamp(0.0, 1.0);
            }
        }
        if self.target.is_empty() {
            return 1.0;
        }
        (self.typed.len() as f64 / self.target.len() as f64).clamp(0.0, 1.0)
    }

    /// Builds a [`SprintSummary`] snapshot of the current session.
    pub fn summary(&self) -> SprintSummary {
        SprintSummary {
            mode: self.mode,
            wpm: self.net_wpm(),
            raw_wpm: self.raw_wpm(),
            accuracy: self.accuracy(),
            best_streak: self.best_streak,
            elapsed_ms: self.elapsed_ms,
            wpm_samples: self.wpm_samples.clone(),
            missed_keys: self.missed_keys.clone(),
        }
    }
}

/// Splits a prompt into rows of at most `width` characters, at spaces, and returns up to `height`
/// of them. They start at the row before the cursor's, so that the cursor is always in view.
pub fn visible_rows(
    states: &[(char, CharState)],
    width: usize,
    height: usize,
) -> Vec<&[(char, CharState)]> {
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut rest = states;
    while !rest.is_empty() {
        let row = if rest.len() <= width {
            rest.len()
        } else {
            let space = rest[..width].iter().rposition(|&(ch, _)| ch == ' ');
            space.map_or(width, |at| at + 1)
        };
        let (head, tail) = rest.split_at(row);
        rows.push(head);
        rest = tail;
    }
    let cursor = rows
        .iter()
        .position(|row| row.iter().any(|&(_, state)| state == CharState::Cursor))
        .unwrap_or_else(|| rows.len().saturating_sub(1));
    let context = usize::from(height > 1);
    let last_start = rows.len().saturating_sub(height);
    let start = cursor.saturating_sub(context).min(last_start);
    rows.into_iter().skip(start).take(height).collect()
}

/// Renders a slice of WPM samples as a compact Unicode sparkline (`▁▂▃▄▅▆▇█`).
pub fn render_sparkline(samples: &[u16]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    if samples.is_empty() {
        return "────────".to_owned();
    }
    let max = samples.iter().copied().max().unwrap_or(1).max(1);
    samples
        .iter()
        .map(|&v| {
            let idx = ((u32::from(v) * 7) / u32::from(max)).min(7) as usize;
            BARS[idx]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_wpm_accuracy_and_finishes_on_last_char() {
        let mut engine = TypingEngine::from_prompt(PromptMode::CodeRust, "let x = 1;");
        for ch in "let x = 1;".chars() {
            engine.push_char(ch);
            engine.tick(100);
        }
        assert!(engine.is_finished());
        assert!((engine.accuracy() - 100.0).abs() < f64::EPSILON);
        assert!(engine.net_wpm() > 100.0);
        assert_eq!(engine.summary().best_streak, 10);
    }

    #[test]
    fn pause_freezes_timer_and_tracks_missed_keys() {
        let mut engine = TypingEngine::from_prompt(PromptMode::Words15, "rust");
        engine.push_char('r');
        engine.push_char('x');
        engine.tick(1000);
        engine.pause();
        engine.tick(5000);
        assert_eq!(engine.elapsed_ms(), 1000);
        assert_eq!(engine.summary().missed_keys.get(&'u'), Some(&1));
    }

    #[test]
    fn agents_mode_never_runs_out_of_words() {
        let mut engine = TypingEngine::new(PromptMode::Agents, 1, None);
        for _ in 0..3000 {
            engine.push_char('x');
        }
        assert!(!engine.is_finished());
        engine.finish();
        assert!(engine.is_finished());
    }

    #[test]
    fn rows_break_at_spaces_and_follow_the_cursor() {
        let mut engine = TypingEngine::from_prompt(PromptMode::CodeRust, "aa bb cc dd ee");
        let text = |engine: &TypingEngine| -> Vec<String> {
            visible_rows(&engine.char_states(), 7, 2)
                .iter()
                .map(|row| row.iter().map(|&(ch, _)| ch).collect())
                .collect()
        };
        assert_eq!(text(&engine), ["aa bb ", "cc dd "]);
        for ch in "aa bb cc dd ".chars() {
            engine.push_char(ch);
        }
        assert_eq!(text(&engine), ["cc dd ", "ee"]);
    }

    #[test]
    fn sparkline_renders_expected_length() {
        let spark = render_sparkline(&[40, 60, 80, 100, 90]);
        assert_eq!(spark.chars().count(), 5);
    }
}
