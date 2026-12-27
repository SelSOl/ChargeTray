//! A brief gap in a keyboard's replies need not remove its row. The displayed
//! snapshot holds all the history we need. Nothing is written to disk.
use crate::{Device, DeviceId, Level, Reading, hardware::Kind, i18n::t};
use std::time::{Duration, Instant};

const RETENTION: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug)]
pub struct LastSeen {
    time: String,
    expires: Instant,
    // At expiry an online keyboard with a failed battery query still belongs
    // in the list, but a missing keyboard should be removed.
    present: bool,
}

impl LastSeen {
    pub fn label(&self) -> String {
        format!("{} · {}", t().last_seen, self.time)
    }
}

fn same_model(a: &Device, b: &Device) -> bool {
    fn model(name: &str) -> &str {
        match name.split_once(' ') {
            Some((brand, model))
                if brand.eq_ignore_ascii_case("logitech") || brand.eq_ignore_ascii_case("logi") =>
            {
                model
            }
            _ => name,
        }
    }
    model(&a.name).eq_ignore_ascii_case(model(&b.name))
}

impl Reading {
    pub fn keep_keyboards(&mut self, previous: &Self, previous_at: Instant, now: Instant) {
        let mut resort = false;
        for old in &previous.devices {
            if old.kind() != Kind::Keys {
                continue;
            }
            let mut current = self.devices.iter_mut().find(|d| d.id == old.id);
            if let Some(device) = &mut current {
                if let DeviceId::Logitech { slot, .. } = device.id
                    && device.name == format!("Logitech #{slot}")
                {
                    // Name and battery queries can time out independently.
                    device.name.clone_from(&old.name);
                    resort = true;
                }
                if device.level != Level::Unknown || !same_model(device, old) {
                    continue;
                }
            }
            if matches!(old.level, Level::Unknown | Level::Percent(101..)) {
                continue;
            }
            let mut last = old.last_seen.clone().unwrap_or_else(|| LastSeen {
                time: previous.time.chars().take(5).collect(),
                expires: previous_at + RETENTION,
                present: false,
            });
            if now >= last.expires {
                continue;
            }

            if let Some(device) = current {
                device.level = old.level.clone();
                device.charging = false;
                last.present = true;
                device.last_seen = Some(last);
            } else {
                // A missing receiver or wired device is a physical disconnect.
                match &old.id {
                    DeviceId::Logitech { receiver, .. }
                        if self
                            .receivers
                            .as_ref()
                            .is_some_and(|ids| !ids.contains(receiver)) =>
                    {
                        continue;
                    }
                    DeviceId::Hid(_) => continue,
                    _ => {}
                }
                // A multi-host keyboard can change transport. Never transfer its
                // level to the other connection or show a second, obsolete row.
                if self
                    .devices
                    .iter()
                    .any(|d| d.link != old.link && d.last_seen.is_none() && same_model(d, old))
                {
                    continue;
                }
                last.present = false;
                let mut held = old.clone();
                held.charging = false;
                held.last_seen = Some(last);
                self.devices.push(held);
                resort = true;
            }
        }
        if resort {
            self.devices.sort_by_key(|d| d.name.to_lowercase());
        }
    }

    pub fn next_expiry(&self) -> Option<Instant> {
        self.devices
            .iter()
            .filter_map(|d| d.last_seen.as_ref().map(|last| last.expires))
            .min()
    }

    pub fn expire_keyboards(&mut self, now: Instant) {
        self.devices.retain_mut(|device| {
            let Some(seen) = &device.last_seen else {
                return true;
            };
            if now < seen.expires {
                return true;
            }
            if !seen.present {
                return false;
            }
            device.last_seen = None;
            device.level = Level::Unknown;
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Band, Link};

    fn keyboard(slot: u8, level: Level) -> Device {
        Device {
            id: DeviceId::Logitech {
                receiver: "bolt".into(),
                slot,
            },
            name: "Logitech MX Keys S".into(),
            link: Link::Radio,
            kind: None,
            level,
            charging: true,
            last_seen: None,
        }
    }

    fn scan(devices: Vec<Device>) -> Reading {
        Reading {
            time: "14:36:21".into(),
            receivers: Some(vec!["bolt".into()]),
            devices,
            ..Reading::default()
        }
    }

    #[test]
    fn missed_pings_keep_the_original_deadline_and_skip_tray_rotation() {
        let t0 = Instant::now();
        let mut mouse = keyboard(2, Level::Percent(75));
        mouse.name = "Logitech MX Master".into();
        mouse.charging = false;
        let start = scan(vec![keyboard(1, Level::Percent(50)), mouse.clone()]);
        let mut first = scan(vec![mouse.clone()]);
        first.keep_keyboards(&start, t0, t0 + Duration::from_secs(120));
        assert_eq!(first.devices.len(), 2);
        assert_eq!(first.devices[0].level, Level::Percent(50));
        assert!(!first.devices[0].charging);
        assert_eq!(first.retain_icon(&start, 0), None);
        assert_eq!(first.icon_from(0), Some(1));
        assert_eq!(first.icon_from(2), Some(1));
        let tip = first.summary(false, Some(1));
        assert!(tip.contains(&format!("{} · 14:36", t().last_seen)));
        assert!(!tip.contains('⚡'));

        first.time = "14:38:21".into();
        let mut repeated = scan(vec![]);
        let expiry = t0 + RETENTION;
        repeated.keep_keyboards(
            &first,
            t0 + Duration::from_secs(120),
            expiry - Duration::from_secs(1),
        );
        assert_eq!(repeated.devices.len(), 1);
        assert_eq!(repeated.icon_from(0), None);
        assert_eq!(repeated.next_expiry(), Some(expiry));
        assert!(repeated.summary(false, None).contains("14:36"));
        repeated.expire_keyboards(expiry);
        assert!(repeated.devices.is_empty());
        assert_eq!(repeated.next_expiry(), None);
    }

    #[test]
    fn unknown_and_missing_names_recover_without_a_duplicate_or_false_charging() {
        let t0 = Instant::now();
        let original = scan(vec![keyboard(1, Level::Text(Band::Low))]);
        let mut unnamed = keyboard(1, Level::Unknown);
        unnamed.name = "Logitech #1".into();
        let mut missed = scan(vec![unnamed]);
        missed.keep_keyboards(&original, t0, t0 + Duration::from_secs(1));
        assert_eq!(missed.devices.len(), 1);
        assert_eq!(missed.devices[0].name, "Logitech MX Keys S");
        assert_eq!(missed.devices[0].level, Level::Text(Band::Low));
        assert!(!missed.devices[0].charging);

        let mut awake = scan(vec![keyboard(1, Level::Percent(0))]);
        awake.keep_keyboards(&missed, t0, t0 + Duration::from_secs(2));
        assert_eq!(awake.devices.len(), 1);
        assert_eq!(awake.devices[0].live_percent(), Some(0));
        assert!(awake.devices[0].charging);
        assert_eq!(awake.next_expiry(), None);
        awake.expire_keyboards(t0 + RETENTION);
        assert_eq!(awake.devices[0].live_percent(), Some(0));
        missed.expire_keyboards(t0 + RETENTION);
        assert_eq!(missed.devices.len(), 1);
        assert_eq!(missed.devices[0].level, Level::Unknown);
        assert!(missed.devices[0].last_seen.is_none());
    }

    #[test]
    fn keyboards_expire_independently_across_partial_scans() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(120);
        let original = scan(vec![
            keyboard(1, Level::Percent(40)),
            keyboard(2, Level::Percent(55)),
        ]);
        let mut partial = scan(vec![keyboard(2, Level::Percent(56))]);
        partial.keep_keyboards(&original, t0, t1);

        // A failed enumeration differs from a successful scan with no receiver.
        let mut failed = Reading::default();
        failed.keep_keyboards(&partial, t1, t1 + Duration::from_secs(120));
        assert_eq!(failed.next_expiry(), Some(t0 + RETENTION));
        failed.expire_keyboards(t0 + RETENTION);
        assert_eq!(failed.devices.len(), 1);
        assert_eq!(failed.devices[0].level, Level::Percent(56));
        assert_eq!(failed.next_expiry(), Some(t1 + RETENTION));
        failed.expire_keyboards(t1 + RETENTION);
        assert!(failed.devices.is_empty());
    }

    #[test]
    fn name_recovery_does_not_depend_on_the_old_battery_level() {
        let t0 = Instant::now();
        let previous = scan(vec![keyboard(1, Level::Unknown)]);
        let mut current = scan(vec![keyboard(1, Level::Percent(48))]);
        current.devices[0].name = "Logitech #1".into();
        current.keep_keyboards(&previous, t0, t0 + RETENTION);
        assert_eq!(current.devices[0].kind(), Kind::Keys);
        assert_eq!(current.devices[0].live_percent(), Some(48));
    }

    #[test]
    fn slot_identity_prevents_readings_crossing_between_identical_devices() {
        let t0 = Instant::now();
        let start = scan(vec![
            keyboard(1, Level::Percent(21)),
            keyboard(2, Level::Percent(84)),
        ]);
        let mut next = scan(vec![keyboard(2, Level::Percent(82))]);
        next.keep_keyboards(&start, t0, t0);
        assert_eq!(next.devices.len(), 2);
        assert_eq!(next.devices[0].live_percent(), Some(82));
        assert_eq!(next.devices[1].level, Level::Percent(21));
        assert_eq!(next.retain_icon(&start, 1), Some(0));
        let mut different = keyboard(1, Level::Unknown);
        different.name = "Logitech K380".into();
        let mut swapped = scan(vec![different]);
        swapped.keep_keyboards(&start, t0, t0);
        assert_eq!(swapped.devices[0].level, Level::Unknown);
    }

    #[test]
    fn unplug_expiry_and_transport_change_do_not_leave_ghosts() {
        let t0 = Instant::now();
        let start = scan(vec![keyboard(1, Level::Percent(50))]);
        let mut unplugged = scan(vec![]);
        unplugged.receivers = Some(vec!["another".into()]);
        unplugged.keep_keyboards(&start, t0, t0);
        assert!(unplugged.devices.is_empty());
        let mut expired = scan(vec![]);
        expired.keep_keyboards(&start, t0, t0 + RETENTION);
        assert!(expired.devices.is_empty());
        let mut bt = keyboard(1, Level::Percent(49));
        bt.name = "Logi MX Keys S".into();
        bt.id = DeviceId::Bluetooth("container".into());
        bt.link = Link::Bluetooth;
        let mut switched = scan(vec![bt]);
        switched.keep_keyboards(&start, t0, t0);
        assert_eq!(switched.devices.len(), 1);
        assert_eq!(switched.devices[0].live_percent(), Some(49));
        let mut missed = scan(vec![]);
        missed.keep_keyboards(&switched, t0, t0);
        assert_eq!(missed.devices[0].level, Level::Percent(49));
        assert_eq!(missed.devices[0].live_percent(), None);
    }
}
