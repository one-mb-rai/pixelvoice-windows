# pixelvoice-windows

Standalone **Windows** voice dictation overlay written in **Rust** using [`pixelvoice-core`](https://github.com/one-mb-rai/pixelvoice-core).

## Features
- **Automatic Input-Focus Detection**: Uses Windows UI Automation (`IUIAutomationFocusChangedEventHandler` + polling fallback) to detect editable controls (`Edit`, `Document`, `ComboBox`) while ignoring read-only and password fields.
- **Non-Focus-Stealing Floating Mic**: Always-on-top circular Win32 overlay (`WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, `MA_NOACTIVATE`) that never steals focus from the active editor.
- **Dual Offline `whisper.cpp` + Gemini Support**:
  - **Gemini (Cloud)**: Single-pass audio transcription + Rambler cleanup (`gemini-2.5-flash`).
  - **Offline `whisper.cpp`**: 100% private local transcription via embedded `whisper-rs` (`--features local-whisper`) or `whisper-cli.exe`, plus offline Rust Rambler cleanup.
  - **Hybrid (`whisper.cpp` + Gemini)**: Transcribes offline locally, then refines with Gemini Rambler cleanup when online.
- **1-Click Model Download & Backend Switcher**: Right-click the floating mic icon to switch backends, toggle `Rambler / Verbatim`, or download `ggml-base.en.bin` (~142 MB) into `%APPDATA%\PixelVoice\models\`.
- **Direct Text Injection**: Uses `SendInput` (`KEYEVENTF_UNICODE`) with clipboard `Ctrl+V` fallback for long text, plus `Ctrl+Shift+Space` global hotkey.

## Build
On Windows (with CMake + MSVC Build Tools for embedded `whisper.cpp` via `whisper-rs`):
```powershell
cargo build --release --features local-whisper
```
Without compiling `whisper-rs` (uses Gemini cloud or external `whisper-cli.exe` next to the `.exe`):
```powershell
cargo build --release
```
Cross-check from Linux:
```bash
cargo check --target x86_64-pc-windows-gnu
```

## Configuration
Settings are stored in `%APPDATA%\PixelVoice\config.json` (or via `GEMINI_API_KEY` / `OPENAI_API_KEY` environment variables). Example offline or Gemini fields:
```json
{
  "mode": "rambler",
  "backend": "hybrid_whisper_gemini",
  "api_key": "YOUR_GEMINI_API_KEY",
  "whisper_model_path": "C:\\Users\\You\\AppData\\Roaming\\PixelVoice\\models\\ggml-base.en.bin",
  "language_hint": "en"
}
```

## Related Repositories
- **Core**: [`one-mb-rai/pixelvoice-core`](https://github.com/one-mb-rai/pixelvoice-core)
- **Android**: [`one-mb-rai/pixelvoice-android`](https://github.com/one-mb-rai/pixelvoice-android)
