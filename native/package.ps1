# Run dependencies.ps1 once before building. Only named payload files are included.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$previousVersion = $env:MTE_VERSION
try {
    if ((rustc -vV | Select-String '^host: x86_64-pc-windows-').Count -ne 1) {
        throw 'Use a native Windows x64 Rust toolchain'
    }
    $dlls = @{
        'Scintilla.dll'='5335D1343F73FBF0C70A84DA26DCEC8B4E88D17A5EF392E972A828232156D2FF'
        'Lexilla.dll'='D95C70923D6AC9796642DA739CC0C468B9571FA2EF237B3BAEF0601D0C2D526A'
    }
    foreach ($name in $dlls.Keys) {
        if ((Get-FileHash -LiteralPath "target\release\$name").Hash -ne $dlls[$name]) {
            throw "Unexpected $name. Run dependencies.ps1 first."
        }
    }
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Build failed' }
    $meta = cargo metadata --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read package metadata' }
    $dist = Join-Path $PSScriptRoot 'target\dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $notice = foreach ($pkg in $meta.packages) {
        if ($pkg.id -eq $meta.resolve.root) {
            $env:MTE_VERSION = $pkg.version
            continue
        }
        "$($pkg.name) $($pkg.version) ($($pkg.license))"
        $licenses = Get-ChildItem -LiteralPath (Split-Path $pkg.manifest_path) -File -Filter 'LICENSE*'
        if (!$licenses) { throw "Missing notices for $($pkg.name)" }
        foreach ($license in $licenses) { [IO.File]::ReadAllText($license.FullName) }
    }
    $notice | Set-Content -LiteralPath "$dist\THIRD-PARTY.txt" -Encoding utf8
    $setup = "$dist\MyTextEditor-Setup-x64.exe"
    $flags = @()
    if ($env:RUSTFLAGS) { $flags = $env:RUSTFLAGS.Split(' ',[StringSplitOptions]::RemoveEmptyEntries) }
    rustc @flags --edition 2024 -C opt-level=s -C strip=symbols -C panic=abort setup.rs -o $setup
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    $portable = "$dist\MyTextEditor-Rust-x64.zip"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $payload = @{
        'MyTextEditor.exe'='target\release\mytexteditor-native.exe'
        'Scintilla.dll'='target\release\Scintilla.dll'
        'Lexilla.dll'='target\release\Lexilla.dll'
        'THIRD-PARTY.txt'='target\dist\THIRD-PARTY.txt'
        'README.md'='README.md'
        'scintilla-license.txt'='scintilla-license.txt'
        'lexilla-license.txt'='lexilla-license.txt'
    }
    $tempZip = "$dist\portable-$PID.zip"
    $zip = [IO.Compression.ZipFile]::Open($tempZip, 'Create')
    try {
        foreach ($key in $payload.Keys) {
            $path = Join-Path $PSScriptRoot $payload[$key]
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $path, $key) | Out-Null
        }
    } finally { $zip.Dispose() }
    Move-Item -LiteralPath $tempZip -Destination $portable -Force
    Get-FileHash -LiteralPath $portable,$setup
} finally {
    $env:MTE_VERSION = $previousVersion
    Pop-Location
}
