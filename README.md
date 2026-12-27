# ChargeTray

[Download for Windows 11 x64](https://github.com/SelSOl/ChargeTray/releases/latest) · [OS support](#operating-system-support) · [User guide](docs/user-guide.md)

ChargeTray shows the battery levels of wireless keyboards, mice, headphones and other peripherals in the Windows 11 notification area. It runs locally, without an account or a network service.

![ChargeTray showing sample battery levels in dark mode, the compact list with a Last seen timestamp in light mode, and the theme selector](docs/overview-0.6.1.png)

## Operating system support

| Platform | Status |
| --- | --- |
| Windows 11 (x64) | Officially supported and tested. |
| Windows 11 (ARM64) | No native ARM64 build is available. |
| Windows 10 and earlier | These versions will not receive official support. |
| Linux (Ubuntu and Linux Mint) | Support is planned. |
| macOS | No ChargeTray port is planned because a native macOS app already shows peripheral battery levels. |

## Get started

1. Download the ZIP for Windows 11 x64 from [Releases](https://github.com/SelSOl/ChargeTray/releases/latest). Extract the archive and run `ChargeTray.exe`.
2. Find the percentage or lightning bolt beside the clock. If Windows hides it, open the tray overflow and drag the icon onto the taskbar.
3. Left-click to see all readings. Right-click to change the view, theme, language or startup settings.

The tray icon rotates through devices with a reported percentage once a minute. Hover over it to see which device is marked ▶. Amber means 11–20% and coral means 0–10%. A lightning bolt appears when no exact percentage is available. The panel still lists devices that report only a battery category.

ChargeTray checks batteries every two minutes, on device changes and after wake. Opening the panel also refreshes readings older than 15 seconds. If a keyboard stops responding, the panel keeps its last reading for up to 10 minutes. A clock and **Last seen** show when the reading was taken. The tray icon cycles through live percentages only.

Wake a device and press **F5** to check it immediately. Closing the panel keeps the tray icon running. Choose **Quit ChargeTray** to exit.

## Hardware support

| Connection | How ChargeTray reads the battery |
| --- | --- |
| Bluetooth Classic and Bluetooth LE | Battery level and connection state reported by Windows. Profiles for one device are grouped. The Bluetooth device class helps distinguish headphones from speakers. |
| Logitech Bolt and Unifying | HID++ queries through receivers with USB IDs `046D:C548`, `046D:C52B` and `046D:C532`. Some models report categories only. |
| Razer HyperSpeed | Battery and charging status via HID for [supported mouse models](https://github.com/SelSOl/ChargeTray/blob/main/src/razer.rs). |
| Other USB HID receivers | The standard Battery Strength field, when exposed in a HID feature report. |

Hardware checks covered a Bolt keyboard, a HyperSpeed mouse and a Bluetooth headset. Support depends on what the device and driver expose. ChargeTray does not pair devices, change peripheral settings or upload readings.

## Preferences

Select the list icon next to **…** to switch from cards to a **Compact list**. Select the grid icon to return to cards. The **Theme** menu lets you choose **System**, **Light** or **Dark**. ChargeTray remembers both preferences and respects the Windows animation setting.

![Compact list in the light theme](docs/compact.png)

The interface follows the Windows display language by default, with English as the fallback. The globe icon opens a picker with 25 options across 23 languages. The selection takes effect immediately and is stored in `HKCU\Software\ChargeTray\Language`.

**Start with Windows** is optional. Enabling it installs a per-user copy, normally at `%LOCALAPPDATA%\Programs\ChargeTray\ChargeTray.exe`, and registers that copy under the current user's Run key. No administrator access is required. To upgrade, quit ChargeTray and run the newer executable. If startup is enabled, the installed copy updates automatically. To uninstall, turn off startup, quit and remove the installed executable.

## Build from source

Use the Rust MSVC toolchain for `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools and the Windows SDK. Run these commands in PowerShell from the repository root.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
.\build.ps1
.\bin\ChargeTray.exe --show
```

Use `--status` for a single scan or `--licenses` to print the embedded notices. Pipe either command to `Out-String` in PowerShell. Both commands exit without adding another tray icon.

Translations are embedded at build time. Add a UTF-8 catalog under [src/locales](https://github.com/SelSOl/ChargeTray/tree/main/src/locales) using the keys in `en.txt`. The build checks that every catalog has the same keys and time placeholder.

## License and distribution

ChargeTray is released under the [MIT license](LICENSE). Dependencies retain their own licenses. [Third-party notices](THIRD_PARTY_NOTICES.txt) list the selected terms for the pinned Windows build, including the native HIDAPI code distributed under BSD-3-Clause.

Use `.\scripts\package.ps1` in PowerShell 7 with the Rust `rust-docs` component installed to create a distribution ZIP. Keep the included license and notice files with the executable. After dependency changes, review the licenses and any bundled code before regenerating notices with `.\scripts\update-notices.ps1`.

ChargeTray is an independent project. Product names identify compatible hardware. The Rust implementation uses [OpenRazer](https://github.com/openrazer/openrazer/tree/master/driver) as a reference for USB identifiers and packet layouts. No OpenRazer driver is distributed with this app.
