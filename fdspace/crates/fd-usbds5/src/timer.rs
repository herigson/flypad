//! 1 ms resolution for Windows' `sleep` while the virtual DualSense exists.
//! Without it, the default (~15.6 ms) would make the 1 ms audio windows late.

use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};

/// While it exists, the system timer runs at 1 ms.
pub(crate) struct OneMillisecond;

impl OneMillisecond {
    pub fn new() -> Self {
        // SAFETY: a call without pointers; undone in Drop.
        unsafe { timeBeginPeriod(1) };
        OneMillisecond
    }
}

impl Drop for OneMillisecond {
    fn drop(&mut self) {
        // SAFETY: pairs with the timeBeginPeriod(1) above.
        unsafe { timeEndPeriod(1) };
    }
}
