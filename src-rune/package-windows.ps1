# Package the locked release build. No signing, registration or publication.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read Cargo metadata' }
    $version = $metadata.packages[0].version
    $hostLine = rustc -vV | Select-String '^host: x86_64-pc-windows-msvc$'
    if (!$hostLine) { throw 'Run on Windows x64 with the MSVC toolchain' }
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $dir = Join-Path $metadata.target_directory 'release'
    $exe = Join-Path $dir 'jsoninja-rune.exe'
    $name = "JSONinja-Rune-$version-windows-x86_64-portable.zip"
    $zip = Join-Path $dir $name
    Compress-Archive -LiteralPath $exe,'README.md','..\LICENSE' -DestinationPath $zip -Force
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
    try {
        if ($archive.Entries.Count -ne 3) { throw 'Unexpected package contents' }
        $stream = $archive.GetEntry('jsoninja-rune.exe').Open()
        try {
            $hash = (Get-FileHash -InputStream $stream).Hash
            if ($hash -ne (Get-FileHash $exe).Hash) { throw 'Binary verification failed' }
        } finally { $stream.Dispose() }
    } finally { $archive.Dispose() }
    "$((Get-FileHash $zip).Hash.ToLowerInvariant())  $name" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    Get-Content -LiteralPath "$zip.sha256"
} finally { Pop-Location }
