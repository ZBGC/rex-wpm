//! Local persistent personal-best history and weak-key analytics.

use crate::engine::SprintSummary;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Persistent statistics stored on disk for the local user.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StatsStore {
    /// Total completed typing sprints.
    pub total_sprints: u64,
    /// Best WPM recorded per mode slug.
    pub best_wpm_by_mode: BTreeMap<String, f64>,
    /// Cumulative weak-key miss counts across runs.
    pub weak_keys: BTreeMap<String, u32>,
    /// Recent sprint summaries (capped to last 25).
    pub recent: Vec<SprintSummary>,
}

impl StatsStore {
    /// Resolves the platform-idiomatic stats JSON path.
    pub fn default_path() -> Option<PathBuf> {
        let dirs = ProjectDirs::from("dev", "rexrs", "rex-wpm")?;
        Some(dirs.data_local_dir().join("stats.json"))
    }

    /// Loads saved stats from disk, returning empty defaults if absent or unreadable.
    pub fn load() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Records a completed sprint and persists to disk.
    pub fn record(&mut self, summary: &SprintSummary) {
        self.total_sprints = self.total_sprints.saturating_add(1);
        let key = summary.mode.slug().to_owned();
        let entry = self.best_wpm_by_mode.entry(key).or_insert(0.0);
        if summary.wpm > *entry {
            *entry = summary.wpm;
        }
        for (&ch, &count) in &summary.missed_keys {
            let label = if ch == ' ' {
                "Space".to_owned()
            } else {
                ch.to_string()
            };
            *self.weak_keys.entry(label).or_insert(0) += count;
        }
        self.recent.push(summary.clone());
        if self.recent.len() > 25 {
            let excess = self.recent.len() - 25;
            self.recent.drain(0..excess);
        }
        let _ = self.save();
    }

    /// Writes stats to the default local data path.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::default_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }

    /// Returns the personal best WPM for `mode_slug`, if recorded.
    pub fn best_for(&self, mode_slug: &str) -> Option<f64> {
        self.best_wpm_by_mode.get(mode_slug).copied()
    }

    /// Returns the top `n` most-missed keys.
    pub fn top_weak_keys(&self, n: usize) -> Vec<(String, u32)> {
        let mut pairs: Vec<(String, u32)> = self
            .weak_keys
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        pairs.truncate(n);
        pairs
    }
}
