# JSONinja for Rune

This experimental Windows viewer runs independently of the Tauri app. From PowerShell with Rustup and the MSVC build tools installed, run

```powershell
Set-Location F:\JSONinja\src-rune
cargo run --locked
```

Choose **Open file** for UTF-8 JSON, JSONL or NDJSON. Click a branch to toggle it. **Find** searches keys and values and shows matching nodes with their parents. **Clear** restores the folded tree. The gutter counts nodes in document order. Braces and brackets show child counts.

For top-level arrays and JSON Lines files of at least 1 MiB with more than 256 records, the viewer keeps the UTF-8 source and an index of record boundaries in memory. It builds a tree for up to 256 records at a time. **First**, **Previous**, **Next** and **Last** change the displayed range. **Last** starts at the final record. Enter a one-based position in **Record #** and press **Go** to jump directly. Array labels retain their original zero-based indices. The gutter and fold controls apply to the current page.

**Find** scans the entire document. During search, navigation uses positions within matching records. Clearing search returns to the first page. Page changes rebuild the tree and reset local folds. Loading and searching run on the UI thread. The initial scan checks JSON structure. Errors that require decoding a value can appear when visiting its page.

Other documents, including top-level objects, still use a full tree. Very large individual records can require substantial memory. Duplicate keys resolve to the last value. There is no editing, saving, tab management, JSONC or JSON5 support.

Run the tests and render a real file without opening a window in a fresh PowerShell session.

```powershell
Set-Location F:\JSONinja\src-rune
cargo test --locked
$env:JSONINJA_FILE = (Resolve-Path ..\package-lock.json).Path
cargo run --locked -- --snap target/real.png
```

## Background performance test

Generate a UTF-8 array fixture and run the release-mode test without opening a window. The test records the time to parse, lay out the first frame and process a wheel event. It then checks 100 scroll steps and clicks **Last** to verify the final ID and message. Times for those first three milestones are cumulative seconds. Scroll percentiles and the last-record jump use milliseconds. These are runtime timings and exclude desktop presentation.

```powershell
Set-Location F:\JSONinja\src-rune
python benchmark.py 1000000
$env:JSONINJA_FILE = (Resolve-Path target/1000000.json).Path
cargo test --release --locked benchmark::profile_array -- --ignored --nocapture
```
