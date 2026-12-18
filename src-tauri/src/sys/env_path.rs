//! The user and system PATH in the registry, the system PATH's backup under
//! `HKLM\SOFTWARE\locaDev` (only admins can write there), and the broadcast
//! that tells open programs the environment changed (design §6.14).

use locadev_core::pathswitch::RegValue;
use std::io;

#[cfg(windows)]
mod imp {
    use super::*;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, RegType};

    const USER_ENV: &str = "Environment";
    const SYSTEM_ENV: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    const BACKUP_KEY: &str = r"SOFTWARE\locaDev";
    const BACKUP_VALUE: &str = "SystemPath";
    const BACKUP_EXPAND: &str = "SystemPathExpand";

    pub fn kind(expand: bool) -> RegType {
        if expand {
            RegType::REG_EXPAND_SZ
        } else {
            RegType::REG_SZ
        }
    }

    fn decode(bytes: &[u8]) -> String {
        let wide: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }

    fn encode(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    fn read(key: &RegKey, name: &str) -> io::Result<RegValue> {
        match key.get_raw_value(name) {
            Ok(v) => match v.vtype {
                RegType::REG_SZ | RegType::REG_EXPAND_SZ => Ok(RegValue {
                    value: Some(decode(&v.bytes)),
                    expand: v.vtype == RegType::REG_EXPAND_SZ,
                }),
                other => Err(io::Error::other(format!(
                    "the PATH value has an unexpected type ({other:?})"
                ))),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(RegValue {
                value: None,
                expand: true,
            }),
            Err(e) => Err(e),
        }
    }

    fn write(key: &RegKey, name: &str, v: &RegValue) -> io::Result<()> {
        match &v.value {
            Some(text) => key.set_raw_value(
                name,
                &winreg::RegValue {
                    bytes: encode(text).into(),
                    vtype: kind(v.expand),
                },
            ),
            None => match key.delete_value(name) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            },
        }
    }

    fn user_key(flags: u32) -> io::Result<RegKey> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(USER_ENV, flags)
    }

    fn system_key(flags: u32) -> io::Result<RegKey> {
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(SYSTEM_ENV, flags)
    }

    pub fn read_user() -> io::Result<RegValue> {
        read(&user_key(KEY_READ)?, "Path")
    }

    pub fn write_user(v: &RegValue) -> io::Result<()> {
        write(&user_key(KEY_READ | KEY_WRITE)?, "Path", v)
    }

    pub fn read_system() -> io::Result<RegValue> {
        read(&system_key(KEY_READ)?, "Path")
    }

    pub fn write_system(v: &RegValue) -> io::Result<()> {
        write(&system_key(KEY_READ | KEY_WRITE)?, "Path", v)
    }

    pub fn backup_exists() -> io::Result<bool> {
        match RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(BACKUP_KEY, KEY_READ) {
            Ok(k) => Ok(k.get_raw_value(BACKUP_EXPAND).is_ok()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The flag value `SystemPathExpand` is written last: it marks a
    /// complete backup. (A missing system PATH is kept as no `SystemPath`.)
    pub fn save_system_backup(v: &RegValue) -> io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(BACKUP_KEY)?;
        write(
            &key,
            BACKUP_VALUE,
            &RegValue {
                value: v.value.clone(),
                expand: v.expand,
            },
        )?;
        key.set_value(BACKUP_EXPAND, &u32::from(v.expand))
    }

    /// Reads the backup and deletes it; `None` when there is none.
    pub fn take_system_backup() -> io::Result<Option<RegValue>> {
        let root = RegKey::predef(HKEY_LOCAL_MACHINE);
        let key = match root.open_subkey_with_flags(BACKUP_KEY, KEY_READ | KEY_WRITE) {
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let Ok(expand) = key.get_value::<u32, _>(BACKUP_EXPAND) else {
            return Ok(None);
        };
        let mut v = read(&key, BACKUP_VALUE)?;
        v.expand = expand != 0;
        drop(key);
        root.delete_subkey_all(BACKUP_KEY)?;
        Ok(Some(v))
    }

    /// Tells Explorer and other programs that the environment changed, so
    /// terminals opened from now on see the new PATH.
    pub fn broadcast() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
        };
        let name: Vec<u16> = "Environment".encode_utf16().chain(Some(0)).collect();
        // SAFETY: `name` is a NUL-terminated wide string that outlives the
        // call; the call only reads it, and waits at most 5 s per window.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(name.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                5000,
                None,
            );
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn kind_follows_expand() {
            assert_eq!(kind(true), RegType::REG_EXPAND_SZ);
            assert_eq!(kind(false), RegType::REG_SZ);
            assert_eq!(decode(&encode("C:\\a;C:\\b")), "C:\\a;C:\\b");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    fn no() -> io::Error {
        io::Error::other("only on Windows")
    }
    pub fn read_user() -> io::Result<RegValue> {
        Err(no())
    }
    pub fn write_user(_v: &RegValue) -> io::Result<()> {
        Err(no())
    }
    pub fn read_system() -> io::Result<RegValue> {
        Err(no())
    }
    pub fn write_system(_v: &RegValue) -> io::Result<()> {
        Err(no())
    }
    pub fn backup_exists() -> io::Result<bool> {
        Err(no())
    }
    pub fn save_system_backup(_v: &RegValue) -> io::Result<()> {
        Err(no())
    }
    pub fn take_system_backup() -> io::Result<Option<RegValue>> {
        Err(no())
    }
    pub fn broadcast() {}
}

pub use imp::{
    backup_exists, broadcast, read_system, read_user, save_system_backup, take_system_backup,
    write_system, write_user,
};
