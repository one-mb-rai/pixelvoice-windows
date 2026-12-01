# pixelvoice-windows

Standalone **Windows** voice dictation overlay written in **Rust** using [`pixelvoice-core`](https://github.com/one-mb-rai/pixelvoice-core).

## Features
- **Automatic Input-Focus Detection**: Uses Windows UI Automation (`IUIAutomationFocusChangedEventHandler` + polling fallback) to detect editable controls (`Edit`, `Document`, `ComboBox`) while ignoring read-only and password fields.
- **Non-Focus-Stealing Floating Mic**: Always-on-top circular Win32 overlay (`WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, `MA_NOACTIVATE`) that never steals focus from the active editor.
- **Rambler Voice Cleanup & Commands**: Powered by `pixelvoice-core` (`Rambler` / `Verbatim`, filler removal, self-corrections, `"undo"`, `"clear that"`).
- **Direct Text Injection**: Uses `SendInput` (`KEYEVENTF_UNICODE`) with clipboard `Ctrl+V` fallback for long text, plus `Ctrl+Shift+Space` global hotkey.

## Build
On Windows:
```powershell
cargo build --release
```
Cross-check from Linux:
```bash
cargo check --target x86_64-pc-windows-gnu
```

## Configuration
Settings are stored in `%APPDATA%\PixelVoice\config.json` (or via `GEMINI_API_KEY` / `OPENAI_API_KEY`).

## Related Repositories
- **Core**: [`one-mb-rai/pixelvoice-core`](https://github.com/one-mb-rai/pixelvoice-core)
- **Android**: [`one-mb-rai/pixelvoice-android`](https://github.com/one-mb-rai/pixelvoice-android)
