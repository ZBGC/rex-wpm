# Charmbracelet VHS tape for recording the rex-wpm showcase GIF.
# Run: vhs demo/demo.tape
# Requires: https://github.com/charmbracelet/vhs and `rex-wpm` on PATH.

Output demo/rex-wpm-demo.gif

Require rex-wpm

Set Shell "bash"
Set FontFamily "JetBrains Mono"
Set FontSize 16
Set Width 1100
Set Height 640
Set Padding 20
Set Theme "Catppuccin Mocha"
Set TypingSpeed 45ms

Type "rex-wpm --demo --mode rust"
Sleep 400ms
Enter
Sleep 1200ms

# Type a short Rust snippet to demonstrate live WPM, accuracy, and streak
Type "let status = ProgramStatus::new(StatusState::Working).with_app("
Sleep 300ms
Type '"rex-wpm").encode();'
Sleep 1000ms

# Switch to English 15s mode
F1
Sleep 700ms
Type "async block cargo engine fast frame local match native"
Sleep 1500ms

# Pause and exit cleanly
Escape
Sleep 500ms
Escape
Sleep 400ms
