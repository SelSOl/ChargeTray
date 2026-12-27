//! Read only the state published by Windows. No discovery, pairing or GATT session.
//! The battery may be published by a profile (e.g. Hands-Free), while the name
//! and connection state belong to the physical Bluetooth device.

use crate::{Device, Level, Link, ScanError, hardware::Kind};
use std::collections::BTreeMap;
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, DeviceQuery::*, Properties::*},
        Foundation::DEVPROPKEY,
        System::Com::StringFromGUID2,
    },
    core::GUID,
};

// DEVPKEY_Bluetooth_BatteryLevel is not exported by windows-sys.
const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

// DEVPKEY_Bluetooth_ClassOfDevice and its deprecated counterpart (bthguid.h).
const CLASS_OF_DEVICE: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a),
    pid: 10,
};
const LEGACY_CLASS_OF_DEVICE: DEVPROPKEY = DEVPROPKEY {
    fmtid: CLASS_OF_DEVICE.fmtid,
    pid: 4,
};

pub fn scan() -> Result<Vec<Device>, ScanError> {
    let ids = present_devices()?;
    let mut devices: BTreeMap<_, Peripheral> = BTreeMap::new();
    for id in ids.split_inclusive(|&c| c == 0) {
        if id.len() <= 1 || id.last() != Some(&0) {
            break;
        }
        let path = String::from_utf16_lossy(&id[..id.len() - 1]).to_ascii_uppercase();
        let Some(is_root) = bluetooth_node(&path) else {
            continue;
        };
        let mut node = 0;
        // split_inclusive preserves the terminator required by Configuration Manager.
        if unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
            != CR_SUCCESS
        {
            continue; // Removed between enumeration and lookup.
        }

        let pct = battery_level(node);
        if !is_root && pct.is_none() {
            continue;
        }
        let Some(container) = container_id(node) else {
            continue;
        };
        let entry = devices.entry(container).or_default();
        if is_root {
            entry.node_online |= node_online(node);
            entry.kind = audio_kind(node).or(entry.kind);
            if entry.name.is_none() {
                entry.name = friendly_name(node);
            }
            entry.percent = pct.or(entry.percent);
        } else {
            entry.profile_percent = entry.profile_percent.or(pct);
            entry.kind = entry.kind.or_else(|| audio_kind(node));
        }
    }

    Ok(devices
        .into_iter()
        .filter_map(|(id, device)| device.into_device(container_online(&id), &id))
        .collect())
}

// The Bluetooth enumerators themselves (BTH\MS_...) are local system nodes.
fn bluetooth_node(path: &str) -> Option<bool> {
    let (bus, id) = path.split_once('\\')?;
    match bus {
        "BTHENUM" | "BTHLE" => Some(id.starts_with("DEV_")),
        "BTHLEDEVICE" | "BTHHFENUM" => Some(false),
        _ => None,
    }
}

#[derive(Default)]
struct Peripheral {
    name: Option<String>,
    kind: Option<Kind>,
    node_online: bool,
    percent: Option<u8>,
    profile_percent: Option<u8>,
}

impl Peripheral {
    fn into_device(self, connected: Option<bool>, id: &ContainerId) -> Option<Device> {
        if !connected.unwrap_or(self.node_online) {
            return None;
        }
        Some(Device {
            id: crate::DeviceId::Bluetooth(String::from_utf16_lossy(&id[..id.len() - 1])),
            last_seen: None,
            name: self.name?,
            kind: self.kind,
            link: Link::Bluetooth,
            level: self
                .percent
                .or(self.profile_percent)
                .map_or(Level::Unknown, Level::Percent),
            charging: false,
        })
    }
}

fn present_devices() -> Result<Vec<u16>, ScanError> {
    const FLAGS: u32 = CM_GETIDLIST_FILTER_PRESENT;
    // Hot-plug can change the required buffer size between calls.
    for _ in 0..3 {
        let mut size = 0;
        let result = unsafe { CM_Get_Device_ID_List_SizeW(&mut size, null(), FLAGS) };
        if result != CR_SUCCESS {
            return Err(ScanError::Technical(format!(
                "Bluetooth: CM_Get_Device_ID_List_SizeW ({result:#x})"
            )));
        }
        let mut ids = vec![0; size as usize];
        match unsafe { CM_Get_Device_ID_ListW(null(), ids.as_mut_ptr(), size, FLAGS) } {
            CR_SUCCESS => return Ok(ids),
            CR_BUFFER_SMALL => continue,
            code => {
                return Err(ScanError::Technical(format!(
                    "Bluetooth: CM_Get_Device_ID_ListW ({code:#x})"
                )));
            }
        }
    }
    Err(ScanError::DeviceListChanged)
}

fn property(node: u32, key: &DEVPROPKEY, buffer: &mut [u8]) -> Option<(u32, usize)> {
    let mut kind = 0;
    let mut size = buffer.len() as u32;
    let result = unsafe {
        CM_Get_DevNode_PropertyW(node, key, &mut kind, buffer.as_mut_ptr(), &mut size, 0)
    };
    (result == CR_SUCCESS && size as usize <= buffer.len()).then_some((kind, size as usize))
}

fn audio_kind(node: u32) -> Option<Kind> {
    [CLASS_OF_DEVICE, LEGACY_CLASS_OF_DEVICE]
        .iter()
        .find_map(|key| {
            let mut bytes = [0; 4];
            let (ty, len) = property(node, key, &mut bytes)?;
            // PID 4 also names the manufacturer's string on some interfaces.
            if ty == DEVPROP_TYPE_UINT32 && len == 4 {
                decode_audio_kind(u32::from_le_bytes(bytes))
            } else {
                None
            }
        })
}

fn decode_audio_kind(class: u32) -> Option<Kind> {
    // Bluetooth CoD format 0. Service flags (bits 13..23) are independent
    // of the major class (bits 8..12) and minor class (bits 2..7).
    if class > 0x00ff_ffff || class & 3 != 0 || (class >> 8) & 0x1f != 4 {
        return None;
    }
    match (class >> 2) & 0x3f {
        1 | 2 | 6 => Some(Kind::Headphones), // Wearable headset, hands-free, headphones.
        5 => Some(Kind::Speaker),
        _ => None,
    }
}

fn battery_level(node: u32) -> Option<u8> {
    let mut bytes = [0; 4];
    let (kind, len) = property(node, &BATTERY, &mut bytes)?;
    decode_level(kind, &bytes[..len])
}

fn decode_level(kind: u32, bytes: &[u8]) -> Option<u8> {
    let raw = match (kind, bytes) {
        (DEVPROP_TYPE_BYTE, [pct]) => *pct,
        (DEVPROP_TYPE_UINT16, [pct, 0]) => *pct,
        (DEVPROP_TYPE_UINT32, [pct, 0, 0, 0]) => *pct,
        _ => return None,
    };
    (raw <= 100).then_some(raw)
}

fn friendly_name(node: u32) -> Option<String> {
    for key in [
        DEVPKEY_Device_FriendlyName,
        DEVPKEY_NAME,
        DEVPKEY_Device_DeviceDesc,
    ] {
        let mut bytes = [0; 1024];
        if let Some((DEVPROP_TYPE_STRING, size)) = property(node, &key, &mut bytes) {
            let text: Vec<u16> = bytes[..size]
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .take_while(|&ch| ch != 0)
                .collect();
            let name = String::from_utf16_lossy(&text).trim().to_owned();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

// StringFromGUID2 writes 38 characters (including braces) plus a terminator.
type ContainerId = [u16; 39];

fn container_id(node: u32) -> Option<ContainerId> {
    let mut bytes = [0; size_of::<GUID>()];
    let (DEVPROP_TYPE_GUID, 16) = property(node, &DEVPKEY_Device_ContainerId, &mut bytes)? else {
        return None;
    };
    // A GUID is 16 bytes with no alignment requirement on the source buffer.
    let guid = unsafe { bytes.as_ptr().cast::<GUID>().read_unaligned() };
    let mut id = [0; 39];
    let count = unsafe { StringFromGUID2(&guid, id.as_mut_ptr(), id.len() as i32) };
    (count == id.len() as i32).then_some(id)
}

fn node_online(node: u32) -> bool {
    let (mut status, mut problem) = (0, 0);
    let result = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, node, 0) };
    result == CR_SUCCESS && status & (DN_STARTED | DN_DEVICE_DISCONNECTED) == DN_STARTED
}

fn container_online(id: &ContainerId) -> Option<bool> {
    let key = DEVPROPCOMPKEY {
        Key: DEVPKEY_DeviceContainer_IsConnected,
        Store: DEVPROP_STORE_SYSTEM,
        LocaleName: null(),
    };
    let mut count = 0;
    let mut props = null_mut();
    let result = unsafe {
        DevGetObjectProperties(
            DevObjectTypeDeviceContainer,
            id.as_ptr(),
            0,
            1,
            &key,
            &mut count,
            &mut props,
        )
    };
    if result < 0 || props.is_null() {
        return None;
    }
    // Windows owns the returned property and its buffer until DevFreeObjectProperties.
    unsafe {
        let state = if count == 1
            && (*props).Type == DEVPROP_TYPE_BOOLEAN
            && (*props).BufferSize == 1
            && !(*props).Buffer.is_null()
        {
            Some(*(*props).Buffer.cast::<u8>() != DEVPROP_FALSE)
        } else {
            None
        };
        DevFreeObjectProperties(count, props);
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CONTAINER: ContainerId = [0; 39];

    #[test]
    fn audio_class_ignores_service_flags_and_rejects_unrelated_devices() {
        for class in [0x240404, 0x0408, 0x200418] {
            assert_eq!(decode_audio_kind(class), Some(Kind::Headphones));
        }
        assert_eq!(decode_audio_kind(0x240414), Some(Kind::Speaker));
        for class in [0x040c, 0x240410, 0x240400, 0x240504, 0x240405, 0x0124_0404] {
            assert_eq!(decode_audio_kind(class), None);
        }
    }

    #[test]
    fn native_class_takes_precedence_over_the_name() {
        let device = |name: &str, class| {
            Peripheral {
                name: Some(name.into()),
                kind: decode_audio_kind(class),
                ..Default::default()
            }
            .into_device(Some(true), &CONTAINER)
            .unwrap()
        };
        assert_eq!(device("Wireless", 0x0404).kind(), Kind::Headphones);
        assert_eq!(device("Headset", 0x0414).kind(), Kind::Speaker);
        assert_eq!(device("Keyboard", 0x0540).kind(), Kind::Keys);
    }

    #[test]
    fn only_remote_devices_are_roots() {
        assert_eq!(bluetooth_node(r"BTHENUM\DEV_112233445566\x"), Some(true));
        assert_eq!(bluetooth_node(r"BTHLE\DEV_112233445566\x"), Some(true));
        assert_eq!(bluetooth_node(r"BTHENUM\{service}\x"), Some(false));
        assert_eq!(bluetooth_node(r"BTHHFENUM\BTHHFPAUDIO\x"), Some(false));
        assert_eq!(bluetooth_node(r"BTH\MS_BTHLE\x"), None);
        assert_eq!(bluetooth_node(r"USB\VID_046D&PID_C548"), None);
    }

    #[test]
    fn level_must_be_an_integer_percentage() {
        assert_eq!(decode_level(DEVPROP_TYPE_BYTE, &[0]), Some(0));
        assert_eq!(decode_level(DEVPROP_TYPE_BYTE, &[100]), Some(100));
        assert_eq!(decode_level(DEVPROP_TYPE_UINT32, &[34, 0, 0, 0]), Some(34));
        assert_eq!(decode_level(DEVPROP_TYPE_UINT16, &[34, 1]), None);
        assert_eq!(decode_level(DEVPROP_TYPE_BYTE, &[255]), None);
        assert_eq!(decode_level(DEVPROP_TYPE_UINT32, &[4]), None);
        assert_eq!(decode_level(DEVPROP_TYPE_BOOLEAN, &[1]), None);
    }

    #[test]
    fn missing_level_is_unknown_only_when_online() {
        let keyboard = || Peripheral {
            name: Some("Клавиатура".into()),
            ..Default::default()
        };
        assert!(keyboard().into_device(None, &CONTAINER).is_none());
        let device = keyboard().into_device(Some(true), &CONTAINER).unwrap();
        assert!(matches!(device.level, Level::Unknown));
    }

    #[test]
    fn connection_and_name_belong_to_the_peripheral() {
        let headset = || Peripheral {
            name: Some("Гарнитура".into()),
            node_online: true,
            profile_percent: Some(84),
            ..Default::default()
        };
        assert!(headset().into_device(Some(false), &CONTAINER).is_none());
        let device = headset().into_device(Some(true), &CONTAINER).unwrap();
        assert_eq!(device.name, "Гарнитура");
        assert!(matches!(device.level, Level::Percent(84)));
        let direct = Peripheral {
            percent: Some(74),
            ..headset()
        };
        assert!(matches!(
            direct.into_device(None, &CONTAINER).unwrap().level,
            Level::Percent(74)
        ));
        let profile_only = Peripheral {
            name: None,
            ..headset()
        };
        assert!(profile_only.into_device(Some(true), &CONTAINER).is_none());
    }
}
