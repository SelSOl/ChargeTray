//! Per-user opt-in at sign-in. Only manage the exact command we registered.
use crate::{i18n::t, install, version};
use std::{
    io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    },
    core::{PCWSTR, w},
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: PCWSTR = w!("ChargeTray");
// https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys
const MAX_COMMAND: usize = 260;

pub fn enabled() -> Result<bool, String> {
    Ok(Setup::current()?.status()? != Status::Off)
}

/// If installation changed location, start the installed app once the original
/// instance has removed its notification icon and released the mutex.
pub fn set(enabled: bool) -> Result<Option<PathBuf>, String> {
    let setup = Setup::current()?;
    let before = setup.status()?;
    setup.apply(before, enabled)
}

/// Never opt a user in on launch. Only migrate an exact pre-0.3 entry, or
/// refresh a previously enabled installation from a newer release.
pub fn prepare_launch() -> Result<Option<PathBuf>, String> {
    let setup = Setup::current()?;
    if setup.local() {
        return Ok(None);
    }
    setup.migrate()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Status {
    Off,
    Portable,
    Installed,
}

struct Setup {
    source: PathBuf,
    destination: PathBuf,
    entry: Entry,
}

impl Setup {
    fn current() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| format!("{}\n{e}", t().path_error))?;
        Self::new(RUN, exe, install::destination()?)
    }

    fn new(key: &str, source: PathBuf, destination: PathBuf) -> Result<Self, String> {
        let entry = Entry::new(key, &destination)?;
        Ok(Self {
            source,
            destination,
            entry,
        })
    }

    fn local(&self) -> bool {
        self.source
            .as_os_str()
            .eq_ignore_ascii_case(self.destination.as_os_str())
    }

    fn status(&self) -> Result<Status, String> {
        let Some(command) = self.entry.read()? else {
            return Ok(Status::Off);
        };
        if command == self.entry.command {
            return Ok(Status::Installed);
        }
        if !self.local() && command == command_for(&self.source) {
            return Ok(Status::Portable);
        }
        Err(t().conflict.into())
    }

    fn migrate(&self) -> Result<Option<PathBuf>, String> {
        match self.status()? {
            Status::Off => Ok(None),
            status => self.apply(status, true),
        }
    }

    fn install(&self) -> Result<(), String> {
        if self.local() {
            return Ok(());
        }
        if self
            .destination
            .try_exists()
            .map_err(|e| format!("{}\n{}\n{e}", t().check_file, self.destination.display()))?
        {
            let installed = version::charge_tray(&self.destination)
                .ok_or_else(|| format!("{}\n{}", t().file_conflict, self.destination.display()))?;
            let current = version::charge_tray(&self.source)
                .ok_or_else(|| format!("{}\n{}", t().version_error, self.source.display()))?;
            // Avoid downgrading an existing installation or rewriting the same release.
            if installed >= current {
                return Ok(());
            }
        }
        install::copy_program(&self.source, &self.destination)
    }

    fn apply(&self, before: Status, enable: bool) -> Result<Option<PathBuf>, String> {
        if enable {
            self.install()?;
        }
        // A failed copy must leave the previous Run command intact. Also avoid
        // overwriting changes made by another program while the copy was in progress.
        if self.status()? != before {
            return Err(t().startup_changed.into());
        }
        let expected = if enable {
            Status::Installed
        } else {
            Status::Off
        };
        if before != expected {
            self.entry.write(enable)?;
            if self.status()? != expected {
                return Err(t().startup_error.into());
            }
        }
        Ok((enable && !self.local()).then(|| self.destination.clone()))
    }
}

fn command_for(exe: &Path) -> Vec<u16> {
    let mut command = vec![b'"' as u16];
    command.extend(exe.as_os_str().encode_wide());
    command.extend("\" --startup\0".encode_utf16());
    command
}

struct Entry {
    key: Vec<u16>,
    command: Vec<u16>,
}

impl Entry {
    fn new(key: &str, exe: &Path) -> Result<Self, String> {
        let command = command_for(exe);
        if command.len() > MAX_COMMAND + 1 {
            return Err(format!("{}\n{}", t().too_long, exe.display()));
        }
        Ok(Self {
            key: key.encode_utf16().chain([0]).collect(),
            command,
        })
    }

    fn read(&self) -> Result<Option<Vec<u16>>, String> {
        let mut buffer = [0u16; MAX_COMMAND + 1];
        let mut bytes = size_of_val(&buffer) as u32;
        // All strings are NUL-terminated. RegGetValueW takes the buffer size in bytes.
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                self.key.as_ptr(),
                NAME,
                RRF_RT_REG_SZ | RRF_NOEXPAND,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        match code {
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
            ERROR_SUCCESS if bytes.is_multiple_of(2) => {
                Ok(Some(buffer[..bytes as usize / 2].to_vec()))
            }
            _ => Err(format!(
                "{}\n{}",
                t().check_error,
                io::Error::from_raw_os_error(code as i32)
            )),
        }
    }

    fn write(&self, enable: bool) -> Result<(), String> {
        let code = unsafe {
            if enable {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    self.key.as_ptr(),
                    NAME,
                    REG_SZ,
                    self.command.as_ptr().cast(),
                    size_of_val(self.command.as_slice()) as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, self.key.as_ptr(), NAME)
            }
        };
        if code != ERROR_SUCCESS {
            return Err(format!(
                "{}\n{}",
                t().startup_error,
                io::Error::from_raw_os_error(code as i32)
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ptr::null, time::SystemTime};

    #[test]
    fn quoted_executable_and_silent_switch() {
        let exe = Path::new(r"E:\Мои приложения\ChargeTray.exe");
        let entry = Entry::new("test", exe).unwrap();
        assert_eq!(
            String::from_utf16(&entry.command).unwrap(),
            "\"E:\\Мои приложения\\ChargeTray.exe\" --startup\0"
        );
        assert!(Entry::new("test", Path::new(&"a".repeat(260))).is_err());
    }

    #[test]
    fn isolated_registry_round_trip_preserves_another_command() {
        struct TestKey(Vec<u16>);
        impl Drop for TestKey {
            fn drop(&mut self) {
                unsafe {
                    RegDeleteKeyW(HKEY_CURRENT_USER, self.0.as_ptr());
                }
            }
        }
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let key = format!(r"Software\ChargeTrayTest-{}-{nonce}", std::process::id());
        let entry = Entry::new(&key, Path::new(r"C:\Мои программы\ChargeTray.exe")).unwrap();
        let mut handle = null_mut();
        let mut disposition = 0;
        unsafe {
            assert_eq!(
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    entry.key.as_ptr(),
                    0,
                    null(),
                    REG_OPTION_VOLATILE,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    null(),
                    &mut handle,
                    &mut disposition,
                ),
                ERROR_SUCCESS
            );
            RegCloseKey(handle);
        }
        assert_eq!(disposition, REG_CREATED_NEW_KEY);
        let _cleanup = TestKey(entry.key.clone());
        let dir = std::env::temp_dir().join(format!("ChargeTray-Setup-{nonce}"));
        let target = dir.join("ChargeTray.exe");
        let source = std::env::current_exe().unwrap();
        let setup = Setup::new(&key, source.clone(), target.clone()).unwrap();
        assert_eq!(setup.migrate().unwrap(), None);
        assert!(!dir.exists());
        assert_eq!(setup.status().unwrap(), Status::Off);

        // A different command must survive migration and menu handling.
        entry.write(true).unwrap();
        assert!(setup.migrate().is_err());
        assert!(setup.status().is_err());
        assert_eq!(entry.read().unwrap(), Some(entry.command.clone()));
        assert!(!dir.exists());

        // Simulate 0.2 with Run pointing to a removable drive. Check that a
        // failed migration retains that value, then move to the local path.
        let old = Entry::new(&key, &source).unwrap();
        old.write(true).unwrap();
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(&target, b"unrelated file").unwrap();
        assert!(setup.migrate().is_err());
        assert_eq!(setup.status().unwrap(), Status::Portable);
        assert_eq!(std::fs::read(&target).unwrap(), b"unrelated file");
        std::fs::remove_file(&target).unwrap();
        assert_eq!(setup.migrate().unwrap(), Some(target.clone()));
        assert_eq!(setup.entry.read().unwrap(), Some(command_for(&target)));
        assert_eq!(setup.status().unwrap(), Status::Installed);
        let local = Setup::new(&key, target.clone(), target.clone()).unwrap();
        assert_eq!(local.status().unwrap(), Status::Installed);
        assert_eq!(local.apply(Status::Installed, false).unwrap(), None);
        assert_eq!(setup.status().unwrap(), Status::Off);
        assert!(target.is_file());
        std::fs::remove_file(&target).unwrap();
        assert_eq!(
            setup.apply(Status::Off, true).unwrap(),
            Some(target.clone())
        );
        assert!(target.is_file());
        assert_eq!(local.apply(Status::Installed, true).unwrap(), None);
        assert_eq!(setup.apply(Status::Installed, false).unwrap(), None);
        assert!(entry.read().unwrap().is_none());
        std::fs::remove_file(&target).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
