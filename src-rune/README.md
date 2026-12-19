# JSONinja for Rune

The 3.0.0-beta.1 candidate runs independently of the Tauri app. Its app ID, recent files, preferences and Windows registrations are separate. The shipping build remains on Tauri. Extract the Windows portable ZIP, then run `jsoninja-rune.exe`. It saves preferences under your user profile. Remove any optional file registrations in Settings before moving or deleting the executable. Local development builds are unsigned. Published Windows beta packages use the DAB Worx Inc. certificate.

To build from source in PowerShell with Rustup and the MSVC build tools installed, run

```powershell
Set-Location F:\JSONinja\src-rune
cargo run --locked
```

## Using the workspace

On Windows and Linux, the menu bar and dropdowns follow the theme chosen in **File → Settings**. Alt+F, Alt+E, Alt+V and Alt+H open the menus. macOS keeps its system menu bar.

Open files from the sidebar, drop them on the window or pass paths on the command line. **Paste JSON** reuses a blank tab and otherwise opens a new one. Choose **Edit JSON** to work on the source. **View tree** parses the source without saving. A dot on a tab means it has unsaved edits. Save uses a temporary file in the destination directory and preserves line ending style, UTF-8 BOM and supported encodings.

Select a row to copy its JSONPath or value. Click the chevron to fold a branch. **All**, **Keys** and **Values** change the search scope. In Values mode enter comma-separated keys to narrow matches. **Clear** restores the tree. The gutter numbers nodes in document order. Braces and brackets show child counts.

| Action | Shortcut |
| --- | --- |
| Open, new tab, close tab | Ctrl/Cmd + O, T, W |
| Save, save as | Ctrl/Cmd + S, Shift + Ctrl/Cmd + S |
| Find in the tree or source | Ctrl/Cmd + F |
| Next or previous match | F3 or Shift + F3, Enter or Shift + Enter in Find |
| Expand or collapse | Ctrl/Cmd + E, Shift + Ctrl/Cmd + E |
| Settings | Ctrl/Cmd + comma |
| Full screen | F11 |
| Close panel or clear search | Escape |

## Tauri feature checklist

| Area | Rune implementation and verification |
| --- | --- |
| Files and tabs | Multiple documents, drag and drop, paste, ten recent paths, per-tab state, save prompts and second-launch file handling. Tests cover tab changes and preserving unsaved text. |
| Parser | JSON, JSONC, JSON5, JSON Lines and NDJSON. Invalid lines stay visible. Formatting verifies precision, repeated keys, escapes and JSON5 syntax. Duplicate keys display their last value in the tree. |
| Editor | Source highlighting, live diagnostics, error location, undo/redo, format, minify, save and save as. Formatting JSONC/JSON5 asks before conversion. Non-finite numbers block conversion. Source colorization is bounded for responsiveness. |
| Encodings | UTF-8, Latin-1 fallback, Windows-1252 reload and UTF-8 export. Tests check BOM, CRLF and rejection of unrepresentable characters. |
| Search and navigation | Key/value scopes, key filtering, matching rows and parents, match navigation and copied paths. The hybrid viewer counts matches within the visible record window and navigates among matching records. |
| Appearance | Midnight, Light, GitHub and Monokai, five system font choices, sizes, syntax colors, rainbow depth guides, string badges, wrapping, indices, whitespace, type labels, path and statistics. Settings persist automatically in the Rune profile. |
| Desktop integration | File, Edit, View and Help menus, keyboard shortcuts, full screen, Windows registration and removal. Registration is opt-in from Settings. Windows makes the final default-app choice. |
| Updates | Background and manual GitHub checks, dismissal, download and signature verification. Rune uses its own release file. A signed Rune release is required to test installation. |

The Windows smoke check exercised startup, File → Open and Save As cancellation, a second launch and exit on an isolated desktop. Tests use simulated file and text drops and a disposable registry subtree. Windows CI also exercises clipboard copy and paste. Check actual Explorer drops, Windows default-app selection, signed update installation and native macOS and Linux interactions before a general release.

## Packaging and updates

Run `./package-windows.ps1` in `src-rune` with PowerShell 7 on Windows x64 to build the locked binary, create a portable ZIP with this guide and the license, verify the archived executable and write a SHA-256 sidecar in `target/release`. The Rune checks workflow runs tests and builds on Windows, macOS and Ubuntu. It has read-only repository access and publishes nothing.

Automatic checks can be disabled in Settings. The client reads `rune-latest.json` from the dedicated GitHub release tag `rune-beta`. The feed needs a newer semantic `version` and a `platforms` map keyed by Rust OS and architecture. Each entry has a `url` under that same release and a `signature` containing the base64-encoded detached Minisign signature. Installer filenames must match `JSONinja-Rune-{version}-{os}-{arch}` followed by `-setup.exe`, `.dmg` or `.AppImage` for Windows, macOS or Linux respectively. Both Mac architectures use the same macos-universal DMG. The portable ZIP cannot serve as an installer. Verification uses the existing update public key, both after download and before launch. The signed filename and version must match the feed. **Install and quit** checks unsaved tabs first. The beta feed and signed installers are separate release steps.

## Large files

For UTF-8 top-level arrays and JSON Lines of at least 1 MiB with enough records to fill a window, Windows reads short, read-only memory maps. The file stays open with shared reads only. Close it before modifying or replacing the source. On Unix the reader uses positional reads. The reader starts with 4 MiB views and retries across boundaries with windows up to 64 MiB. Oversized individual records can fail to load.

The first window opens while a worker scans the file. The count grows during indexing. The worker stores an offset every 1,000 records or roughly 1 MiB of input. **Last** waits for indexing to finish before jumping to the last record. **Record #** and **Go** use one-based positions within the indexed range. Array labels retain the original zero-based indices.

Scrolling near an edge shifts half the decoded window and retains overlapping folds. **First**, **Previous** and **Next** move directly. The scrollbar, gutter and fold controls refer to the current window. Set `JSONINJA_WINDOW_RECORDS` to change the default of 256 records (32–1,024). This bounds record count. Decoded bytes depend on record complexity.

**Find** runs a separate scan and displays matches after it finishes. Navigation then uses matching record positions. **Clear** cancels search and returns to the first window. A later structural error can appear after the first rows are visible. Some errors appear only when decoding a record.

Other documents, including top-level objects, still use a full tree. Very large individual records can require substantial memory. Select a record in a mapped file and choose **Edit record**. Saving streams the original bytes around the replacement to a new file, then opens that copy. The mapped original stays unchanged. In the tree, **Format** and **Minify** export the entire mapped array in the background. JSON Lines keeps one record per physical line. Statistics apply to the decoded window. JSONC and JSON5 still use full-document parsing.

Run the tests and render a real file without opening a window in a fresh PowerShell session.

```powershell
Set-Location F:\JSONinja\src-rune
cargo test --locked
$env:JSONINJA_FILE = (Resolve-Path ..\package-lock.json).Path
cargo run --locked -- --snap target/real.png
```

## Background performance test

Generate a UTF-8 array fixture and run the release-mode test without opening a window. The first three milestones are cumulative seconds to load the initial window, lay out the first frame and process a wheel event. The test checks 100 scroll steps, waits for the index, scrolls another 360 steps across a window boundary and clicks **Last** to verify the final ID and message. The optional search checks the last message. Index and search durations use seconds. Scroll percentiles and the last-record jump use milliseconds. These runtime timings exclude desktop presentation.

```powershell
Set-Location F:\JSONinja\src-rune
python benchmark.py 1000000
$env:JSONINJA_FILE = (Resolve-Path target/1000000.json).Path
$env:JSONINJA_SEARCH_BENCH = '1'
cargo test --release --locked benchmark::profile_array -- --ignored --nocapture
```

For the 10.22 GB test use `74000000` in both the generator and file path. The generator creates a new file and refuses to overwrite an existing fixture. Run the benchmark with the default window size.
