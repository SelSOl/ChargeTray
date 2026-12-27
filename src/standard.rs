//! Standard Battery Strength in USB HID Feature reports (USB HID Usage Tables §9.2).
use crate::{Device, Level, Link};
use hidapi::{BusType, HidApi};
use std::fs::OpenOptions;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HID_USAGE_GENERIC_DEVICE_BATTERY_STRENGTH as BATTERY, HID_USAGE_PAGE_GENERIC_DEVICE as PAGE,
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetFeature,
    HidD_GetPreparsedData, HidP_Feature, HidP_GetCaps, HidP_GetSpecificValueCaps,
    HidP_GetUsageValue, PHIDP_PREPARSED_DATA,
};

struct Descriptor(PHIDP_PREPARSED_DATA);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: constructed once on successful HidD_GetPreparsedData.
        unsafe { HidD_FreePreparsedData(self.0) };
    }
}

fn percent(raw: u32, bits: u16, min: i32, max: i32) -> Option<u8> {
    if min >= max || !(1..=32).contains(&bits) {
        return None;
    }
    // HidP_GetUsageValue does not sign-extend signed fields.
    let value = if min < 0 {
        let shift = 32 - bits;
        i64::from(((raw << shift) as i32) >> shift)
    } else {
        i64::from(raw)
    };
    let (min, max) = (i64::from(min), i64::from(max));
    if !(min..=max).contains(&value) {
        return None; // HID null state
    }
    let range = max - min;
    Some((((value - min) * 100 + range / 2) / range) as u8)
}

fn battery(path: &str) -> Option<Level> {
    // No GENERIC_READ or GENERIC_WRITE access, no input reports.
    let file = OpenOptions::new().access_mode(0).open(path).ok()?;
    let handle = file.as_raw_handle();
    let mut data = 0;
    let mut caps = HIDP_CAPS::default();
    let mut field = HIDP_VALUE_CAPS::default();
    let mut count = 1;
    // SAFETY: file and descriptor outlive all HID calls. Each output points to
    // an initialized object and the feature buffer uses the HID parser's length.
    unsafe {
        if !HidD_GetPreparsedData(handle, &mut data) {
            return None;
        }
        let descriptor = Descriptor(data);
        if HidP_GetCaps(descriptor.0, &mut caps) != HIDP_STATUS_SUCCESS
            || caps.FeatureReportByteLength < 2
            || caps.NumberFeatureValueCaps == 0
            || HidP_GetSpecificValueCaps(
                HidP_Feature,
                PAGE,
                0,
                BATTERY,
                &mut field,
                &mut count,
                descriptor.0,
            ) != HIDP_STATUS_SUCCESS
            || count != 1
            || !field.IsAbsolute
            || field.ReportCount != 1
        {
            return None;
        }

        let mut report = vec![0u8; caps.FeatureReportByteLength.into()];
        let length = u32::from(caps.FeatureReportByteLength);
        report[0] = field.ReportID;
        let mut raw = 0;
        if !HidD_GetFeature(handle, report.as_mut_ptr().cast(), length)
            || report[0] != field.ReportID
            || HidP_GetUsageValue(
                HidP_Feature,
                PAGE,
                field.LinkCollection,
                BATTERY,
                &mut raw,
                descriptor.0,
                report.as_ptr(),
                length,
            ) != HIDP_STATUS_SUCCESS
        {
            return Some(Level::Unknown);
        }
        Some(
            percent(raw, field.BitSize, field.LogicalMin, field.LogicalMax)
                .map_or(Level::Unknown, Level::Percent),
        )
    }
}

pub fn scan(api: &HidApi) -> Vec<Device> {
    api.device_list()
        .filter(|info| {
            matches!(info.bus_type(), BusType::Usb) && !matches!(info.vendor_id(), 0x046d | 0x1532)
        })
        .filter_map(|info| {
            let level = battery(info.path().to_str().ok()?)?;
            let name = info
                .product_string()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    format!("HID {:04X}:{:04X}", info.vendor_id(), info.product_id())
                });
            Some(Device {
                id: crate::DeviceId::Hid(info.path().to_bytes().to_vec()),
                last_seen: None,
                name,
                kind: None,
                link: Link::Usb,
                level,
                charging: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn uses_advertised_logical_range() {
        assert_eq!(percent(32, 8, 0, 100), Some(32));
        assert_eq!(percent(254, 8, 0, 255), Some(100));
        assert_eq!(percent(2, 8, 2, 6), Some(0));
        assert_eq!(percent(3, 8, 2, 6), Some(25));
        assert_eq!(percent(0xfc, 8, -8, 8), Some(25));
    }

    #[test]
    fn rejects_null_and_malformed_values() {
        assert_eq!(percent(255, 8, 0, 100), None);
        assert_eq!(percent(0, 8, 1, 100), None);
        assert_eq!(percent(2, 8, 2, 2), None);
        assert_eq!(percent(0, 0, 0, 100), None);
    }
}
