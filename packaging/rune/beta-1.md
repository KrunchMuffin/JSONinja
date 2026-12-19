JSONinja 3.0.0-beta.1 is the first public preview of the Rune desktop app. It runs alongside stable JSONinja 2.5.7 with separate settings and recent files.

## Choose your download

- **Windows x64** — Use the setup EXE for a per-user install or extract the portable ZIP and run `jsoninja-rune.exe`. The app, installer and uninstaller are signed by DAB Worx Inc. Default-app registration is optional.
- **macOS on Apple silicon or Intel** — Open the universal DMG and drag JSONinja Rune to Applications. The app is ad hoc signed and has no Apple Developer ID or notarization. Gatekeeper may block it.
- **Linux x86-64** — Make the AppImage executable and run it. This build targets Ubuntu 22.04 or newer and requires a compatible desktop graphics stack.

## What to try

- Open a large JSON array or JSON Lines file. Browse the first records while the index builds, jump to the last record, or search by key and value.
- Open JSONC and JSON5 files, fix invalid JSON, and try the editor, formatting controls and per-tab search.
- Choose Midnight, Light, GitHub or Monokai in Settings. The Windows and Linux menus follow your theme. macOS uses its system menu.

## Beta limits

Large arrays and JSON Lines use a moving window of records. Editing a mapped record saves a new copy. Statistics describe the current window. Very large objects, individual records, JSONC and JSON5 can still use substantial memory. Keep backup copies of important files while testing.

The beta has its own update channel. Stable users stay on the Tauri release. The `.sig` files and `rune-latest.json` are for the updater. Use `SHA256SUMS` to check your download.

Please [report issues](https://github.com/KrunchMuffin/JSONinja/issues) with your OS, file type, approximate size and steps to reproduce. Leave private data out of examples.
