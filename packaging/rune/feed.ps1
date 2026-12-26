# Run from repository root with the standard Tauri signer environment.
# Only use a staging directory containing verified builds from this commit.
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
$dir = (Resolve-Path -LiteralPath $Directory).Path
$metadata = cargo metadata --no-deps --locked --manifest-path src-rune/Cargo.toml --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'Cannot determine app version' }
$version = $metadata.packages[0].version
$base = "JSONinja-Rune-$version"
$platforms = [ordered]@{
    'windows-x86_64' = "$base-windows-x86_64-setup.exe"
    'macos-aarch64' = "$base-macos-universal.dmg"
    'macos-x86_64' = "$base-macos-universal.dmg"
    'linux-x86_64' = "$base-linux-x86_64.AppImage"
}
$files = @($platforms.Values) + "$base-windows-x86_64-portable.zip" | Sort-Object -Unique
foreach ($name in $files) {
    if (!(Test-Path -LiteralPath "$dir/$name" -PathType Leaf)) { throw "Missing $name" }
}
$signer = (Resolve-Path node_modules/.bin/tauri.cmd).Path
foreach ($name in $files) {
    & $signer signer sign --app-version $version "$dir/$name" | Out-Null
    if ($LASTEXITCODE) { throw "Signing failed for $name" }
}
$feed = [ordered]@{version=$version; platforms=[ordered]@{}}
foreach ($target in $platforms.Keys) {
    $name = $platforms[$target]
    $feed.platforms[$target] = [ordered]@{
        url="https://github.com/KrunchMuffin/JSONinja/releases/download/rune-beta/$name"
        signature=(Get-Content -LiteralPath "$dir/$name.sig" -Raw).Trim()
    }
}
$feed | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$dir/rune-latest.json" -Encoding utf8NoBOM
$manifest = @($files) + @($files | ForEach-Object { "$_.sig" }) + 'rune-latest.json'
$lines = $manifest | Sort-Object | ForEach-Object {
    "$((Get-FileHash -LiteralPath "$dir/$_").Hash.ToLowerInvariant())  $_"
}
# sha256sum on Mac and Linux rejects Windows line endings.
"$($lines -join "`n")`n" | Set-Content -LiteralPath "$dir/SHA256SUMS" -Encoding ascii -NoNewline
