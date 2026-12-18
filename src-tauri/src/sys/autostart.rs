//! Start with Windows: the value `locaDev` under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (design §6.14).
//! It holds `"<locadev.exe>" --autostart`; nothing else is written.

use std::io;
use std::path::Path;

#[cfg(windows)]
mod imp {
    use super::*;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "locaDev";

    pub fn get() -> io::Result<Option<String>> {
        let key = match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_READ) {
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        match key.get_value::<String, _>(VALUE) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn set(exe: &Path) -> io::Result<()> {
        let (key, _) =
            RegKey::predef(HKEY_CURRENT_USER).create_subkey_with_flags(RUN, KEY_WRITE)?;
        key.set_value(VALUE, &locadev_core::autostart::run_value(exe))
    }

    pub fn clear() -> io::Result<()> {
        let key = match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_WRITE) {
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        match key.delete_value(VALUE) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    fn no() -> io::Error {
        io::Error::other("only on Windows")
    }
    pub fn get() -> io::Result<Option<String>> {
        Err(no())
    }
    pub fn set(_exe: &Path) -> io::Result<()> {
        Err(no())
    }
    pub fn clear() -> io::Result<()> {
        Err(no())
    }
}

pub use imp::{clear, get, set};
