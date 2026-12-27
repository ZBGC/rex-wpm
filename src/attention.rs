//! Live Rex attention board tracker powered by `rexkit::api` and `rexkit::osc`.

use rexkit::api::{FocusBlockRequest, PaneAttention, RexClient};
use rexkit::osc::StatusState;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Snapshot of coding agents across Rex sessions/hosts.
#[derive(Debug, Clone, Default)]
pub struct AttentionBoard {
    panes: BTreeMap<String, PaneAttention>,
    connected: bool,
}

impl AttentionBoard {
    /// Creates an empty offline board.
    pub const fn new() -> Self {
        Self {
            panes: BTreeMap::new(),
            connected: false,
        }
    }

    /// Creates a realistic demo board for VHS recordings and offline previews.
    pub fn demo() -> Self {
        let mut panes = BTreeMap::new();
        panes.insert(
            "block:claude-01".to_owned(),
            PaneAttention {
                block_id: "block:claude-01".to_owned(),
                session_id: Some("session:main".to_owned()),
                label: Some("claude".to_owned()),
                app: Some("claude-code".to_owned()),
                state: "working".to_owned(),
                message: Some("Running cargo test --workspace".to_owned()),
            },
        );
        panes.insert(
            "block:agy-02".to_owned(),
            PaneAttention {
                block_id: "block:agy-02".to_owned(),
                session_id: Some("session:main".to_owned()),
                label: Some("agy".to_owned()),
                app: Some("antigravity".to_owned()),
                state: "blocked".to_owned(),
                message: Some("Approve PR draft for rexkit?".to_owned()),
            },
        );
        Self {
            panes,
            connected: true,
        }
    }

    /// Updates or removes a pane entry from an incoming Rex event.
    pub fn upsert(&mut self, attention: PaneAttention) {
        self.connected = true;
        if attention.status_state() == Some(StatusState::Clear) {
            self.panes.remove(&attention.block_id);
        } else {
            self.panes.insert(attention.block_id.clone(), attention);
        }
    }

    /// Marks the board as connected to a live Rex event stream.
    pub const fn set_connected(&mut self, connected: bool) {
        self.connected = connected;
    }

    /// Returns whether a live Rex server event stream is attached.
    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    /// Count of panes currently in `working` state.
    pub fn working_count(&self) -> usize {
        self.panes
            .values()
            .filter(|p| p.status_state() == Some(StatusState::Working))
            .count()
    }

    /// Count of panes currently waiting on human attention (`blocked`, `error`, `done`).
    pub fn attention_count(&self) -> usize {
        self.panes.values().filter(|p| p.needs_attention()).count()
    }

    /// Returns the highest-priority pane needing attention (`blocked` > `error` > `done`).
    pub fn top_alert(&self) -> Option<&PaneAttention> {
        self.panes
            .values()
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

/// Spawns a background task subscribing to `rex events --json` and updating `board`.
pub fn spawn_rex_watcher(board: Arc<Mutex<AttentionBoard>>) {
    let client = RexClient::from_env();
    let Ok(mut rx) = client.subscribe_events() else {
        return;
    };
    if let Ok(mut guard) = board.lock() {
        guard.set_connected(true);
    }
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            if let Some(att) = event.as_pane_attention() {
                if let Ok(mut guard) = board.lock() {
                    guard.upsert(att);
                }
            }
        }
    });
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
