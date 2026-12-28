# JSONinja for Rune

The 3.0.0-beta.4 candidate runs independently of the Tauri app. Its app ID, recent files, preferences and Windows registrations are separate. The shipping build remains on Tauri. Extract the Windows portable ZIP, then run `jsoninja-rune.exe`. It saves preferences under your user profile. Remove any optional file registrations in Settings before moving or deleting the executable. Local development builds are unsigned. Published Windows beta packages use the DAB Worx Inc. certificate.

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
| Filter records | Shift + Ctrl/Cmd + F |
| Full screen | F11 |
| Close panel or clear search | Escape |

## Table view

**Table** at the top right shows each record as a row and its top-level fields as columns. **Tree** goes back. Each tab remembers its own choice while it is open. The records are the same ones the filter uses, so Find, **Filter** and **Save matches** work in both views, and **Edit record** edits the selected row.

- Record labels and column titles stay in place while you scroll. Drag the line beside a title to resize a column, or double-click it to fit the contents.
- **Columns** shows and hides fields. Records with many fields start with 30 columns, and the list holds up to 500. Mapped files add columns as new fields come into view. Hidden columns start out unticked when you save CSV.
- Nested values appear as a short preview. Double-click a value, or select it and choose **Show in tree**, to see all of it.
- Records that are not objects use a `value` column at the end. Sorting is not available.

## Filtering records

**Filter** (Ctrl/Cmd + Shift + F) shows only the records that match your conditions. Pick a field, a comparison and a value, and choose whether **all** or **any** conditions must match. Select a value in the tree and choose **Filter by this** to fill in a condition. Find then searches only the filtered records, and each record keeps its original position.

- Records are the lines of a JSON Lines file, the items of an array or the members of an object. In a fully loaded object, the longest list inside it is used when it has more items than the object has members. The panel names that list.
- Write nested fields with dots, such as `address.city`. A list along the way matches when any item does, except that **is not** needs every item to differ.
- A value is read as JSON when it is a number, `true`, `false` or `null`, and as text otherwise. Use quotes for text such as `"5"`. The panel shows how a value is read. Numbers compare exactly at any length. Text compares by character order in **greater than** and **less than**, which suits ISO dates. **Contains** ignores case.
- Apart from **is missing**, comparisons only match records that have the field. Unreadable lines never match.

**Save matches** writes what the filter and search leave to a new file. JSON and JSON Lines keep each value as written, apart from JSONC and JSON5 sources and line breaks inside a JSON Lines record. Members of one object keep their names. CSV writes the fields you choose, with nested values as JSON text, a `(key)` column for object members and a byte order mark so Excel reads it as UTF-8. The column list covers every match, up to 500 fields. Text that a spreadsheet would run as a formula, such as `=1+1`, gets a leading apostrophe in CSV. Use JSON when another program needs the exact text.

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

For UTF-8 top-level arrays, top-level objects and JSON Lines of at least 1 MiB with enough records to fill a window, Windows reads short, read-only memory maps. The file stays open with shared reads only. Close it before modifying or replacing the source. On Unix the reader uses positional reads. The reader starts with 4 MiB views and retries across boundaries with windows up to 64 MiB. Oversized individual records can fail to load.

The first window opens while a worker scans the file. The count grows during indexing. The worker stores an offset every 1,000 records or roughly 1 MiB of input. **Last** waits for indexing to finish before jumping to the last record. **Record #** and **Go** use one-based positions within the indexed range. Array labels retain the original zero-based indices. In a top-level object each member is a record labeled with its key, and repeated keys each keep their own row. A member of at least 1 MiB is opened instead, at any depth below the top-level object, so the items of `{"data": {"rows": [...]}}` become records under rows for `data` and `rows`. Those container rows show `[ … ]` or `{ … }` because only part of them is loaded. They stay open when you choose **Collapse**, and their values cannot be copied whole. A match on a container name counts once, with the first record inside it. Large arrays or objects inside a top-level array stay single records.

Scrolling near an edge shifts half the decoded window and retains overlapping folds. **First**, **Previous** and **Next** move directly. The scrollbar, gutter and fold controls refer to the current window. Set `JSONINJA_WINDOW_RECORDS` to change the default of 256 records (32–1,024). This bounds record count. Decoded bytes depend on record complexity.

**Find** and **Filter** run a separate scan and fill the first page as matches arrive. Navigation then uses matching record positions. **Clear** cancels search and returns to the first window. A later structural error can appear after the first rows are visible. When indexing finds a structural error in a file of up to 128 MiB, the whole source opens in the editor for repair. Larger files show the error and keep the rows already read. Some errors appear only when decoding a record.

Other documents still use a full tree. That includes files with too few records to fill a window and objects whose first window contains a record over the read limit. Very large individual records can require substantial memory. Select a record in a mapped file and choose **Edit record**. For an object member this edits the value and leaves the key alone. Saving streams the original bytes around the replacement to a new file, then opens that copy. The mapped original stays unchanged. In the tree, **Format** and **Minify** export the entire mapped document in the background. JSON Lines keeps one record per physical line. Statistics apply to the decoded window. JSONC and JSON5 still use full-document parsing.

Run the tests and render a real file without opening a window in a fresh PowerShell session.

```powershell
Set-Location F:\JSONinja\src-rune
cargo test --locked
$env:JSONINJA_FILE = (Resolve-Path ..\package-lock.json).Path
cargo run --locked -- --snap target/real.png
```

## Background performance test

Generate a UTF-8 array fixture, or add `--object` for a keyed object saved as `<records>-object.json` or `--wrapped` for `{"items": [...]}` saved as `<records>-wrapped.json`, and run the release-mode test without opening a window. The first three milestones are cumulative seconds to load the initial window, lay out the first frame and process a wheel event. The test checks 100 scroll steps, waits for the index, scrolls another 360 steps across a window boundary and clicks **Last** to verify the final ID and message. The optional search checks the last message. Index and search durations use seconds. Scroll percentiles and the last-record jump use milliseconds. These runtime timings exclude desktop presentation.

```powershell
Set-Location F:\JSONinja\src-rune
python benchmark.py 1000000
$env:JSONINJA_FILE = (Resolve-Path target/1000000.json).Path
$env:JSONINJA_SEARCH_BENCH = '1'
cargo test --release --locked benchmark::profile_array -- --ignored --nocapture
```

For the 10.22 GB test use `74000000` in both the generator and file path. The generator creates a new file and refuses to overwrite an existing fixture. Run the benchmark with the default window size.

### Compared with beta 1

`benchmark::profile_open` opens a file, waits for indexing and searches for `JSONINJA_QUERY`. These are medians of three warm-cache runs per build on 2026-12-25 with one million records (134–151 MB), on Windows 11 with a Ryzen 7 5700X. Beta 1 is `1bbbe82`. Runs were headless, so window creation and desktop presentation are excluded. Memory is the peak working set of the whole run.

| File | First frame, beta 1 | First frame, now | Search, beta 1 | Search, now | Memory, beta 1 | Memory, now |
| --- | --- | --- | --- | --- | --- | --- |
| Array | 0.037 s | 0.031 s | 0.44 s | 0.49 s | 34 MiB | 35 MiB |
| Keyed object | 7.20 s | 0.034 s | 0.75 s | 0.58 s | 1,502 MiB | 35 MiB |
| Wrapped array | 6.30 s | 0.036 s | 0.76 s | 0.45 s | 1,438 MiB | 35 MiB |

Beta 1 already indexed plain arrays, so differences in that row are within run-to-run variation.

### Filter timings

`benchmark::profile_filter` times three filters on a generated fixture. On the same PC, the medians of six runs over one million records (three each on the array and wrapped array fixtures) were:

| Filter | Matches | First matches | Full scan | Save as JSON |
| --- | --- | --- | --- | --- |
| Region and active | 11,111 | 0.02 s | 0.40 s | 0.44 s |
| Active is false | 500,000 | 0.02 s | 0.91 s | 0.82 s |
| ID less than 1,000 | 1,000 | under 0.01 s | 1.11 s | 0.99 s |

### Table timings

`benchmark::profile_table` opens the table on a generated fixture and scrolls 600 steps of eight rows. On the same PC with one million records, three runs opened the table in 21–29 ms. A step took 4.4–4.6 ms at the median, 18 ms at the 95th percentile and 33 ms at most.

## More from DAB Worx

**More apps** in the status bar lists our other apps. The list is in the public `KrunchMuffin/dabworx-apps` repository, so it changes without a new build. Rune asks GitHub for it at most once a day, and only while automatic updates are on. **Help > Show more DAB Worx apps** turns the list off.

`src/apps_feed.rs` checks everything in the list, and `more-apps/` holds the copy shown until the first download. The Tauri app has its own copy of `apps_feed.rs` with the same rules, so change both together. In debug builds, `DABWORX_APPS_URL` reads the list from another address, such as a local test server.
