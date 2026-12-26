$ErrorActionPreference = "Stop"

$RexConfigDir = if ($env:REX_CONFIG_DIR) { $env:REX_CONFIG_DIR } else { Join-Path $env:APPDATA "rex" }

Write-Host "Building and installing rex-wpm..."
cargo install --path .

Write-Host "Emitting Rex 1.1.0-preview Lua plugin into $RexConfigDir\rex_wpm..."
rex-wpm --emit-lua $RexConfigDir

Write-Host ""
Write-Host "Done! Add these lines to $RexConfigDir\init.lua and run 'rex config reload':"
Write-Host '  require("rex_wpm").setup{}'
Write-Host '  rex.bind("ctrl+space>w", "rex_wpm_open")'
