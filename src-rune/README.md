# JSONinja for Rune

This experimental Windows viewer runs independently of the Tauri app. From PowerShell with Rustup and the MSVC build tools installed, run

```powershell
Set-Location F:\JSONinja\src-rune
cargo run --locked
```

Choose **Open file** for UTF-8 JSON, JSONL or NDJSON. Click a branch to toggle it. **Find** searches keys and values and shows matching nodes with their parents. **Clear** restores the folded tree. The gutter counts nodes in document order. Braces and brackets show child counts.

The viewer keeps the parsed tree in memory and renders rows on demand. Loading and searching run on the UI thread. Duplicate keys resolve to the last value. A malformed record stops the load and keeps the previous tree. There is no editing, saving, tab management, JSONC or JSON5 support.

Run the tests and render a real file without opening a window in a fresh PowerShell session.

```powershell
Set-Location F:\JSONinja\src-rune
cargo test --locked
$env:JSONINJA_FILE = (Resolve-Path ..\package-lock.json).Path
cargo run --locked -- --snap target/real.png
```
