//! Per-user device panel preferences.
use std::{io, ptr::null_mut};
use windows_sys::{
    Win32::{Foundation::ERROR_SUCCESS, System::Registry::*},
    core::{PCWSTR, w},
};

const KEY: PCWSTR = w!(r"Software\ChargeTray");
const COMPACT: PCWSTR = w!("CompactList");
const THEME: PCWSTR = w!("Theme");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum ThemeMode {
    System = 0,
    Light = 1,
    Dark = 2,
}

pub fn compact() -> bool {
    load_compact(KEY)
}

pub fn set_compact(enabled: bool) -> io::Result<()> {
    save(KEY, COMPACT, u32::from(enabled))
}

pub fn theme() -> ThemeMode {
    load_theme(KEY)
}

pub fn set_theme(mode: ThemeMode) -> io::Result<()> {
    save(KEY, THEME, mode as u32)
}

fn load_compact(key: PCWSTR) -> bool {
    load(key, COMPACT) == 1
}

fn load_theme(key: PCWSTR) -> ThemeMode {
    match load(key, THEME) {
        1 => ThemeMode::Light,
        2 => ThemeMode::Dark,
        _ => ThemeMode::System,
    }
}

fn load(key: PCWSTR, name: PCWSTR) -> u32 {
    let mut value = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut bytes,
        )
    };
    if result == ERROR_SUCCESS && bytes == size_of::<u32>() as u32 {
        value
    } else {
        0
    }
}

fn save(key: PCWSTR, name: PCWSTR, value: u32) -> io::Result<()> {
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            REG_DWORD,
            (&value as *const u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_preferences_round_trip_independently_in_an_isolated_key() {
        let path: Vec<_> = format!("Software\\ChargeTrayViewTest-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let key = path.as_ptr();
        let current = || (load_compact(key), load_theme(key));
        assert_eq!(current(), (false, ThemeMode::System));
        for enabled in [true, false] {
            save(key, COMPACT, u32::from(enabled)).unwrap();
            for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System] {
                save(key, THEME, mode as u32).unwrap();
                assert_eq!(current(), (enabled, mode));
            }
        }
        save(key, COMPACT, 2).unwrap();
        save(key, THEME, 3).unwrap();
        assert_eq!(current(), (false, ThemeMode::System));
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key) },
            ERROR_SUCCESS
        );
    }
}
