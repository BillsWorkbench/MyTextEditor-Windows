# Generate the license bundle used by both local and packaged executables.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $meta = cargo metadata --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read package metadata' }
    $dist = Join-Path $PSScriptRoot 'target\dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $notice = foreach ($pkg in $meta.packages) {
        if ($pkg.id -eq $meta.resolve.root) {
            $version = $pkg.version
            continue
        }
        "$($pkg.name) $($pkg.version) ($($pkg.license))"
        $licenses = Get-ChildItem -LiteralPath (Split-Path $pkg.manifest_path) -File -Filter 'LICENSE*'
        if (!$licenses) { throw "Missing notices for $($pkg.name)" }
        foreach ($license in $licenses) { [IO.File]::ReadAllText($license.FullName) }
    }
    $path = Join-Path $dist 'THIRD-PARTY.txt'
    $contents = ($notice -join [Environment]::NewLine) + [Environment]::NewLine
    if (!(Test-Path -LiteralPath $path) -or [IO.File]::ReadAllText($path) -cne $contents) {
        [IO.File]::WriteAllText($path, $contents)
    }
    return $version
} finally { Pop-Location }
