//! Starting with Windows: a value in the person's registry (`Run`), with no service or scheduled task.
//! The registry is the only source: nothing is stored in the preferences.

use super::registry::read_text;
use super::wide;
use anyhow::{bail, Result};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};

/// Argument that makes the app start in the tray, without a window.
pub const IN_TRAY: &str = "--tray";

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = crate::NAME;

fn command() -> Result<String> {
    Ok(format!("\"{}\" {IN_TRAY}", std::env::current_exe()?.display()))
}

/// On for **this** executable: if it moved to another folder, the old entry doesn't count.
pub fn is_enabled() -> bool {
    read().is_some_and(|saved| command().is_ok_and(|now| now == saved))
}

fn read() -> Option<String> {
    read_text(HKEY_CURRENT_USER, KEY, VALUE)
}

pub fn set(enabled: bool) -> Result<()> {
    let (key, value) = (wide(KEY), wide(VALUE));
    let status = if enabled {
        let command = wide(&command()?);
        // SAFETY: the texts end in zero, and the size in bytes is `command`'s.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, command.as_ptr().cast(), size_of_val(&command[..]) as u32) }
    } else {
        // SAFETY: the texts end in zero and live until the end of the call.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) }
    };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        code => bail!("Windows registry: error {code}"),
    }
}
