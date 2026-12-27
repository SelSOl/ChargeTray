# ChargeTray user guide

Download the ZIP for Windows 11 x64 from [Releases](https://github.com/SelSOl/ChargeTray/releases/latest), extract it and run `ChargeTray.exe`. Look for a number or a lightning bolt near the clock. If the icon is hidden, open the tray overflow and drag it onto the taskbar.

See which [operating systems](../README.md#operating-system-support) ChargeTray supports and which are planned.

## Read the tray icon

The number is the battery percentage of one device. Hover over the icon to see its name at the top of the list, marked with ▶. If several devices report precise percentages, the icon cycles through them once a minute in panel order. Refreshing the readings keeps your place in the cycle.

The icon turns amber at 11–20% and coral at 10% or below. A lightning bolt on the tray icon means there is no exact percentage to show. Open the panel to see whether a device reports a level such as **Low** or **High** instead.

## Controls

| Action | How to do it |
| --- | --- |
| Open the device panel | Left-click the tray icon or launch ChargeTray again. |
| Open the menu | Right-click the tray icon or select **…** in the panel. |
| Switch between cards and a list | Select the list or grid icon beside **…**, or toggle **Compact list** in the menu. |
| Change the theme | Open **Theme** in the menu, then choose **System**, **Light** or **Dark**. |
| Check the batteries now | Select **Refresh** or press **F5**. |
| Move between controls | Press **Tab**, **Shift+Tab** or the up and down arrow keys. |
| Activate a control | Press **Enter** or **Space**. |
| Change pages | Use the mouse wheel, **Page Up** or **Page Down**. |
| Open the native Windows menu | Press the **Menu** key while the panel is open. |
| Hide the panel | Press **Esc**, select the close button or click outside the panel. |
| Stop the app | Open the menu and choose **Quit ChargeTray**. |

## Customize the panel

The compact list fits up to 12 devices per page. Each row shows the device, connection type and battery level. A lightning bolt beside the connection symbol means the device is charging. Switch back to cards to see more detail, including brand names omitted from long model names in the list.

**System** follows the Windows app theme. **Light** and **Dark** keep the panel and ChargeTray menus in your chosen theme when Windows changes. The native Windows menu retains the system appearance. ChargeTray saves the view and theme separately for each Windows user.

![Compact list showing sample device readings](compact.png)

## Change the language

Open the menu and select the globe icon. Each language appears under its native name. Click a language or use the arrow keys and press **Enter**. Press **Esc** to return to the menu.

Choose **Windows default** to follow the Windows display language. If that language is unavailable, ChargeTray uses English. The setting applies to the panel, menus, tray tooltip and `--status` output. Device names stay as reported by the hardware or Windows.

ChargeTray supports Arabic, Bengali, Chinese (Simplified and Traditional), Dutch, English, French, German, Hebrew, Hindi, Indonesian, Italian, Japanese, Korean, Persian, Polish, Portuguese (Brazil and Portugal), Russian, Spanish, Thai, Turkish, Ukrainian, Urdu and Vietnamese.

## Start with Windows

Startup is off by default. To enable it, right-click the tray icon and turn on **Start with Windows**. ChargeTray copies itself to the current user's programs folder, typically `%LOCALAPPDATA%\Programs\ChargeTray\ChargeTray.exe`. The app then runs from that copy, so Windows can start it even when the original download folder is unavailable.

ChargeTray registers the installed copy under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with the `--startup` argument. If the app does not start when you sign in, check **Startup apps** in Task Manager. An administrator policy can also restrict startup.

- **Update** — Quit ChargeTray and run the new version. If startup is enabled, ChargeTray updates the installed copy.
- **Disable startup** — Turn off **Start with Windows**. The installed copy remains available for manual use.
- **Uninstall** — Disable startup, quit ChargeTray and remove the installed executable. You can also remove any copies you extracted manually.

## Missing devices or readings

If a wireless keyboard stops replying, ChargeTray keeps its last battery level in memory for up to 10 minutes from the last successful reading. In both views, a clock, a muted gauge and **Last seen** with the local time identify the saved reading. The notification icon skips saved percentages. The time in the panel footer refers to the latest scan of all devices.

The next successful reading replaces the saved value automatically. Further missed replies do not extend the 10 minutes. After that, a missing keyboard disappears and a keyboard that still responds without a battery level shows **No data**. Unplugging a Logitech receiver clears its missing keyboards on the next scan. Closing the app clears the history. The `--status` command always reports a fresh scan.

ChargeTray checks batteries every two minutes and after device changes or wake. Opening the panel refreshes readings older than 15 seconds. If a device is asleep, wake it and press **F5**. Some drivers and receivers do not expose battery levels. See [hardware support](../README.md#hardware-support) for details.
