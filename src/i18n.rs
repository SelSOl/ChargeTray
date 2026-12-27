//! Build-time checked catalogs. Selection 0 follows Windows. The other menu
//! positions are transient, only the stable language tag is persisted.
use std::{cell::Cell, io, ptr::null_mut};
use windows_sys::{
    Win32::{Foundation::ERROR_SUCCESS, Globalization::*, System::Registry::*},
    core::{PCWSTR, w},
};

include!(concat!(env!("OUT_DIR"), "/translations.rs"));

const KEY: PCWSTR = w!(r"Software\ChargeTray");
const VALUE: PCWSTR = w!("Language");

thread_local! {
    static SYSTEM: Cell<usize> = const { Cell::new(0) };
    static CHOICE: Cell<usize> = const { Cell::new(0) };
}

fn index(tag: &str) -> Option<usize> {
    ALL.iter()
        .position(|strings| strings.tag.eq_ignore_ascii_case(tag))
}

fn resolve(tag: &str) -> usize {
    let normalized = tag.replace('_', "-").to_ascii_lowercase();
    let mut parts = normalized.split('-');
    let primary = parts.next().unwrap_or_default();
    let matched = match primary {
        "zh" => {
            if parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo" | "cht")) {
                "zh-Hant"
            } else {
                "zh-Hans"
            }
        }
        "pt" => {
            if parts.any(|part| part == "br") {
                "pt-BR"
            } else {
                "pt-PT"
            }
        }
        "iw" => "he",
        "in" => "id",
        other => other,
    };
    index(matched).unwrap_or(0)
}

pub fn refresh_system() {
    let mut name = [0u16; 85];
    let len = unsafe {
        LCIDToLocaleName(
            GetUserDefaultUILanguage() as u32,
            name.as_mut_ptr(),
            name.len() as i32,
            0,
        )
    };
    let tag = String::from_utf16_lossy(&name[..(len - 1).max(0) as usize]);
    SYSTEM.set(resolve(&tag));
}

fn load(key: PCWSTR) -> usize {
    let mut text = [0u16; 64];
    let mut bytes = size_of_val(&text) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            VALUE,
            RRF_RT_REG_SZ | RRF_NOEXPAND,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if result != ERROR_SUCCESS {
        return 0;
    }
    let tag = String::from_utf16_lossy(&text[..bytes as usize / 2]);
    index(tag.trim_end_matches('\0')).map_or(0, |i| i + 1)
}

pub fn init() {
    refresh_system();
    CHOICE.set(load(KEY));
}

pub fn t() -> &'static Strings {
    &ALL[choice().checked_sub(1).unwrap_or_else(|| SYSTEM.get())]
}

pub fn choice() -> usize {
    CHOICE.get()
}

pub fn rtl() -> bool {
    matches!(t().tag, "ar" | "he" | "fa" | "ur")
}

pub fn option_name(option: usize) -> &'static str {
    if option == 0 {
        t().automatic
    } else {
        ALL[option - 1].name
    }
}

fn save(key: PCWSTR, option: usize) -> io::Result<()> {
    let tag = if option == 0 {
        "auto"
    } else {
        ALL[option - 1].tag
    };
    let value: Vec<_> = tag.encode_utf16().chain([0]).collect();
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            VALUE,
            REG_SZ,
            value.as_ptr().cast(),
            size_of_val(value.as_slice()) as u32,
        )
    };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

pub fn select(option: usize) -> Result<(), String> {
    save(KEY, option).map_err(|e| format!("{}\n{e}", t().save_error))?;
    CHOICE.set(option);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_readings_follow_the_selected_language() {
        let level = crate::Level::Text(crate::Band::Low);
        let changed = crate::ScanError::DeviceListChanged;
        for (i, catalog) in ALL.iter().enumerate() {
            CHOICE.set(i + 1);
            assert_eq!(t().tag, catalog.tag);
            assert_eq!(level.label(), catalog.low);
            assert_eq!(changed.label(), catalog.changed);
            assert_eq!(crate::Link::Radio.label(), catalog.radio);
            assert_eq!(crate::Level::Unknown.label(), catalog.unknown);
            assert_eq!(rtl(), matches!(catalog.tag, "ar" | "he" | "fa" | "ur"));
        }
        CHOICE.set(0);
    }

    #[test]
    fn language_grid_matches_clicks_on_small_screens_and_in_rtl() {
        use crate::{
            canvas::SHADOW,
            panel::{Action, Layout},
        };
        for tag in ["ru", "ar"] {
            CHOICE.set(index(tag).unwrap() + 1);
            for dpi in [96, 120, 144, 192] {
                for height in [600, 1100] {
                    let first = Layout::languages(dpi, 0, height);
                    assert_eq!(
                        first.cycle(Action::Select(0), -1),
                        Action::Select(ALL.len())
                    );
                    assert_eq!(first.cycle(Action::Select(2), -2), Action::Select(0));
                    for i in 0..=ALL.len() {
                        let page = i / (first.rows * 2);
                        let l = Layout::languages(dpi, page, height);
                        assert!(l.px(l.height + 2 * SHADOW) <= height);
                        let x = 119 + (i % 2) as i32 * 216;
                        let y = 84 + ((i / 2) % l.rows) as i32 * 35;
                        let px = |x| l.px(SHADOW + if rtl() { l.width - x } else { x });
                        assert_eq!(l.hit(px(x), l.px(SHADOW + y)), Action::Select(i));
                        assert_eq!(l.hit(px(32), l.px(SHADOW + 34)), Action::More);
                        assert_eq!(l.hit(px(422), l.px(SHADOW + 34)), Action::Close);
                    }
                }
            }
        }
        CHOICE.set(0);
    }

    #[test]
    fn compact_controls_follow_the_writing_direction_at_each_scale() {
        use crate::{
            canvas::SHADOW,
            panel::{Action, Layout},
        };
        for tag in ["en", "ar"] {
            CHOICE.set(index(tag).unwrap() + 1);
            for dpi in [96, 120, 144, 168, 192] {
                let l = Layout::new(24, 0, dpi, 680, true);
                assert!(l.px(l.height + 2 * SHADOW) <= 680);
                let hit = |x, y| {
                    l.hit(
                        l.px(SHADOW + if rtl() { l.width - x } else { x }),
                        l.px(SHADOW + y),
                    )
                };
                assert_eq!(hit(176, 29), Action::Prev);
                assert_eq!(hit(253, 29), Action::Next);
                assert_eq!(hit(292, 29), Action::Compact);
                assert_eq!(hit(332, 29), Action::More);
                assert_eq!(hit(372, 29), Action::Close);
                assert_eq!(hit(320, l.height - 32), Action::Refresh);
                for i in 0..l.rows {
                    assert_eq!(hit(85, 82 + 48 * i as i32), Action::Device(i));
                }
            }
        }
        CHOICE.set(0);
    }
    #[test]
    fn regional_variants_and_fallback() {
        for (locale, expected) in [
            ("zh-SG", "zh-Hans"),
            ("zh-TW", "zh-Hant"),
            ("zh-Hant-HK", "zh-Hant"),
            ("pt_BR", "pt-BR"),
            ("pt-PT", "pt-PT"),
            ("es-MX", "es"),
            ("en-GB", "en"),
            ("ru-RU", "ru"),
            ("ar-EG", "ar"),
            ("xx-XX", "en"),
            ("", "en"),
        ] {
            assert_eq!(ALL[resolve(locale)].tag, expected);
        }
        for (i, catalog) in ALL.iter().enumerate() {
            assert_eq!(resolve(catalog.tag), i);
            assert_eq!(option_name(i + 1), catalog.name);
        }
    }

    #[test]
    fn stable_tags_round_trip_in_an_isolated_key() {
        let path: Vec<_> = format!("Software\\ChargeTrayLanguageTest-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let key = path.as_ptr();
        assert_eq!(load(key), 0);
        for choice in (0..=ALL.len()).rev() {
            save(key, choice).unwrap();
            assert_eq!(load(key), choice);
        }
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key) },
            ERROR_SUCCESS
        );
    }
}
