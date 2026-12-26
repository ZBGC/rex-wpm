#!/usr/bin/env sh
set -eu

# Installs the rex-wpm Rust binary and generates Rex 1.1.0-preview Lua plugin files.
REX_CONFIG_DIR="${REX_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/rex}"

echo "Building rex-wpm (release)..."
cargo install --path .

echo "Emitting Rex 1.1.0-preview Lua plugin into $REX_CONFIG_DIR/rex_wpm..."
rex-wpm --emit-lua "$REX_CONFIG_DIR"

echo ""
echo "Done! Add these lines to $REX_CONFIG_DIR/init.lua and run 'rex config reload':"
echo '  require("rex_wpm").setup{}'
echo '  rex.bind("ctrl+space>w", "rex_wpm_open")'
