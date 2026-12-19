# Validate local signatures and optionally compare every asset with GitHub.
param([Parameter(Mandatory)][string]$Directory, [long]$ReleaseId = 0)
$ErrorActionPreference = 'Stop'
$dir = (Resolve-Path -LiteralPath $Directory).Path
$feed = Get-Content -LiteralPath "$dir/rune-latest.json" -Raw | ConvertFrom-Json -AsHashtable
$version = $feed.version
$base = "JSONinja-Rune-$version"
$expected = @{
    'windows-x86_64' = "$base-windows-x86_64-setup.exe"
    'macos-aarch64' = "$base-macos-universal.dmg"
    'macos-x86_64' = "$base-macos-universal.dmg"
    'linux-x86_64' = "$base-linux-x86_64.AppImage"
}
if ($feed.platforms.Count -ne $expected.Count) { throw 'Unexpected platform count' }
foreach ($target in $expected.Keys) {
    $file = $expected[$target]
    $entry = $feed.platforms[$target]
    if ($entry.url -cne "https://github.com/KrunchMuffin/JSONinja/releases/download/rune-beta/$file" -or
        $entry.signature -cne (Get-Content -Raw -LiteralPath "$dir/$file.sig").Trim()) {
        throw "Incorrect feed entry for $target"
    }
}
$packages = @($expected.Values) + "$base-windows-x86_64-portable.zip" | Sort-Object -Unique
$names = @($packages) + @($packages | ForEach-Object { "$_.sig" }) + 'rune-latest.json'
$hashes = @{}
$checks = $names | Sort-Object | ForEach-Object {
    $hashes[$_] = (Get-FileHash -LiteralPath "$dir/$_").Hash.ToLowerInvariant()
    "$($hashes[$_])  $_"
}
if (($checks -join "|") -cne ((Get-Content -LiteralPath "$dir/SHA256SUMS") -join "|")) { throw 'Checksum mismatch' }
$hashes['SHA256SUMS'] = (Get-FileHash -LiteralPath "$dir/SHA256SUMS").Hash.ToLowerInvariant()
if (Compare-Object -CaseSensitive @($hashes.Keys) @(Get-ChildItem -LiteralPath $dir -Name)) { throw 'Unexpected local assets' }
$previous = $env:JSONINJA_RELEASE_DIR
Push-Location "$PSScriptRoot/../../src-rune"
try {
    $env:JSONINJA_RELEASE_DIR = $dir
    $meta = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -or $meta.packages[0].version -cne $version) { throw 'Unexpected release version' }
    cargo test --locked --release verify_release_assets -- --ignored --nocapture
    if ($LASTEXITCODE) { throw 'Updater verification failed' }
} finally {
    $env:JSONINJA_RELEASE_DIR = $previous
    Pop-Location
}
if ($ReleaseId) {
    $release = gh api "repos/KrunchMuffin/JSONinja/releases/$ReleaseId" | ConvertFrom-Json
    if ($LASTEXITCODE -or !$release.prerelease -or $release.tag_name -cne 'rune-beta') { throw 'Unexpected release' }
    if (Compare-Object -CaseSensitive @($hashes.Keys) @($release.assets.name)) { throw 'Unexpected GitHub assets' }
    foreach ($asset in $release.assets) {
        if ($asset.state -ne 'uploaded' -or $asset.digest -cne "sha256:$($hashes[$asset.name])") {
            throw "GitHub mismatch for $($asset.name)"
        }
    }
    Write-Output "All $($hashes.Count) GitHub files match."
}
