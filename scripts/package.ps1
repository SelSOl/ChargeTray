# Run in PowerShell 7 with the MSVC Rust toolchain and its rust-docs component.
#Requires -Version 7.0
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    if ((rustc -Vv) -notcontains 'host: x86_64-pc-windows-msvc' -or
        ($env:CARGO_BUILD_TARGET -and $env:CARGO_BUILD_TARGET -ne 'x86_64-pc-windows-msvc')) {
        throw 'Use the x86_64-pc-windows-msvc Rust host and target.'
    }
    $rustNotices = Join-Path (rustc --print sysroot) 'share/doc/rust/COPYRIGHT-library.html'
    if (!(Test-Path -LiteralPath $rustNotices)) { throw 'Install rust-docs for this toolchain.' }
    & "$PSScriptRoot/update-notices.ps1" -Check
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $target = Join-Path ([IO.Path]::GetTempPath()) 'ChargeTray/public-build'
    $flags = @(
        "--remap-path-prefix=$HOME=/home"
        "--remap-path-prefix=$cargoHome=/cargo"
        "--remap-path-prefix=$target=/build"
        "--remap-path-prefix=$PWD=/source"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    & .\build.ps1 -TargetDir $target
    $exe = Get-Item -LiteralPath 'bin/ChargeTray.exe'
    $bytes = [IO.File]::ReadAllBytes($exe.FullName)
    $text = [Text.Encoding]::ASCII.GetString($bytes).Replace([string][char]0,'').Replace('/','\')
    foreach ($path in @($HOME,$cargoHome,$target,$PWD.Path,'\Users\')) {
        if ($text.Contains($path.Replace('/','\'), [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Unexpected local path in executable'
        }
    }
    $version = $exe.VersionInfo.ProductVersion
    $output = New-Item -ItemType Directory -Force -Path 'dist'
    $zip = Join-Path $output.FullName "ChargeTray-$version-windows-x86_64.zip"
    $files = @($exe.FullName, 'LICENSE', 'THIRD_PARTY_NOTICES.txt', $rustNotices, 'README.md', 'README.ru.md', 'docs')
    Compress-Archive -LiteralPath $files -DestinationPath $zip -Force
    Get-FileHash -LiteralPath $zip -Algorithm SHA256
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}
