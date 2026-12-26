JSONinja 3.0.0-beta.2 opens large JSON objects almost at once. It runs alongside stable JSONinja 2.5.7 with separate settings and recent files.

## What's new

- **Large objects open fast.** Beta 1 only did this for arrays and JSON Lines. Files such as `{"id-1": {...}, "id-2": {...}}` and `{"items": [...]}` now show their first rows while the rest is indexed. This also covers big arrays deeper inside an object, such as `{"data": {"rows": [...]}}`.
- **Repair broken large files.** If indexing finds a structural error in a file of up to 128 MiB, the source opens in the editor so you can fix it.
- **New icon**, with a simpler version at small sizes.
- **Updated components**, including the Rune toolkit and the file dialogs.

## How much faster

| One million records | First rows, beta 1 | First rows, beta 2 | Memory, beta 1 | Memory, beta 2 |
| --- | --- | --- | --- | --- |
| Object with a million keys, 151 MB | 7.2 s | 0.034 s | 1,502 MiB | 35 MiB |
| Array inside an object, 134 MB | 6.3 s | 0.036 s | 1,438 MiB | 35 MiB |

Median of three runs on Windows 11 with a Ryzen 7 5700X, with the file already in the system cache. Times leave out opening the app window. Plain arrays were already fast in beta 1 and perform about the same.

## Choose your download

- **Windows x64** — Use the setup EXE for a per-user install or extract the portable ZIP and run `jsoninja-rune.exe`. The app, installer and uninstaller are signed by DAB Worx Inc. Default-app registration is optional.
- **macOS on Apple silicon or Intel** — Open the universal DMG and drag JSONinja Rune to Applications. The app is ad hoc signed and has no Apple Developer ID or notarization. Gatekeeper may block it.
- **Linux x86-64** — Make the AppImage executable and run it. This build targets Ubuntu 22.04 or newer and requires a compatible desktop graphics stack.

Beta 1 can find this release with **Help → Check for updates**.

## Beta limits

Large files use a moving window of records. Editing a record in one saves a new copy, and statistics describe the current window. Very large individual records, JSONC and JSON5 can still use substantial memory. Keep backup copies of important files while testing. The Mac and Linux apps pass automated tests but have had little hands-on use.

The beta has its own update channel. Stable users stay on the Tauri release. The `.sig` files and `rune-latest.json` are for the updater. Use `SHA256SUMS` to check your download.

Please [report issues](https://github.com/KrunchMuffin/JSONinja/issues) with your OS, file type, approximate size and steps to reproduce. Leave private data out of examples.
