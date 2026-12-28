#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

//! `rex-wpm` — Attention-aware WPM typing test TUI and native Rex `1.1.0-preview` custom block.

mod attention;
mod block;
mod engine;
mod prompts;
mod rank;
mod stats;
mod tui;

use crate::block::WpmBlock;
use crate::prompts::PromptMode;
use crate::stats::StatsStore;
use clap::Parser;
use rexkit::block::{generate_block_lua_with, generate_init_lua, BlockLuaOptions, BlockRuntime};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Attention-aware WPM typing test for Superlogical Rex.
#[derive(Debug, Parser)]
#[command(name = "rex-wpm", version, about)]
#[allow(clippy::struct_excessive_bools)]
struct Cli {
    /// Prompt mode: words-15, words-60, agents, rust, code, repo.
    #[arg(short, long, default_value = "words-15")]
    mode: String,

    /// Run in demo mode with a simulated Rex attention banner (great for VHS recordings).
    #[arg(long)]
    demo: bool,

    /// Run as a JSON-lines custom block daemon invoked by Rex 1.1.0-preview+.
    #[arg(long)]
    block_daemon: bool,

    /// Emit `rex_wpm/init.lua` and `rex_wpm/block.lua` plugin files into this directory.
    #[arg(long, value_name = "DIR")]
    emit_lua: Option<PathBuf>,

    /// Print saved personal-best statistics and exit.
    #[arg(long)]
    stats: bool,

    /// Output `--stats` as JSON.
    #[arg(long)]
    json: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    if let Some(dir) = cli.emit_lua {
        let plugin_dir = dir.join("rex_wpm");
        fs::create_dir_all(&plugin_dir)?;
        let spec = WpmBlock::block_spec();
        let options = BlockLuaOptions::default()
            .tick_interval(Duration::from_millis(250))
            .watch_agents();
        fs::write(plugin_dir.join("init.lua"), generate_init_lua(&spec))?;
        fs::write(
            plugin_dir.join("block.lua"),
            generate_block_lua_with(&spec, &options),
        )?;
        println!("Wrote Rex plugin files to {}", plugin_dir.display());
        return Ok(());
    }

    if cli.block_daemon {
        let mut runtime = BlockRuntime::new(WpmBlock::new());
        runtime.run_stdio()?;
        return Ok(());
    }

    if cli.stats {
        let store = StatsStore::load();
        if cli.json {
            println!("{}", serde_json::to_string_pretty(&store)?);
        } else {
            println!("Total sprints: {}", store.total_sprints);
            for (mode, best) in &store.best_wpm_by_mode {
                println!("  {mode}: {best:.1} WPM");
            }
        }
        return Ok(());
    }

    let mode = PromptMode::parse(&cli.mode).ok_or_else(|| {
        format!(
            "unknown mode '{}' (use words-15, words-60, agents, rust, code, repo)",
            cli.mode
        )
    })?;
    let cwd = env::current_dir().ok();
    tui::run_tui(mode, cli.demo, cwd).await?;
    Ok(())
}
