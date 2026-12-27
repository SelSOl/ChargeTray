//! Recognize an existing ChargeTray install before updating it. Product metadata
//! helps avoid overwriting an unrelated file; it isn't a digital signature.
use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::{Win32::Storage::FileSystem::*, core::w};

pub fn charge_tray(path: &Path) -> Option<(u32, u32)> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // Query only the fixed, neutral-language resource emitted by our build.rs.
    // VerQueryValueW returns pointers into data, valid until the Vec is dropped.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u32; (size as usize).div_ceil(4)];
        let block = data.as_mut_ptr().cast();
        if GetFileVersionInfoW(path.as_ptr(), 0, size, block) == 0 {
            return None;
        }
        let mut ptr = null_mut();
        let mut count = 0;
        if VerQueryValueW(
            block,
            w!(r"\StringFileInfo\000004b0\ProductName"),
            &mut ptr,
            &mut count,
        ) == 0
            || ptr.is_null()
            || count == 0
        {
            return None;
        }
        let name = std::slice::from_raw_parts(ptr.cast::<u16>(), count as usize);
        if !name.iter().copied().eq("ChargeTray\0".encode_utf16()) {
            return None;
        }
        if VerQueryValueW(block, w!(r"\"), &mut ptr, &mut count) == 0
            || ptr.is_null()
            || (count as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        Some((info.dwFileVersionMS, info.dwFileVersionLS))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_resource_is_recognized() {
        let exe = std::env::current_exe().unwrap();
        assert!(super::charge_tray(&exe).is_some());
        assert_eq!(super::charge_tray(std::path::Path::new("Cargo.toml")), None);
    }
}
