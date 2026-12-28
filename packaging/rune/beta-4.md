JSONinja 3.0.0-beta.4 adds a list of our other apps and tidies up credits. It runs alongside stable JSONinja 2.5.7 with separate settings and recent files.

## What's new

- **More apps.** A small link at the right end of the status bar lists BucketWorx, CaptureWorx and CommitWorx. Hide it with **Help → Show more DAB Worx apps**.

JSONinja gets this list from [a public file on GitHub](https://github.com/KrunchMuffin/dabworx-apps), at most once a day and only while automatic updates are on. It sends nothing about you or your files. Links in the list tell our websites that the visit came from JSONinja.

## Changed

- The About page no longer credits Icons-Land, because the app has its own icon.

The table view, record filter and export from [beta 3](https://github.com/KrunchMuffin/JSONinja/blob/codex/rune-prototype/packaging/rune/beta-3.md) are all here too.

## Choose your download

- **Windows x64** — Use the setup EXE for a per-user install or extract the portable ZIP and run `jsoninja-rune.exe`. The app, installer and uninstaller are signed by DAB Worx Inc. Default-app registration is optional.
- **macOS on Apple silicon or Intel** — Open the universal DMG and drag JSONinja Rune to Applications. The app is ad hoc signed and has no Apple Developer ID or notarization. Gatekeeper may block it.
- **Linux x86-64** — Make the AppImage executable and run it. This build targets Ubuntu 22.04 or newer and requires a compatible desktop graphics stack.

Earlier betas can find this release with **Help → Check for updates**.

## Beta limits

The table cannot be sorted yet. Large files use a moving window of records. Editing a record in one saves a new copy, and statistics describe the current window. Very large individual records, JSONC and JSON5 can still use substantial memory. Keep backup copies of important files while testing. The Mac and Linux apps pass automated tests but have had little hands-on use.

The beta has its own update channel. Stable users stay on the Tauri release. The `.sig` files and `rune-latest.json` are for the updater. Use `SHA256SUMS` to check your download.

Please [report issues](https://github.com/KrunchMuffin/JSONinja/issues) with your OS, file type, approximate size and steps to reproduce. Leave private data out of examples.
