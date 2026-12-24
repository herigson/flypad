//! Flydigi's app, if it is installed: only the screen's factory picture is read from it, which is Flydigi's
//! and so doesn't come with this app.

use super::registry::read_text;
use fd_proto::screen::Clip;
use std::path::Path;
use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;

/// The two braces at the end are the installer's own.
const KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{5BAABD3D-CC88-4A56-9190-67236577AFA1}}_is1";

/// The factory picture for the screen of an Apex 5 edition (`DeviceType`).
pub fn factory_image(edition: u8) -> Option<Clip> {
    let folder = read_text(HKEY_LOCAL_MACHINE, KEY, "InstallLocation")?;
    let file = format!("Configs/Controller/k5/default/default_screen_image_{edition}.bin");
    Clip::factory(std::fs::read(Path::new(&folder).join(file)).ok()?)
}
