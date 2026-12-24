//! Peeks at the virtual DualSense that is already up (created by `fdd`), read only.
//! Finds ours (by its pairing address, feature 0x09); if there is none, takes the first
//! `054C:0CE6` (e.g. the one from Flydigi's driver). The first report is shown whole, in hex.
//!
//! Shows what a game would see: sequence, sticks, triggers and buttons, for a few seconds.
//! Writes nothing and touches no controller.
//!
//! Run: `cargo run --release -p fd-usbds5 --example peek -- [seconds]`

use hidapi::HidApi;
use std::time::{Duration, Instant};

/// Reads feature 0x09 (pairing) and checks whether it is our virtual DualSense's address.
fn is_ours(api: &HidApi, info: &hidapi::DeviceInfo) -> bool {
    let Ok(dev) = info.open_device(api) else { return false };
    let mut buf = [0u8; 20];
    buf[0] = 0x09;
    dev.get_feature_report(&mut buf).is_ok_and(|n| fd_usbds5::is_virtual_pairing_report(&buf[..n]))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5);
    let api = HidApi::new()?;
    let is_ds5 = |d: &&hidapi::DeviceInfo| d.vendor_id() == 0x054C && d.product_id() == 0x0CE6;
    let Some(info) = api
        .device_list()
        .find(|d| is_ds5(d) && is_ours(&api, d))
        .or_else(|| api.device_list().find(is_ds5))
    else {
        return Err("no DualSense (054C:0CE6) found: is fdd running?".into());
    };
    println!("HID: {:?}  serial {:?}  product {:?}", info.path(), info.serial_number(), info.product_string());
    let hid = info.open_device(&api)?;

    let started = Instant::now();
    let mut reports = 0u32;
    let mut last_seq = None;
    let mut buf = [0u8; 128];
    while started.elapsed() < Duration::from_secs(secs) {
        let n = hid.read_timeout(&mut buf, 200)?;
        if n == 0 {
            continue;
        }
        reports += 1;
        if reports == 1 {
            for (i, line) in buf[..n].chunks(16).enumerate() {
                let hex: Vec<String> = line.iter().map(|b| format!("{b:02X}")).collect();
                println!("  [{:2}] {}", i * 16, hex.join(" "));
            }
        }
        if last_seq != Some(buf[7]) && reports % 25 == 1 {
            println!(
                "{:>5} ms  id {:02X}  seq {:3}  LX {:3} LY {:3} RX {:3} RY {:3}  L2 {:3} R2 {:3}  btn {:02X} {:02X} {:02X}  bat {:02X}",
                started.elapsed().as_millis(),
                buf[0],
                buf[7],
                buf[1],
                buf[2],
                buf[3],
                buf[4],
                buf[5],
                buf[6],
                buf[8],
                buf[9],
                buf[10],
                buf[53]
            );
        }
        last_seq = Some(buf[7]);
    }
    println!("{reports} reports in {secs} s");
    Ok(())
}
