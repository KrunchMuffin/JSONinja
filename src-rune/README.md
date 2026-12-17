# JSONinja for Rune

This experimental Windows viewer runs independently of the Tauri app. From PowerShell with Rustup and the MSVC build tools installed, run

```powershell
Set-Location F:\JSONinja\src-rune
cargo run --locked
```

Choose **Open file** for UTF-8 JSON, JSONL or NDJSON. Click a branch to toggle it. **Find** searches keys and values and shows matching nodes with their parents. **Clear** restores the folded tree. The gutter counts nodes in document order. Braces and brackets show child counts.

## Large files

For UTF-8 top-level arrays and JSON Lines of at least 1 MiB with enough records to fill a window, Windows reads short, read-only memory maps. The file stays open with shared reads only. Close it before modifying or replacing the source. On Unix the reader uses positional reads. The reader starts with 4 MiB views and retries across boundaries with windows up to 64 MiB. Oversized individual records can fail to load.

The first window opens while a worker scans the file. The count grows during indexing. The worker stores an offset every 1,000 records or roughly 1 MiB of input. **Last** waits for indexing to finish before jumping to the last record. **Record #** and **Go** use one-based positions within the indexed range. Array labels retain the original zero-based indices.

Scrolling near an edge shifts half the decoded window and retains overlapping folds. **First**, **Previous** and **Next** move directly. The scrollbar, gutter and fold controls refer to the current window. Set `JSONINJA_WINDOW_RECORDS` to change the default of 256 records (32–1,024). This bounds record count. Decoded bytes depend on record complexity.

**Find** runs a separate scan and displays matches after it finishes. Navigation then uses matching record positions. **Clear** cancels search and returns to the first window. A later structural error can appear after the first rows are visible. Some errors appear only when decoding a record.

Other documents, including top-level objects, still use a full tree. Very large individual records can require substantial memory. Duplicate keys resolve to the last value. There is no editing, saving, tab management, JSONC or JSON5 support.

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
