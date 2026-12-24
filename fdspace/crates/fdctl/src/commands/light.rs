//! `fdctl light`: shows (read only) the active profile's light, without switching profiles.

use anyhow::{Context, Result};
use fd_control::Controller;
use fd_proto::profile::light::{Light, AREA};
use hidapi::HidApi;

pub fn run(api: &HidApi, verbose: bool) -> Result<()> {
    let ctl = Controller::open(api, verbose)?;
    let slot = ctl.slots()?.active;
    let block = ctl.read_active(slot)?;
    let light = Light::read(&block).context("the controller didn't return a light in the format we know")?;
    println!("Light of profile {}: {light:?}", slot + 1);
    let bytes = &block[AREA];
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02X}")).collect::<String>();
    println!("  header   {}", hex(&bytes[..20]));
    for (i, frame) in bytes[20..].chunks(36).enumerate() {
        println!("  frame {i}  {}", frame.chunks(3).map(hex).collect::<Vec<_>>().join(" "));
    }
    Ok(())
}
