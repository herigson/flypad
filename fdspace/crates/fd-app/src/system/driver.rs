//! The usbip-win2 driver, which DualSense Mode needs: its official installer goes inside this program, unmodified, and
//! runs when the person asks. Removing it is up to them: it has its own entry in Windows' Installed apps.

use super::registry::read_text;
use super::wide;
use anyhow::{bail, ensure, Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{Error, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, CREATE_NO_WINDOW, INFINITE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

/// Installs the driver and ends, without a window or the app: for scripts, and for the test of each release.
pub const INSTALL: &str = "--install-driver";

/// `None` when the program was built without it (see build.rs).
static SETUP: Option<&[u8]> = include!(concat!(env!("OUT_DIR"), "/driver.rs"));

/// "compact" leaves out its own window, the SDK and the debug files.
const OPTIONS: &str = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TYPE=compact";
const ENTRY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{199505b0-b93d-4521-a8c7-897818e0205a}_is1";
const SERVICE: &str = "SYSTEM\\CurrentControlSet\\Services\\usbip2_ude";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Working,
    /// Installed, but Windows hasn't started it.
    Waiting,
    Missing,
}

/// The person said no when Windows asked for permission.
#[derive(Debug)]
pub struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Windows didn't get permission to install the driver")
    }
}

impl std::error::Error for Refused {}

pub fn is_included() -> bool {
    SETUP.is_some()
}

pub fn presence() -> Presence {
    match (fd_dsmode::driver_available(), is_installed()) {
        (true, _) => Presence::Working,
        (false, true) => Presence::Waiting,
        (false, false) => Presence::Missing,
    }
}

/// Its uninstall entry is written before the driver itself, so this looks for both.
fn is_installed() -> bool {
    let has = |key, value| read_text(HKEY_LOCAL_MACHINE, key, value).is_some();
    has(ENTRY, "DisplayName") && has(SERVICE, "ImagePath")
}

/// Asks for the administrator's permission, installs and waits for the end. **All USB devices stop for a few seconds.**
pub fn install() -> Result<()> {
    let setup = SETUP.context("this build doesn't include the driver")?;
    let copy = TrustedCopy::new(setup)?;
    // On its own thread, because the call needs COM and this one may belong to someone else.
    let code = std::thread::scope(|s| s.spawn(|| run_as_admin(&copy.file, OPTIONS)).join()).unwrap_or_else(|_| bail!("interrupted"))?;
    // Not by the code: 0.9.8.1 sometimes crashes (0xC0000374) while closing, with everything already installed.
    ensure!(is_installed(), "code {code:#X}");
    Ok(())
}

/// Restarts now, but lets other programs ask to save what is open in them.
pub fn restart_windows() -> Result<()> {
    let folder = std::env::var_os("SystemRoot").context("SystemRoot")?;
    let program = Path::new(&folder).join("System32\\shutdown.exe");
    let status = Command::new(program).args(["/r", "/t", "0"]).creation_flags(CREATE_NO_WINDOW).status()?;
    ensure!(status.success(), "shutdown.exe: {status}");
    Ok(())
}

/// The installer in a temporary folder. Until it is dropped, nobody can change or replace the file: it is about to
/// run as administrator.
struct TrustedCopy {
    folder: PathBuf,
    file: PathBuf,
    lock: Option<File>,
}

impl TrustedCopy {
    fn new(content: &[u8]) -> Result<TrustedCopy> {
        let moment = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let folder = std::env::temp_dir().join(format!("FlyPad-driver-{}-{moment}", std::process::id()));
        fs::create_dir(&folder)?;
        let mut copy = TrustedCopy { file: folder.join("usbip-win2-setup.exe"), folder, lock: None };
        fs::write(&copy.file, content)?;
        let mut lock = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&copy.file)?;
        // It was free for a moment between writing and locking.
        let mut written = Vec::with_capacity(content.len());
        lock.read_to_end(&mut written)?;
        ensure!(written == content, "the copy of the driver changed on the disk");
        copy.lock = Some(lock);
        Ok(copy)
    }
}

impl Drop for TrustedCopy {
    fn drop(&mut self) {
        self.lock = None;
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Returns the program's exit code.
fn run_as_admin(program: &Path, options: &str) -> Result<u32> {
    let (verb, file, options) = (wide("runas"), wide(program.to_str().context("folder name")?), wide(options));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: options.as_ptr(),
        ..Default::default()
    };
    // SAFETY: the thread is ours, and every text lives until the end of the function. The process handle is only used
    // after the call succeeds, and closed once.
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let started = ShellExecuteExW(&mut info);
        let error = Error::last_os_error();
        if com >= 0 {
            CoUninitialize();
        }
        if started == 0 {
            if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                bail!(Refused);
            }
            return Err(error.into());
        }
        ensure!(!info.hProcess.is_null(), "it did not start");
        let mut code = 0;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_cannot_be_changed_and_goes_away() {
        let copy = TrustedCopy::new(b"installer").unwrap();
        assert_eq!(fs::read(&copy.file).unwrap(), b"installer");
        assert!(fs::write(&copy.file, b"other").is_err());
        assert!(fs::remove_file(&copy.file).is_err());
        assert!(fs::rename(&copy.folder, copy.folder.with_extension("x")).is_err());
        let folder = copy.folder.clone();
        drop(copy);
        assert!(!folder.exists());
    }
}
