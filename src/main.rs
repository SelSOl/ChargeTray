#![windows_subsystem = "windows"]
mod bluetooth;
mod canvas;
mod hardware;
mod i18n;
mod icon;
mod install;
mod logitech;
mod motion;
mod panel;
mod razer;
mod standard;
mod startup;
mod tray;
mod version;

use crate::i18n::t;
use std::io::Write;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Link {
    Bluetooth,
    Radio,
    Usb,
}

impl Link {
    fn label(self) -> &'static str {
        match self {
            Self::Bluetooth => "Bluetooth",
            Self::Radio => t().radio,
            Self::Usb => "USB",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Band {
    Critical,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Level {
    Percent(u8),
    Text(Band),
    Unknown,
}

impl Level {
    fn percent(&self) -> Option<u8> {
        match self {
            Self::Percent(n @ 0..=100) => Some(*n),
            _ => None,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Text(band) => match band {
                Band::Critical => t().critical,
                Band::Low => t().low,
                Band::Medium => t().medium,
                Band::High => t().high,
            }
            .into(),
            _ => self
                .percent()
                .map_or_else(|| t().unknown.to_owned(), |p| format!("{p} %")),
        }
    }
}

#[derive(Clone, Debug)]
struct Device {
    name: String,
    kind: Option<hardware::Kind>,
    link: Link,
    level: Level,
    charging: bool,
}

impl Device {
    fn kind(&self) -> hardware::Kind {
        self.kind
            .unwrap_or_else(|| hardware::infer_kind(&self.name))
    }

    fn connection(&self) -> String {
        let link = self.link.label();
        if self.charging {
            format!("{link}  ·  {}", t().charging)
        } else {
            link.to_owned()
        }
    }
}

// Keep readings language-neutral until they reach the UI or the command line.
#[derive(Debug)]
enum ScanError {
    DeviceListChanged,
    Failed,
    Technical(String),
}
impl ScanError {
    fn label(&self) -> &str {
        match self {
            Self::DeviceListChanged => t().changed,
            Self::Failed => t().failed,
            Self::Technical(text) => text,
        }
    }
}

#[derive(Default, Debug)]
struct Reading {
    devices: Vec<Device>,
    errors: Vec<ScanError>,
    time: String,
}

impl Reading {
    fn percentage_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.devices
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.level.percent().map(|_| i))
    }

    fn icon_from(&self, start: usize) -> Option<usize> {
        self.percentage_indices()
            .find(|&i| i >= start)
            .or_else(|| self.percentage_indices().next())
    }

    // The scan is sorted by name. Insertions, removals and changed levels must
    // not restart the rotation. Match the occurrence for identical models.
    fn retain_icon(&self, previous: &Self, index: usize) -> Option<usize> {
        let current = previous.devices.get(index)?;
        let same = |d: &Device| d.name == current.name && d.link == current.link;
        let ordinal = previous.devices[..index].iter().filter(|d| same(d)).count();
        let (i, device) = self
            .devices
            .iter()
            .enumerate()
            .filter(|(_, d)| same(d))
            .nth(ordinal)?;
        device.level.percent().map(|_| i)
    }

    fn summary(&self, detail: bool, selected: Option<usize>) -> String {
        let mut lines = Vec::new();
        for (i, d) in self.devices.iter().enumerate() {
            let info = if detail {
                format!(" ({})", d.connection())
            } else if d.charging {
                " ⚡".to_owned()
            } else {
                String::new()
            };
            let line = format!("{}{}  ·  {}", d.name, info, d.level.label());
            if selected == Some(i) {
                // The shell truncates long tooltips. Always lead with the active device.
                lines.insert(0, format!("▶ {line}"));
            } else {
                lines.push(line);
            }
        }
        if self.time.is_empty() {
            lines.push(t().checking.into());
        } else if self.devices.is_empty() && self.errors.is_empty() {
            lines.push(t().empty.into());
        }
        lines.extend(self.errors.iter().map(|e| e.label().to_owned()));
        lines.join("\n")
    }
}

fn scan() -> Reading {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut data = Reading::default();
    match hidapi::HidApi::new() {
        Ok(api) => {
            data.devices.extend(logitech::scan(&api));
            data.devices.extend(razer::scan(&api));
            data.devices.extend(standard::scan(&api));
        }
        Err(e) => data
            .errors
            .push(ScanError::Technical(format!("USB HID ({e})"))),
    }
    match bluetooth::scan() {
        Ok(devices) => data.devices.extend(devices),
        Err(e) => data.errors.push(e),
    }
    for device in &mut data.devices {
        device.name = device.name.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    data.devices.sort_by_key(|d| d.name.to_lowercase());
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    data.time = format!("{:02}:{:02}:{:02}", now.wHour, now.wMinute, now.wSecond);
    data
}

fn main() {
    i18n::init();
    let mode = std::env::args_os().nth(1);
    let mode = mode.as_deref().and_then(|arg| arg.to_str());
    if matches!(mode, Some("--status" | "--licenses")) {
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
        if mode == Some("--licenses") {
            let _ = writeln!(
                std::io::stdout(),
                "{}\n{}",
                include_str!("../LICENSE"),
                include_str!("../THIRD_PARTY_NOTICES.txt")
            );
            return;
        }
        let data = scan();
        let _ = writeln!(std::io::stdout(), "{}", data.summary(true, None));
        if !data.errors.is_empty() {
            std::process::exit(1);
        }
        return;
    }
    let launch = match mode {
        Some("--startup") => tray::Launch::SignIn,
        Some("--show") => tray::Launch::Show,
        _ => tray::Launch::Manual,
    };
    if let Err(message) = tray::run(launch) {
        tray::show_error(&message);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(items: &[(&str, u8)]) -> Reading {
        Reading {
            devices: items
                .iter()
                .map(|&(name, pct)| Device {
                    name: name.into(),
                    kind: None,
                    link: Link::Radio,
                    level: Level::Percent(pct),
                    charging: false,
                })
                .collect(),
            time: "12:00:00".into(),
            ..Reading::default()
        }
    }

    #[test]
    fn equal_percentages_still_rotate_and_the_tooltip_leads_with_the_selection() {
        let data = sample(&[("Keys", 50), ("Mouse", 50), ("Pad", 100)]);
        let mut start = 0;
        for expected in [0, 1, 2, 0] {
            let i = data.icon_from(start).unwrap();
            assert_eq!(i, expected);
            start = i + 1;
        }
        assert_eq!(
            data.summary(false, Some(1)),
            "▶ Mouse  ·  50 %\nKeys  ·  50 %\nPad  ·  100 %"
        );
        assert!(
            data.summary(true, None)
                .starts_with(&format!("Keys ({})", t().radio))
        );
    }

    #[test]
    fn refresh_tracks_the_same_model_link_and_occurrence() {
        let old = sample(&[("Keys", 50), ("Mouse", 70), ("Mouse", 10)]);
        let mut new = sample(&[("Buds", 99), ("Keys", 51), ("Mouse", 71), ("Mouse", 9)]);
        assert_eq!(new.retain_icon(&old, 2), Some(3));
        new.devices[3].level = Level::Unknown;
        assert_eq!(new.retain_icon(&old, 2), None);
        new.devices[1].link = Link::Bluetooth;
        assert_eq!(new.retain_icon(&old, 0), None);
        new.devices.clear();
        assert_eq!(new.retain_icon(&old, 1), None);
        assert_eq!(new.icon_from(1), None);
    }

    #[test]
    fn icon_wraps_and_skips_non_numeric_levels() {
        let mut reading = Reading::default();
        for level in [Level::Unknown, Level::Text(Band::Low), Level::Percent(101)] {
            reading.devices.push(Device {
                name: "Test".into(),
                kind: None,
                link: Link::Bluetooth,
                level,
                charging: false,
            });
        }
        assert_eq!(reading.icon_from(0), None);
        reading.devices[1].level = Level::Percent(86);
        assert_eq!(reading.icon_from(2), Some(1));
        reading.devices[2].level = Level::Percent(37);
        assert_eq!(reading.icon_from(0), Some(1));
        assert_eq!(reading.icon_from(2), Some(2));
        assert_eq!(reading.icon_from(3), Some(1));
        reading.devices[0].level = Level::Percent(0);
        assert_eq!(reading.icon_from(3), Some(0));
    }
}
