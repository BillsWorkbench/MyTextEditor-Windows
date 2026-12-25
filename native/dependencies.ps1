# Run in the native directory. No machine-wide DLL installation.
param([string]$Archive)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$dest = Join-Path $PSScriptRoot 'target\release'
New-Item -ItemType Directory -Path $dest -Force | Out-Null
if (!$Archive) {
    $Archive = Join-Path $PSScriptRoot 'target\wscite570.zip'
    if (!(Test-Path -LiteralPath $Archive)) {
        Invoke-WebRequest https://www.scintilla.org/wscite570.zip -OutFile $Archive
    }
}
if ((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne '2a3913b267d1b243715751fa25231bf0dc0cee023823d12311358e08349133f9') {
    throw 'Unexpected SciTE archive. Check the source and version before retrying.'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Archive).Path)
try {
    foreach ($name in 'Scintilla.dll','Lexilla.dll') {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry("wscite/$name"), (Join-Path $dest $name), $true)
    }
} finally { $zip.Dispose() }
Copy-Item -Path '*-license.txt' -Destination $dest
& "$PSScriptRoot\notices.ps1" | Out-Null
