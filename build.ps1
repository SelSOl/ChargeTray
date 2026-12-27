# Keep Cargo intermediates out of the synced project folder.
[CmdletBinding()]
param(
    [string] $TargetDir = $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else {
        Join-Path ([System.IO.Path]::GetTempPath()) 'ChargeTray\cargo'
    })
)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    cargo build --locked --release --target-dir $TargetDir
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }

    $destination = Join-Path $PSScriptRoot 'bin\ChargeTray.exe'
    $running = Get-Process -Name ChargeTray -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $destination }
    if ($running) {
        throw 'Exit ChargeTray using its tray menu before replacing the running executable.'
    }

    New-Item -ItemType Directory -Force -Path (Join-Path $PSScriptRoot 'bin') | Out-Null
    Copy-Item -LiteralPath (Join-Path $TargetDir 'release\charge-tray.exe') -Destination $destination -Force
    Write-Output $destination
} finally {
    Pop-Location
}
