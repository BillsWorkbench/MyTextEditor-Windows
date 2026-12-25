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
    $env:MTE_VERSION = & "$PSScriptRoot\notices.ps1"
    $dist = Join-Path $PSScriptRoot 'target\dist'
    python .\resources.py
    if ($LASTEXITCODE) { throw 'Creating Windows resources requires Python 3.11 or newer' }
    $setupRes = Join-Path $PSScriptRoot 'target\setup.res'
    $appRes = Join-Path $PSScriptRoot 'target\editor.res'
    cargo rustc --release --locked -- -C "link-arg=$appRes"
    if ($LASTEXITCODE) { throw 'Standalone build failed' }
    $app = "$dist\MyTextEditor-$env:MTE_VERSION-x64.exe"
    Copy-Item -LiteralPath 'target\release\mytexteditor-native.exe' -Destination $app -Force
    $setup = "$dist\MyTextEditor-Setup-x64.exe"
    $flags = @()
    if ($env:RUSTFLAGS) { $flags = $env:RUSTFLAGS.Split(' ',[StringSplitOptions]::RemoveEmptyEntries) }
    rustc @flags --edition 2024 -C opt-level=s -C strip=symbols -C panic=abort -C "link-arg=$setupRes" setup.rs -o $setup
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    foreach ($binary in $app,$setup) {
        $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($binary)
        if ($info.ProductVersion -ne $env:MTE_VERSION -or $info.FileVersion -ne $env:MTE_VERSION) { throw "Incorrect version resource in $binary" }
    }
    $portable = "$dist\MyTextEditor-Rust-x64.zip"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $payload = @{
        'MyTextEditor.exe'='target\release\mytexteditor-native.exe'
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
    Get-FileHash -LiteralPath $app,$portable,$setup
} finally {
    $env:MTE_VERSION = $previousVersion
    Pop-Location
}
