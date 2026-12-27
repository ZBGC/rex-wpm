//! Live Rex attention board tracker powered by `rexkit::api` and `rexkit::osc`.

use rexkit::api::{FocusBlockRequest, PaneAttention, RexClient};
use rexkit::osc::StatusState;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::sleep;

/// Name this program reports its own status with.
pub const APP: &str = "rex-wpm";

/// Snapshot of coding agents across Rex sessions/hosts.
#[derive(Debug, Clone, Default)]
pub struct AttentionBoard {
    panes: Vec<PaneAttention>,
    connected: bool,
}

impl AttentionBoard {
    /// Creates an empty offline board.
    pub const fn new() -> Self {
        Self {
            panes: Vec::new(),
            connected: false,
        }
    }

    /// Creates a realistic demo board for VHS recordings and offline previews.
    pub fn demo() -> Self {
        let panes = vec![
            PaneAttention {
                block_id: "block:claude-01".to_owned(),
                session_id: Some("session:main".to_owned()),
                label: Some("claude".to_owned()),
                app: Some("claude-code".to_owned()),
                state: "working".to_owned(),
                message: Some("Running cargo test --workspace".to_owned()),
            },
            PaneAttention {
                block_id: "block:agy-02".to_owned(),
                session_id: Some("session:main".to_owned()),
                label: Some("agy".to_owned()),
                app: Some("antigravity".to_owned()),
                state: "blocked".to_owned(),
                message: Some("Approve PR draft for rexkit?".to_owned()),
            },
        ];
        Self {
            panes,
            connected: true,
        }
    }

    /// Creates a board from the latest statuses. This program's own is left out.
    fn live(statuses: Vec<PaneAttention>) -> Self {
        Self {
            panes: statuses
                .into_iter()
                .filter(|p| p.app.as_deref() != Some(APP))
                .collect(),
            connected: true,
        }
    }

    /// Every program's state.
    pub fn states(&self) -> impl Iterator<Item = &str> {
        self.panes.iter().map(|p| p.state.as_str())
    }

    /// Returns whether a live Rex server event stream is attached.
    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    /// Count of panes currently in `working` state.
    pub fn working_count(&self) -> usize {
        self.panes
            .iter()
            .filter(|p| p.status_state() == Some(StatusState::Working))
            .count()
    }

    /// Count of panes currently waiting on human attention (`blocked`, `error`, `done`).
    pub fn attention_count(&self) -> usize {
        self.panes.iter().filter(|p| p.needs_attention()).count()
    }

    /// Returns the highest-priority pane needing attention (`blocked` > `error` > `done`).
    pub fn top_alert(&self) -> Option<&PaneAttention> {
        self.panes
            .iter()
            .filter(|p| p.needs_attention())
            .min_by_key(|p| match p.status_state() {
                Some(StatusState::Blocked) => 0,
                Some(StatusState::Error) => 1,
                Some(StatusState::Done) => 2,
                _ => 3,
            })
    }

    /// One-line summary suitable for the top status bar.
    pub fn summary_line(&self) -> String {
        if !self.connected {
            return "Standalone mode (connect inside Rex for live agent attention)".to_owned();
        }
        let working = self.working_count();
        let waiting = self.attention_count();
        self.top_alert().map_or_else(
            || format!("REX LIVE · {working} working · 0 waiting · all agents humming"),
            |alert| {
                let who = alert
                    .app
                    .as_deref()
                    .or(alert.label.as_deref())
                    .unwrap_or(&alert.block_id);
                let msg = alert.message.as_deref().unwrap_or("needs your attention");
                format!(
                    "REX ATTENTION · {working} working · {waiting} waiting — [{who}: {msg}] (Ctrl+J to jump)"
                )
            },
        )
    }
}

/// Starts a task that updates `board` with every program's status each second.
pub fn spawn_rex_watcher(board: Arc<Mutex<AttentionBoard>>) {
    let client = RexClient::from_env();
    tokio::spawn(async move {
        loop {
            let latest = client
                .program_statuses()
                .await
                .map_or_else(|_| AttentionBoard::new(), AttentionBoard::live);
            if let Ok(mut guard) = board.lock() {
                *guard = latest;
            }
            sleep(Duration::from_secs(1)).await;
        }
    });
}

/// How long no agent may be working before they count as finished, in milliseconds. One check can
/// miss an agent, so this covers more than one.
const QUIET_MS: u64 = 2000;

/// Works out when the coding agents have finished, for [`crate::prompts::PromptMode::Agents`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentWatch {
    working: usize,
    blocked: usize,
    /// When the last agent was first seen to have stopped, in Unix milliseconds.
    quiet_since: Option<u64>,
}

impl AgentWatch {
    /// Takes every program's current state, and returns whether no agent is working any more. An
    /// agent that waits for the user has stopped.
    pub fn update<'a>(&mut self, states: impl Iterator<Item = &'a str>, now_ms: u64) -> bool {
        (self.working, self.blocked) = (0, 0);
        for state in states {
            match StatusState::parse(state) {
                Some(StatusState::Working) => self.working += 1,
                Some(StatusState::Blocked) => self.blocked += 1,
                _ => {}
            }
        }
        if self.working > 0 {
            self.quiet_since = None;
            return false;
        }
        let since = *self.quiet_since.get_or_insert(now_ms);
        now_ms.saturating_sub(since) >= QUIET_MS
    }

    /// Whether an agent is working, so that a sprint that lasts until they finish can start.
    pub const fn is_working(&self) -> bool {
        self.working > 0
    }

    /// What the sprint is waiting for.
    pub fn summary(&self) -> String {
        match (self.working, self.blocked) {
            (0, 0) => "No agent is working".to_owned(),
            (0, n) => format!("{} waiting for you", agents(n)),
            (n, 0) => format!("{} working", agents(n)),
            (n, m) => format!("{} working · {m} waiting for you", agents(n)),
        }
    }
}

fn agents(count: usize) -> String {
    format!("{count} agent{}", if count == 1 { "" } else { "s" })
}

/// Jumps Rex focus to the given pane using `rexkit::api::RexClient`.
pub async fn jump_to_pane(pane: &PaneAttention) -> bool {
    let client = RexClient::from_env();
    client
        .focus_block(&FocusBlockRequest {
            session_id: pane.session_id.clone(),
            block_id: pane.block_id.clone(),
        })
        .await
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_have_finished_once_none_works_for_a_while() {
        let mut watch = AgentWatch::default();
        assert!(!watch.update(["working", "working"].into_iter(), 0));
        assert!(!watch.update(["done", "working"].into_iter(), 9000));
        assert!(watch.is_working());
        // One check that misses the agent isn't enough.
        assert!(!watch.update(std::iter::empty(), 10_000));
        assert!(!watch.update(std::iter::once("working"), 11_000));
        assert!(!watch.update(["done", "blocked"].into_iter(), 12_000));
        assert!(watch.update(["done", "blocked"].into_iter(), 14_000));
        assert_eq!(watch.summary(), "1 agent waiting for you");
        // It stays true, so a sprint that starts late ends too.
        assert!(watch.update(std::iter::once("done"), 15_000));
    }
}
