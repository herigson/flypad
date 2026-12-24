//! The Geist font, embedded in the executable (SIL OFL 1.1 license, in `assets/fonts/OFL.txt`; from
//! Google Fonts).

use gpui::App;
use std::borrow::Cow;

const FILES: [&[u8]; 2] = [include_bytes!("../assets/fonts/Geist-Regular.ttf"), include_bytes!("../assets/fonts/Geist-SemiBold.ttf")];

/// Registers the fonts with GPUI. If that fails, the app goes on with the system's font.
pub fn load(cx: &App) {
    let fonts = FILES.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("[fonts] could not load Geist: {e:#}");
    }
}
