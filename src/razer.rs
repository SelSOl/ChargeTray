//! Razer battery telemetry over HID Feature reports. Protocol and USB IDs:
//! https://github.com/openrazer/openrazer/tree/master/driver
//! (razerchromacommon.c, razermouse_driver.c and razermouse_driver.h).

use crate::{Device, Level, Link};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::time::Duration;

// Only models with transaction ID 0x1f and mouse collection on interface 0.
// (Receiver PID, cable PID or zero for replaceable batteries, product name).
const MODELS: &[(u16, u16, &str)] = &[
    (0x00c5, 0x00c4, "DeathAdder V3 HyperSpeed"),
    (0x00b7, 0x00b6, "DeathAdder V3 Pro"),
    (0x00c3, 0x00c2, "DeathAdder V3 Pro"),
    (0x00bf, 0x00be, "DeathAdder V4 Pro"),
    (0x00ab, 0x00aa, "Basilisk V3 Pro"),
    (0x00cd, 0x00cc, "Basilisk V3 Pro 35K"),
    (0x00d7, 0x00d6, "Basilisk V3 Pro 35K Phantom Green"),
    (0x0088, 0x0086, "Basilisk Ultimate"),
    (0x00a6, 0x00a5, "Viper V2 Pro"),
    (0x00c1, 0x00c0, "Viper V3 Pro"),
    (0x00df, 0x00de, "Viper V3 Pro SE"),
    (0x0090, 0x008f, "Naga Pro"),
    (0x00a8, 0x00a7, "Naga V2 Pro"),
    (0x00b0, 0x00af, "Cobra Pro"),
    (0x00db, 0x00da, "Cobra HyperSpeed"),
    (0x0094, 0, "Orochi V2"),
    (0x009c, 0, "DeathAdder V2 X HyperSpeed"),
    (0x00b4, 0, "Naga V2 HyperSpeed"),
    (0x00b8, 0, "Viper V3 HyperSpeed"),
    (0x00b9, 0, "Basilisk V3 X HyperSpeed"),
];

// Windows prepends a zero report ID to the 90-byte Razer packet.
type Report = [u8; 91];

#[derive(Clone, Copy)]
enum Query {
    Level = 0x80,
    Charging = 0x84,
}

impl Query {
    fn request(self) -> Report {
        let mut bytes = [0; 91];
        bytes[2] = 0x1f;
        bytes[6..9].copy_from_slice(&[2, 7, self as u8]);
        bytes[89] = checksum(&bytes);
        bytes
    }

    fn parse(self, bytes: &Report) -> Option<u8> {
        // Synapse can be querying the same receiver. Reject unrelated, busy,
        // truncated or corrupt replies instead of using an arbitrary argument.
        if bytes[..9] == [0, 2, 0x1f, 0, 0, 0, 2, 7, self as u8] && bytes[89] == checksum(bytes) {
            Some(bytes[10])
        } else {
            None
        }
    }

    fn read(self, hid: &HidDevice, pid: u16) -> Option<u8> {
        let request = self.request();
        let wait = match pid {
            0x0094 => 400,                  // Orochi V2
            0x00b8 | 0x00c1 | 0x00df => 60, // Viper V3 receivers
            _ => 31,
        };
        for delay_ms in [wait, wait + 10] {
            hid.send_feature_report(&request).ok()?;
            std::thread::sleep(Duration::from_millis(delay_ms));
            let mut answer = [0; 91];
            if hid.get_feature_report(&mut answer).ok()? == answer.len()
                && let Some(value) = self.parse(&answer)
            {
                return Some(value);
            }
        }
        None
    }
}

fn checksum(bytes: &Report) -> u8 {
    bytes[3..89].iter().fold(0, |sum, byte| sum ^ byte)
}

fn percentage(raw: u8) -> u8 {
    ((u16::from(raw) * 100 + 127) / 255) as u8
}

fn mouse(d: &DeviceInfo) -> bool {
    d.vendor_id() == 0x1532 && d.interface_number() == 0 && d.usage_page() == 1 && d.usage() == 2
}

pub fn scan(api: &HidApi) -> Vec<Device> {
    let mut devices = Vec::new();
    for info in api.device_list().filter(|info| mouse(info)) {
        let pid = info.product_id();
        let Some(&(radio, usb, model)) = MODELS
            .iter()
            .find(|&&(r, u, _)| pid == r || (u != 0 && pid == u))
        else {
            continue;
        };
        let hid = info.open_device(api).ok();
        let raw = hid.as_ref().and_then(|h| Query::Level.read(h, pid));

        // A sleeping mouse may leave an inactive receiver with an empty reply.
        // During cable charging this receiver and the wired mouse can coexist.
        if pid == radio
            && matches!(raw, None | Some(0))
            && usb != 0
            && api.device_list().any(|d| d.product_id() == usb && mouse(d))
        {
            continue;
        }
        let level = match raw {
            None => Level::Unknown,
            Some(0) if pid == radio => Level::Unknown,
            Some(value) => Level::Percent(percentage(value)),
        };
        let charging = usb != 0
            && matches!(level, Level::Percent(_))
            && hid.as_ref().and_then(|h| Query::Charging.read(h, pid)) == Some(1);
        devices.push(Device {
            id: crate::DeviceId::Hid(info.path().to_bytes().to_vec()),
            last_seen: None,
            name: format!("Razer {model}"),
            kind: None,
            link: if pid == radio { Link::Radio } else { Link::Usb },
            level,
            charging,
        });
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deathadder_v3_hyperspeed_reports() {
        let mut packet = Query::Level.request();
        assert_eq!(packet[89], 0x85);
        packet[1] = 2;
        packet[10] = 0xf5;
        packet[89] = 0x70;
        assert_eq!(Query::Level.parse(&packet).map(percentage), Some(96));
        assert_eq!(Query::Charging.parse(&packet), None);

        let mut state = Query::Charging.request();
        assert_eq!(state[89], 0x81);
        state[1] = 2;
        assert_eq!(Query::Charging.parse(&state), Some(0));
        state[10] = 1;
        state[89] = 0x80;
        assert_eq!(Query::Charging.parse(&state), Some(1));
    }

    #[test]
    fn discards_busy_stale_and_corrupted_packets() {
        let mut packet = Query::Level.request();
        for code in [0, 1, 3, 4, 5] {
            packet[1] = code;
            assert_eq!(Query::Level.parse(&packet), None);
        }
        packet[1] = 2;
        packet[2] = 0xff;
        assert_eq!(Query::Level.parse(&packet), None);
        packet[2] = 0x1f;
        packet[10] = 99;
        assert_eq!(Query::Level.parse(&packet), None);
    }

    #[test]
    fn percentage_rounds_across_the_byte_range() {
        assert_eq!(
            [0, 127, 128, 254, 255].map(percentage),
            [0, 50, 50, 100, 100]
        );
    }
}
