JSONinja 3.0.0-beta.3 adds a table view and a record filter with export. It runs alongside stable JSONinja 2.5.7 with separate settings and recent files.

## What's new

- **Table view.** Choose **Table** at the top right to see records as rows and their fields as columns. Resize or hide columns, and keep using Find, Filter and Edit record. A file with a million records opens in the table in about 30 ms.
- **Filter records.** Press Ctrl/Cmd + Shift + F, or select a value and choose **Filter by this**. Combine conditions and match all or any of them. First matches appear while the scan is still running.
- **Save matches** as JSON, JSON Lines or CSV. CSV lets you choose the columns and stops text such as `=1+1` from running as a formula in a spreadsheet.

## Fixed

- **Updates on Windows** no longer fail when Windows is slow to finish closing the previous version. A silent install could also report success without replacing the app.
- Your open file is released as soon as you close Rune.
- The Windows installer has the JSONinja icon and artwork, and the taskbar icon refreshes after an update.

## Choose your download

- **Windows x64** — Use the setup EXE for a per-user install or extract the portable ZIP and run `jsoninja-rune.exe`. The app, installer and uninstaller are signed by DAB Worx Inc. Default-app registration is optional.
- **macOS on Apple silicon or Intel** — Open the universal DMG and drag JSONinja Rune to Applications. The app is ad hoc signed and has no Apple Developer ID or notarization. Gatekeeper may block it.
- **Linux x86-64** — Make the AppImage executable and run it. This build targets Ubuntu 22.04 or newer and requires a compatible desktop graphics stack.

Beta 1 and beta 2 can find this release with **Help → Check for updates**.

## Beta limits

The table cannot be sorted yet. Large files use a moving window of records. Editing a record in one saves a new copy, and statistics describe the current window. Very large individual records, JSONC and JSON5 can still use substantial memory. Keep backup copies of important files while testing. The Mac and Linux apps pass automated tests but have had little hands-on use.

The beta has its own update channel. Stable users stay on the Tauri release. The `.sig` files and `rune-latest.json` are for the updater. Use `SHA256SUMS` to check your download.

Please [report issues](https://github.com/KrunchMuffin/JSONinja/issues) with your OS, file type, approximate size and steps to reproduce. Leave private data out of examples.
