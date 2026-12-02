# COND-18: ConductorBird on Windows 11

Same Tauri 2 app, `conductor` feature, built for `x86_64-pc-windows-msvc`.

## Steps

1. **CI** (`.github/workflows/windows.yml`, GitHub-hosted `windows-latest`):
   UI build, `cargo test --workspace`, `cargo check` of `app/src-tauri`
   with `conductor`. Shows what fails to compile on Windows.
2. **Secrets**: Keychain -> Windows Credential Manager (`keyring` crate) in
   `choir.rs` load/save_conductor.
3. **PDF pages**: CoreGraphics paths -> pdfium (`pdfium-render`) or skip
   on Windows where pdf.js in the UI already draws.
4. **Audio export**: m4a is Apple-only -> WAV (or MP3) on Windows.
5. **Small bits**: open URL (opener), device name (COMPUTERNAME),
   notifications, menu with Ctrl+, for Settings.
6. **Installer**: `cargo tauri build --bundles msi,nsis` in CI as an artifact.
7. **Signing / Store**: owner decision (Azure Trusted Signing or Microsoft
   Store MSIX).

## Not verified until a real Windows 11 PC or VM runs it

Everything beyond compiling: WebView2 rendering, Credential Manager,
installer, SmartScreen.
