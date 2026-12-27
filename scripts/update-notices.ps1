# Rebuild from the exact Cargo.lock after reviewing changes to dependencies and vendored code.
[CmdletBinding()]
param([switch] $Check)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $packages = $metadata.packages | Where-Object source | Sort-Object name
    function Get-ChargeTrayPackages([string] $Edges) {
        $tree = cargo tree --locked --target x86_64-pc-windows-msvc --edges $Edges --prefix none --format '{p}'
        if ($LASTEXITCODE) { throw 'cargo tree failed' }
        $tree | ForEach-Object { ($_ -split ' ')[0] } | Sort-Object -Unique
    }
    $normal = Get-ChargeTrayPackages 'normal'
    $active = Get-ChargeTrayPackages 'normal,build'
    $summary = [Collections.Generic.List[string]]::new()
    $notices = [Collections.Generic.List[string]]::new()
    $summary.Add(@'
ChargeTray | Third-party software notices
========================================

The original ChargeTray code is distributed under the MIT license in LICENSE.
Third-party components retain their own licenses. This inventory covers the
locked dependency graph for the Windows x64 MSVC release.

APP    Normal dependency of the Windows application
BUILD  Only needed to build the Windows application
LOCK   Additional package in Cargo.lock, outside this target's active graph

For multi-licensed components the table gives the option used for this release.
The notices below are taken from the packages supplied by Cargo.

Scope    Component                              Selected license
-----    ------------------------------------   ------------------------
'@)
    foreach ($pkg in $packages) {
        $name = $pkg.name
        $version = $pkg.version
        $root = Split-Path -Parent $pkg.manifest_path
        $scope = if ($name -in $normal) { 'APP' } elseif ($name -in $active) { 'BUILD' } else { 'LOCK' }
        $chosen = switch ($pkg.license) {
            'BSD-2-Clause' { 'BSD-2-Clause' }
            'BSD-3-Clause' { 'BSD-3-Clause' }
            'MIT' { 'MIT' }
            'MIT OR Apache-2.0' { 'MIT' }
            'MIT/Apache-2.0' { 'MIT' }
            'Apache-2.0 OR MIT' { 'MIT' }
            'Zlib OR Apache-2.0 OR MIT' { 'MIT' }
            '(MIT OR Apache-2.0) AND Unicode-3.0' { 'MIT AND Unicode-3.0' }
            default { throw "Review license of $name $version ($($pkg.license))" }
        }
        $summary.Add(('{0,-8} {1,-38} {2}' -f $scope, "$name $version", $chosen))
        $license = Get-ChildItem -LiteralPath $root -File |
            Where-Object Name -Match '^(license-mit|license|license\.txt)$' | Select-Object -First 1
        if (!$license) { throw "Missing license for $name" }
        $notices.Add("=== $name $version | $chosen ===")
        $notices.Add("https://crates.io/crates/$name/$version")
        # Additional source-header attributions in the reviewed crates.
        switch ($name) {
            'arrayvec' { $notices.Add('Copyright 2012-2016 The Rust Project Developers.') }
            'log' { $notices.Add("Copyright 2014-2015 The Rust Project Developers.") }
            'hidapi' {
                if ($version -ne '2.6.7') { throw 'Review the bundled HIDAPI version and notices' }
                $notices.Add('Copyright (c) 2015 Osspial All Rights Reserved.')
                $notices.Add('Copyright (c) 2018 Roland Ruckerbauer All Rights Reserved.')
            }
            { $_ -in @('tiny-skia','tiny-skia-path') } {
                $notices.Add('Copyright 2006, 2008, 2009, 2011 The Android Open Source Project')
                $notices.Add('Copyright 2011, 2012, 2014, 2016, 2018 Google Inc.')
                $notices.Add('Copyright 2020 Yevhenii Reizner')
            }
        }
        $notices.Add('')
        $notices.Add([IO.File]::ReadAllText($license.FullName).TrimEnd())
        $notices.Add('')
        if ($chosen -match 'Unicode-3.0') {
            $notices.Add([IO.File]::ReadAllText((Join-Path $root 'LICENSE-UNICODE')).TrimEnd())
            $notices.Add('')
        }
        if ($name -eq 'hidapi') {
            $summary.Add('APP      HIDAPI 0.15.0 (native Windows code)    BSD-3-Clause')
            $notices.Add(@'
=== HIDAPI 0.15.0 | BSD-3-Clause ===
https://github.com/libusb/hidapi/tree/hidapi-0.15.0

The Rust hidapi crate builds a copy of the native Windows implementation.
HIDAPI offers three license options. This distribution uses the BSD option.

Alan Ott, Signal 11 Software and the libusb/hidapi Team
Copyright 2022, All Rights Reserved.
Copyright 2023, All Rights Reserved.
'@)
            $notices.Add([IO.File]::ReadAllText((Join-Path $root 'etc/hidapi/LICENSE-bsd.txt')).TrimEnd())
            $notices.Add('')
        }
    }
    $summary.Add(@'

The release archive includes COPYRIGHT-library.html from the Rust toolchain.
It contains the standard library's licensing and third-party information.
Windows APIs, OS fonts and the system C runtime are used on the host.
No fonts, Windows DLLs, vendor SDKs or third-party drivers are bundled.

Protocol reference for USB identifiers and report layout
https://github.com/openrazer/openrazer/tree/master/driver
ChargeTray implements its own HID queries in Rust.

'@)
    $text = (($summary + $notices) -join [Environment]::NewLine).Replace([Environment]::NewLine, [string][char]10)
    $text = $text.Replace(([string][char]13 + [char]10),[string][char]10)
    $file = Join-Path (Get-Location) 'THIRD_PARTY_NOTICES.txt'
    if ($Check) {
        if (![IO.File]::Exists($file) -or [IO.File]::ReadAllText($file) -cne $text) {
            throw 'Notices have changed. Review dependencies and regenerate THIRD_PARTY_NOTICES.txt.'
        }
    } else {
        [IO.File]::WriteAllText($file, $text, [Text.UTF8Encoding]::new($false))
    }
} finally {
    Pop-Location
}
