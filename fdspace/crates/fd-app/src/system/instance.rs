//! Only one copy of the app: two would fight over the controller. A second one asks the first to show itself
//! and leaves.

use super::{tray, wide};
use std::ptr::null;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, PostMessageW, ASFW_ANY};

const NAME: &str = "Local\\FlyPad";

/// While it exists, this is the app's copy in this Windows session.
pub struct Only(HANDLE);

impl Drop for Only {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is only closed here.
        unsafe { CloseHandle(self.0) };
    }
}

/// `None` = another copy is already open.
pub fn claim() -> Option<Only> {
    // SAFETY: the name ends in zero and lives until the end of the call; the last error is read right after.
    let (handle, error) = unsafe { (CreateMutexW(null(), 0, wide(NAME).as_ptr()), GetLastError()) };
    let only = Only(handle);
    (error != ERROR_ALREADY_EXISTS).then_some(only)
}

/// Asks the open copy to show its window.
pub fn show_running() {
    // SAFETY: the texts live until the end of the call; sending a message to a window that is gone just fails.
    unsafe {
        let window = FindWindowW(wide(tray::CLASS).as_ptr(), null());
        if !window.is_null() {
            // Without this Windows doesn't let the other copy come to the front.
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(window, tray::SHOW, 0, 0);
        }
    }
}
