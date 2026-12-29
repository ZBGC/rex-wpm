# rex-wpm

[![CI](https://github.com/ZBGC/rex-wpm/actions/workflows/ci.yml/badge.svg)](https://github.com/ZBGC/rex-wpm/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

An **attention-aware WPM typing test** built in Rust for **[Superlogical Rex](https://www.superlogical.com/rex)** — powered by **[rexkit](https://github.com/ZBGC/rexkit)**.

Keep your hands warm while `cargo build`, Claude Code, Codex, or Antigravity CLI (`agy`) are working: knock out a 15s/60s English, Rust code, or live git-repo typing sprint, and the instant an agent pane triggers an **OSC 7501 attention event** (`blocked`, `error`, or `done`), `rex-wpm` pauses your timer and lets you jump straight back with **`Ctrl+J`**.

<!-- Once recorded with VHS (`vhs demo/demo.tape`), the GIF renders right here: -->
<!-- ![rex-wpm demo](demo/rex-wpm-demo.gif) -->

## Features

- **Pauses when you leave:** click another pane or tab and the timer stops. Start typing to go on.
- **Attention-Aware Agent Bar:** Reads every agent's status via `rexkit` and shows live working/waiting counts across sessions. Auto-pauses when an agent needs approval and jumps directly to it on `Ctrl+J`.
- **Multiple Typing Modes:**
  - `F1` — English 15s sprint
  - `F2` — English 60s sprint
  - `F3` — Idiomatic Rust code snippets
  - `F4` — **Repo mode** (pulls real lines from your current git repository!)
  - `F5` — **Until agents finish:** keep typing until no coding agent is working. The sprint ends when the last one is done or needs you. It only starts while an agent is working.
- **Session Analytics:** Live net WPM, raw WPM, accuracy %, streak, per-second Unicode WPM sparkline, and local persistent personal bests + weak-key tracking.
- **Your rank:** after a sprint in English you see where you stand, such as `top 9% of typists`. It's an estimate from the published average and spread of [168,000 people who took a typing test](https://doi.org/10.1145/3173574.3174220). They chose to take one, so they may be faster than most people.
- **Two Ways to Run:**
  - **Standalone Ratatui TUI** (`rex-wpm`) — works in Rex panes, Ghostty, Windows Terminal, or macOS Terminal, emitting OSC 7501 status pills automatically.
  - **Native Rex `1.1.0-preview.2+` Custom Block** (`rex-wpm --block-daemon` + `rex-wpm --emit-lua`) — non-terminal Rex block with persistent state and `rex block call` methods (`start`, `mode`, `pause`, `resume`, `stats`).

## Quick Start

### Ready-built

The [latest release](https://github.com/ZBGC/rex-wpm/releases/latest) has a download for macOS, Linux and Windows, so you don't need Rust. Each has the program and, in `lua`, the Rex block. To add the block by hand, copy `lua/rex_wpm` to `~/.config/rex`, and load it in `init.lua` with the program's whole path:

```lua
require("rex_wpm").setup{ binary = "/path/to/rex-wpm" }
```

### Build from source
```bash
cargo install --path .
rex-wpm
```

### Demo mode (simulated Rex attention banner for testing or VHS recording)
```bash
rex-wpm --demo
```

### Install as a Rex `1.1.0-preview.2+` Custom Block
```bash
# macOS / Linux
./install.sh

# Windows (PowerShell)
./install.ps1
```

Or emit the Lua plugin files manually:
```bash
rex-wpm --emit-lua ~/.config/rex
```
Then add to your Rex `init.lua`:
```lua
require("rex_wpm").setup{}
rex.bind("ctrl+space>w", "rex_wpm_open")
```

Call block methods from scripts or coding agents:
```bash
rex block call -b rex_wpm start '{"mode":"rust"}'
rex block call -b rex_wpm start '{"mode":"agents"}'   # until no agent is working
rex block call -b rex_wpm stats
```

## Recording Demo GIFs with Charmbracelet VHS

Install [VHS](https://github.com/charmbracelet/vhs) and run:
```bash
vhs demo/demo.tape
```

## Contributing

Please read [CONTRIBUTING.md](CONTRIBUTING.md) and our [AI Usage Policy](AI_POLICY.md) before submitting a pull request.
