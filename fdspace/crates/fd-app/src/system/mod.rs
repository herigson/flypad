//! What the app asks Windows for on its own, outside gpui: the tray icon, starting with
//! Windows, one copy of the app only, the driver of DualSense Mode, the factory picture Space Station installs and the
//! animation preference. All of the app's `unsafe` is here.

pub mod driver;
pub mod instance;
mod registry;
pub mod space_station;
pub mod startup;
pub mod tray;

use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};

/// "Animation effects" off in Settings > Accessibility. When in doubt, no.
pub fn reduce_motion() -> bool {
    let mut animations: i32 = 1;
    // SAFETY: this query writes a BOOL to the given address, which lives until the end of the call.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animations).cast(), 0) };
    ok != 0 && animations == 0
}

/// Text the way Windows takes it: UTF-16 ending in zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
