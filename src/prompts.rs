//! Curated wordlists, real code snippets, and local git-repo prompt extraction.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Typing prompt source mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromptMode {
    /// Common English words sprint.
    Words15,
    /// Common English words 60-second sprint. It replaced a 30-second one, which saved stats name.
    #[serde(alias = "words-30")]
    Words60,
    /// Common English words until no coding agent is working.
    Agents,
    /// Idiomatic Rust syntax and stdlib snippets.
    CodeRust,
    /// TypeScript / Go / Python engineering snippets.
    CodeMulti,
    /// Pulls clean source lines directly from files in the current workspace.
    Repo,
}

impl PromptMode {
    /// Display name shown in the HUD and stats table.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Words15 => "English 15s",
            Self::Words60 => "English 60s",
            Self::Agents => "Until agents finish",
            Self::CodeRust => "Rust Code",
            Self::CodeMulti => "Polyglot Code",
            Self::Repo => "Repo Lines",
        }
    }

    /// Stable slug used for persistence and CLI arguments.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Words15 => "words-15",
            Self::Words60 => "words-60",
            Self::Agents => "agents",
            Self::CodeRust => "rust",
            Self::CodeMulti => "code",
            Self::Repo => "repo",
        }
    }

    /// Parses a CLI or method argument slug into a [`PromptMode`].
    pub fn parse(slug: &str) -> Option<Self> {
        match slug.to_ascii_lowercase().as_str() {
            "words" | "words-15" | "15" => Some(Self::Words15),
            "words-60" | "60" => Some(Self::Words60),
            "agents" | "until-agents-finish" => Some(Self::Agents),
            "rust" | "rs" | "code-rust" => Some(Self::CodeRust),
            "code" | "polyglot" | "code-multi" => Some(Self::CodeMulti),
            "repo" | "workspace" => Some(Self::Repo),
            _ => None,
        }
    }

    /// Optional time limit in seconds (if time-boxed rather than snippet-completion).
    pub const fn time_limit_secs(self) -> Option<u64> {
        match self {
            Self::Words15 => Some(15),
            Self::Words60 => Some(60),
            Self::Agents | Self::CodeRust | Self::CodeMulti | Self::Repo => None,
        }
    }

    /// Cycles to the next mode in order.
    pub const fn next(self) -> Self {
        match self {
            Self::Words15 => Self::Words60,
            Self::Words60 => Self::Agents,
            Self::Agents => Self::CodeRust,
            Self::CodeRust => Self::CodeMulti,
            Self::CodeMulti => Self::Repo,
            Self::Repo => Self::Words15,
        }
    }
}

const ENGLISH_WORDS: &[&str] = &[
    "async", "block", "branch", "build", "cache", "cargo", "check", "clean", "client", "close",
    "cloud", "commit", "compile", "config", "create", "cursor", "daemon", "debug", "deploy",
    "design", "diff", "driver", "engine", "error", "event", "fast", "fetch", "field", "filter",
    "focus", "format", "frame", "future", "graph", "guard", "handle", "health", "helper", "host",
    "index", "input", "kernel", "layout", "ledger", "level", "limit", "linear", "listen", "local",
    "logic", "match", "memory", "merge", "method", "metric", "model", "module", "native",
    "network", "notify", "object", "option", "output", "packet", "pane", "parse", "patch", "pause",
    "pipe", "pixel", "plain", "plugin", "policy", "portal", "prefix", "prompt", "proxy", "query",
    "queue", "range", "ready", "record", "render", "replay", "report", "reset", "result", "resume",
    "retry", "route", "runner", "safety", "scale", "schema", "scope", "screen", "script", "search",
    "select", "server", "shadow", "shell", "signal", "simple", "slice", "smooth", "socket",
    "source", "spawn", "split", "sprint", "stack", "state", "static", "status", "stream", "strict",
    "string", "struct", "style", "submit", "switch", "symbol", "system", "table", "target",
    "terminal", "thread", "timer", "token", "trace", "trait", "tunnel", "typed", "update", "value",
    "vector", "verify", "window", "worker", "write",
];

const RUST_SNIPPETS: &[&str] = &[
    "let status = ProgramStatus::new(StatusState::Working).with_app(\"rex-wpm\").encode();",
    "fn clamp_ratio(value: f64) -> f64 { value.clamp(0.1, 0.9) }",
    "match event.as_pane_attention() { Some(a) if a.needs_attention() => pause(), _ => {} }",
    "pub struct LedgerEntry { pub account: String, pub debit: i64, pub credit: i64 }",
    "let total: usize = results.iter().filter(|r| r.is_ok()).count();",
    "impl Default for EngineConfig { fn default() -> Self { Self { seconds: 30 } } }",
];

const POLYGLOT_SNIPPETS: &[&str] = &[
    "const active = panes.filter((p) => p.state === 'blocked').map((p) => p.blockId);",
    "def moving_average(values: list[float], window: int) -> list[float]: return values[-window:]",
    "func (s *Server) HandleEvent(ctx context.Context, ev Event) error { return s.emit(ev) }",
    "SELECT account, SUM(amount) AS balance FROM postings GROUP BY account HAVING balance != 0;",
];

/// Generates a deterministic prompt string for `mode` using `seed`.
pub fn generate_prompt(mode: PromptMode, seed: u64, repo_root: Option<&Path>) -> String {
    match mode {
        PromptMode::Words15 => sample_words(seed, 38),
        PromptMode::Words60 => sample_words(seed, 200),
        PromptMode::Agents => sample_words(seed, 60),
        PromptMode::CodeRust => {
            let idx = (seed as usize) % RUST_SNIPPETS.len();
            let next = (idx + 1) % RUST_SNIPPETS.len();
            format!("{} {}", RUST_SNIPPETS[idx], RUST_SNIPPETS[next])
        }
        PromptMode::CodeMulti => {
            let idx = (seed as usize) % POLYGLOT_SNIPPETS.len();
            let next = (idx + 1) % POLYGLOT_SNIPPETS.len();
            format!("{} {}", POLYGLOT_SNIPPETS[idx], POLYGLOT_SNIPPETS[next])
        }
        PromptMode::Repo => repo_root
            .and_then(|dir| extract_repo_snippet(dir, seed))
            .unwrap_or_else(|| {
                let idx = (seed as usize) % RUST_SNIPPETS.len();
                RUST_SNIPPETS[idx].to_owned()
            }),
    }
}

/// Returns `count` random words. The same `seed` gives the same words.
pub fn sample_words(seed: u64, count: usize) -> String {
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = Vec::with_capacity(count);
    let mut prev = usize::MAX;
    for _ in 0..count {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mut idx = ((state >> 32) as usize) % ENGLISH_WORDS.len();
        if idx == prev {
            idx = (idx + 1) % ENGLISH_WORDS.len();
        }
        prev = idx;
        out.push(ENGLISH_WORDS[idx]);
    }
    out.join(" ")
}

fn extract_repo_snippet(root: &Path, seed: u64) -> Option<String> {
    let mut candidates = Vec::new();
    collect_source_lines(root, 0, &mut candidates);
    if candidates.is_empty() {
        return None;
    }
    let start = (seed as usize) % candidates.len();
    let mut chosen = Vec::new();
    let mut total_len = 0usize;
    for offset in 0..candidates.len().min(4) {
        let line = &candidates[(start + offset) % candidates.len()];
        if total_len + line.len() > 160 && !chosen.is_empty() {
            break;
        }
        total_len += line.len() + 1;
        chosen.push(line.as_str());
    }
    Some(chosen.join(" "))
}

fn collect_source_lines(dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 3 || out.len() >= 120 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= 120 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.')
            || matches!(name_str.as_ref(), "target" | "node_modules" | "dist")
        {
            continue;
        }
        if path.is_dir() {
            collect_source_lines(&path, depth + 1, out);
        } else if is_code_file(&path) {
            if let Ok(content) = fs::read_to_string(&path) {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.len() >= 24
                        && trimmed.len() <= 92
                        && trimmed.is_ascii()
                        && !trimmed.starts_with("//")
                        && !trimmed.starts_with('#')
                        && !trimmed.starts_with('*')
                    {
                        out.push(trimmed.to_owned());
                        if out.len() >= 120 {
                            break;
                        }
                    }
                }
            }
        }
    }
}

fn is_code_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("rs" | "ts" | "tsx" | "js" | "py" | "go" | "lua")
    )
}
