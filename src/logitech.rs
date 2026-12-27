//! Read-only HID++ queries on the two vendor collections of a Bolt or Unifying receiver.
//! Windows exposes short responses (including slot errors) and long responses separately.
use crate::{Device, Level, Link};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::time::{Duration, Instant};

const UNIFIED_BATTERY: u16 = 0x1004;
const BATTERY_STATUS: u16 = 0x1000;
const DEVICE_NAME: u16 = 0x0005;

pub fn scan(api: &HidApi, reading: &mut crate::Reading) {
    let mut receivers = Vec::new();
    let collections = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == 0x046d
                && matches!(d.product_id(), 0xc548 | 0xc52b | 0xc532)
                && d.usage_page() == 0xff00
        })
        .collect::<Vec<_>>();

    for short in collections.iter().filter(|d| d.usage() == 1) {
        let Some(key) = receiver_key(short) else {
            continue;
        };
        let id = format!("{:04x}/{key}", short.product_id());
        receivers.push(id.clone());
        let Some(long) = collections.iter().find(|d| {
            d.usage() == 2 && d.product_id() == short.product_id() && receiver_key(d) == Some(key)
        }) else {
            continue;
        };
        let (Ok(short), Ok(long)) = (short.open_device(api), long.open_device(api)) else {
            continue;
        };
        let mut receiver = Receiver {
            short,
            long,
            deadline: Instant::now() + Duration::from_secs(5),
            software_id: 9,
        };
        for slot in 1..=6 {
            if let Some(device) = receiver.probe(&id, slot) {
                reading.devices.push(device);
            }
        }
    }
    reading.receivers = Some(receivers);
}

// E.g. "...&Col01#b&parent&0&0000#{...}" and "...&Col02#b&parent&0&0001#{...}".
// Match by the shared parent, so two physically separate receivers cannot be mixed.
fn receiver_key(info: &DeviceInfo) -> Option<&str> {
    let instance = info.path().to_str().ok()?.split('#').nth(2)?;
    Some(instance.rsplit_once('&')?.0)
}

struct Receiver {
    short: HidDevice,
    long: HidDevice,
    deadline: Instant,
    software_id: u8,
}

#[derive(Debug, PartialEq)]
enum Error {
    LegacyDevice,
    Unavailable,
}

// Never interpret asynchronous notifications, other slots or another client's
// response as this request's battery data or feature index.
fn decode<'a>(request: &[u8; 7], frame: &'a [u8]) -> Option<Result<&'a [u8], Error>> {
    if !matches!(
        (frame.first(), frame.len()),
        (Some(0x10), 7) | (Some(0x11), 20)
    ) || frame[1] != request[1]
    {
        return None;
    }
    if frame[2..4] == request[2..4] {
        return Some(Ok(&frame[4..]));
    }
    if matches!(frame[2], 0x8f | 0xff) && frame[3..5] == request[2..4] {
        // An online HID++ 1.0 peripheral rejects the 2.0 root ping with invalid sub-ID.
        return Some(Err(if frame[2] == 0x8f && frame[5] == 0x01 {
            Error::LegacyDevice
        } else {
            Error::Unavailable
        }));
    }
    None
}

impl Receiver {
    fn request(&self, req: [u8; 7], timeout_ms: u64) -> Result<Vec<u8>, Error> {
        let now = Instant::now();
        if now >= self.deadline || self.short.write(&req).ok() != Some(req.len()) {
            return Err(Error::Unavailable);
        }
        let end = self.deadline.min(now + Duration::from_millis(timeout_ms));
        let mut buf = [0; 20];
        while Instant::now() < end {
            for hid in [&self.short, &self.long] {
                let n = hid
                    .read_timeout(&mut buf, 8)
                    .map_err(|_| Error::Unavailable)?;
                if let Some(response) = decode(&req, &buf[..n]) {
                    return response.map(<[u8]>::to_vec);
                }
            }
        }
        Err(Error::Unavailable)
    }

    fn call(
        &mut self,
        slot: u8,
        feature: u8,
        function: u8,
        args: [u8; 3],
    ) -> Result<Vec<u8>, Error> {
        // Zero is reserved for notifications. Rotate IDs between successive
        // getFeature calls to disambiguate any late responses.
        self.software_id = self.software_id % 15 + 1;
        let command = (function << 4) | self.software_id;
        let [a, b, c] = args;
        // A sleeping keyboard may take more than half a second on the first ping.
        let timeout = if feature == 0 && function == 1 {
            1300
        } else {
            400
        };
        self.request([0x10, slot, feature, command, a, b, c], timeout)
    }

    fn feature(&mut self, slot: u8, id: u16) -> Option<u8> {
        let [hi, lo] = id.to_be_bytes();
        let index = self.call(slot, 0, 0, [hi, lo, 0]).ok()?[0];
        (1..=0x7f).contains(&index).then_some(index)
    }

    fn name(&mut self, slot: u8) -> Option<String> {
        let index = self.feature(slot, DEVICE_NAME)?;
        let len = self.call(slot, index, 0, [0; 3]).ok()?[0] as usize;
        if !(1..=80).contains(&len) {
            return None;
        }
        let mut bytes = Vec::with_capacity(len);
        while bytes.len() < len {
            let part = self.call(slot, index, 1, [bytes.len() as u8, 0, 0]).ok()?;
            bytes.extend_from_slice(&part[..part.len().min(len - bytes.len())]);
        }
        let name = String::from_utf8(bytes).ok()?;
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return None;
        }
        Some(if name.to_ascii_lowercase().starts_with("logi") {
            name.to_owned()
        } else {
            format!("Logitech {name}")
        })
    }

    fn battery(&mut self, slot: u8) -> Option<(Level, bool)> {
        if let Some(index) = self.feature(slot, UNIFIED_BATTERY) {
            let caps = self.call(slot, index, 0, [0; 3]).ok()?;
            let data = self.call(slot, index, 1, [0; 3]).ok()?;
            return Some(unified(caps[1], data[0], data[1], data[2]));
        }
        let index = self.feature(slot, BATTERY_STATUS)?;
        let data = self.call(slot, index, 0, [0; 3]).ok()?;
        let precise = self
            .call(slot, index, 1, [0; 3])
            .is_ok_and(|caps| caps[0] >= 10 && caps[1] & 2 != 0);
        Some((legacy_level(data[0], precise), matches!(data[2], 1 | 2 | 4)))
    }

    fn battery_v1(&self, slot: u8) -> Option<(Level, bool)> {
        // HID++ 1.0 GetRegister, restricted to Battery Charge and Battery Status.
        let read = |reg| self.request([0x10, slot, 0x81, reg, 0, 0, 0], 400);
        if let Ok(data) = read(0x0d)
            && data[0] <= 100
        {
            return Some((Level::Percent(data[0]), data[2] & 0xf0 == 0x50));
        }
        let data = read(0x07).ok()?;
        let level = match data[0] {
            1 => 1,
            3 => 2,
            5 => 4,
            7 => 8,
            _ => 0,
        };
        Some((category(level), data[1] & 0x21 == 0x21))
    }

    fn probe(&mut self, receiver: &str, slot: u8) -> Option<Device> {
        let mark = 0x55;
        let (name, reading) = match self.call(slot, 0, 1, [0, 0, mark]) {
            Ok(pong) if pong[0] >= 2 && pong[2] == mark => {
                let reading = self.battery(slot);
                (self.name(slot), reading)
            }
            Err(Error::LegacyDevice) => (None, self.battery_v1(slot)),
            _ => return None,
        };
        let (level, charging) = reading.unwrap_or((Level::Unknown, false));
        Some(Device {
            id: crate::DeviceId::Logitech {
                receiver: receiver.into(),
                slot,
            },
            last_seen: None,
            name: name.unwrap_or_else(|| format!("Logitech #{slot}")),
            kind: None,
            link: Link::Radio,
            level,
            charging,
        })
    }
}

fn category(level: u8) -> Level {
    use crate::Band;
    Level::Text(match level {
        1 => Band::Critical,
        2 => Band::Low,
        4 => Band::Medium,
        8 => Band::High,
        _ => return Level::Unknown,
    })
}

fn unified(flags: u8, percent: u8, level: u8, status: u8) -> (Level, bool) {
    // The StateOfCharge field is meaningful only if capability bit 1 is set.
    let level = if flags & 2 != 0 && percent <= 100 {
        Level::Percent(percent)
    } else {
        category(level)
    };
    (level, matches!(status, 1 | 2))
}

fn legacy_level(percent: u8, precise: bool) -> Level {
    // HID++ 0x1000 reserves zero for unknown. Low-resolution devices encode
    // categories using placeholder percentages, e.g. 50 for "good".
    match percent {
        0 | 101.. => Level::Unknown,
        _ if precise => Level::Percent(percent),
        1..=10 => category(1),
        11..=30 => category(2),
        31..=80 => category(4),
        _ => category(8),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mx_keys_s_bolt() {
        let req = [0x10, 1, 8, 0x1a, 0, 0, 0];
        let mut frame = [0; 20];
        frame[..7].copy_from_slice(&[0x11, 1, 8, 0x1a, 0x46, 8, 0]);
        let payload = decode(&req, &frame).unwrap().unwrap();
        assert!(matches!(
            unified(3, payload[0], payload[1], payload[2]),
            (Level::Percent(70), false)
        ));
        frame[3] = 0x1b;
        assert!(decode(&req, &frame).is_none());
        frame[3] = 0x1a;
        frame[1] = 2;
        assert!(decode(&req, &frame).is_none());
        assert!(decode(&req, &[]).is_none());
    }

    #[test]
    fn disconnected_slots_do_not_count_as_legacy_devices() {
        let req = [0x10, 2, 0, 0x1a, 0, 0, 0x55];
        for code in [4, 9] {
            let frame = [0x10, 2, 0x8f, 0, 0x1a, code, 0];
            assert_eq!(decode(&req, &frame), Some(Err(Error::Unavailable)));
        }
        let legacy = [0x10, 2, 0x8f, 0, 0x1a, 1, 0];
        assert_eq!(decode(&req, &legacy), Some(Err(Error::LegacyDevice)));
    }

    #[test]
    fn require_precise_capability_before_displaying_percentages() {
        assert!(matches!(unified(0, 0, 2, 0), (Level::Text(_), false)));
        assert!(matches!(unified(2, 0, 1, 1), (Level::Percent(0), true)));
        assert!(matches!(unified(3, 255, 0, 4), (Level::Unknown, false)));
        assert!(matches!(legacy_level(0, true), Level::Unknown));
        assert!(matches!(legacy_level(50, true), Level::Percent(50)));
        assert!(matches!(legacy_level(50, false), Level::Text(_)));
    }
}
