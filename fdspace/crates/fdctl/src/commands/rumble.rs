//! `rumble`: tests the Apex 5's vibration motors directly (cmd 0x12).

use anyhow::Result;
use fd_hid::Dev;
use fd_proto::controller;
use fd_proto::device::DeviceKind;
use hidapi::HidApi;
use std::time::Duration;

#[derive(clap::Args)]
pub struct RumbleArgs {
    /// Left grip motor (heavy), 0-255
    #[arg(long, default_value_t = 0)]
    left: u8,
    /// Right grip motor (light), 0-255
    #[arg(long, default_value_t = 0)]
    right: u8,
    /// Left trigger motor, 0-255
    #[arg(long, default_value_t = 0)]
    trigger_left: u8,
    /// Right trigger motor, 0-255
    #[arg(long, default_value_t = 0)]
    trigger_right: u8,
    /// How long to vibrate, in seconds (then it stops)
    #[arg(long, default_value_t = 2)]
    secs: u64,
}

pub fn run(api: &HidApi, v: bool, a: RumbleArgs) -> Result<()> {
    let dev = Dev::open(api, DeviceKind::Controller, v)?;
    println!(
        "Vibrating for {}s: grips {}/{}, triggers {}/{}",
        a.secs, a.left, a.right, a.trigger_left, a.trigger_right
    );
    dev.send(controller::vibration(a.left, a.right, a.trigger_left, a.trigger_right))?;
    std::thread::sleep(Duration::from_secs(a.secs));
    dev.send(controller::vibration(0, 0, 0, 0))?;
    println!("Off.");
    Ok(())
}
