//! Per-user executable. The caller checks ownership of any previous installation.
use crate::i18n::t;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_UserProgramFiles, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
};

pub(crate) fn destination() -> Result<PathBuf, String> {
    let mut raw = null_mut();
    // DONT_VERIFY lets the caller inspect the path before creating any directories.
    // The caller must free the returned allocation even when the API fails.
    let base = unsafe {
        let hr = SHGetKnownFolderPath(
            &FOLDERID_UserProgramFiles,
            KF_FLAG_DONT_VERIFY as u32,
            null_mut(),
            &mut raw,
        );
        if hr < 0 || raw.is_null() {
            CoTaskMemFree(raw.cast());
            return Err(format!("{}\nHRESULT {hr:#010x}", t().folder_error));
        }
        // A successful call supplies a NUL-terminated UTF-16 string.
        let mut len = 0;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(raw, len));
        CoTaskMemFree(raw.cast());
        PathBuf::from(path)
    };
    if !base.is_absolute() {
        return Err(format!("{}\n{}", t().folder_error, base.display()));
    }
    Ok(base.join("ChargeTray").join("ChargeTray.exe"))
}

pub(crate) fn copy_program(source: &Path, destination: &Path) -> Result<(), String> {
    if source == destination && source.is_file() {
        return Ok(());
    }
    let bytes =
        fs::read(source).map_err(|e| format!("{}\n{}\n{e}", t().read_file, source.display()))?;
    if bytes.is_empty() {
        return Err(format!("{}\n{}", t().empty_file, source.display()));
    }
    match fs::read(destination) {
        Ok(existing) if existing == bytes => return Ok(()),
        Ok(_) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => {
            return Err(format!(
                "{}\n{}\n{e}",
                t().check_file,
                destination.display()
            ));
        }
    }
    let dir = destination
        .parent()
        .ok_or_else(|| format!("{}\n{}", t().folder_error, destination.display()))?;
    fs::create_dir_all(dir).map_err(|e| format!("{}\n{}\n{e}", t().create_dir, dir.display()))?;
    publish(dir, destination, &bytes)
        .map_err(|e| format!("{}\n{}\n{e}", t().install_error, destination.display()))
}

fn publish(dir: &Path, destination: &Path, bytes: &[u8]) -> io::Result<()> {
    // Only the file we created is eligible for cleanup. Never truncate the live EXE.
    for i in 0..32 {
        let tmp = dir.join(format!(".ChargeTray-{}-{i}.tmp", std::process::id()));
        let mut file = match File::create_new(&tmp) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        // Same-directory rename publishes the completed file in one operation.
        let result = written.and_then(|_| fs::rename(&tmp, destination));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        return result;
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, t().temp_error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::fs::OpenOptionsExt, time::SystemTime};

    #[test]
    fn copy_update_and_cleanup_in_temporary_directory() {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ChargeTrayTest-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let source = root.join("source");
        let dir = root.join("Мой каталог");
        let target = dir.join("ChargeTray.exe");
        fs::write(&source, b"old").unwrap();
        copy_program(&source, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old");
        let other = dir.join(format!(".ChargeTray-{}-0.tmp", std::process::id()));
        fs::write(&other, b"keep").unwrap();
        // Permit reading the current file, but block replacement until we close it.
        let lock = File::options()
            .read(true)
            .share_mode(1)
            .open(&target)
            .unwrap();
        copy_program(&target, &target).unwrap();
        copy_program(&source, &target).unwrap();
        fs::write(&source, b"new").unwrap();
        assert!(copy_program(&source, &target).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        drop(lock);
        copy_program(&source, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read(&other).unwrap(), b"keep");
        for path in [other, target, source] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
