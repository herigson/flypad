//! `fdctl ds5-features`: shows the feature reports of each connected DualSense (real or virtual).
//!
//! It only **reads** (feature GET_REPORT); nothing is written to the controller. Meant for comparing what
//! a real DualSense answers with what our virtual one answers (`fd-usbds5`), and for
//! copying real values when a game refuses ours.

use anyhow::Result;
use fd_proto::device::{PIDS_DUALSENSE, VID_SONY};
use fd_proto::frame::hex;
use hidapi::HidApi;

/// Feature reports to read, with the size of each (including the id byte).
/// Only the informative ones: calibration, pairing, firmware and hardware information.
const FEATURES: [(u8, usize, &str); 4] = [
    (0x05, 41, "sensor calibration"),
    (0x09, 20, "pairing (address)"),
    (0x20, 64, "firmware"),
    (0x22, 64, "hardware"),
];

pub fn run(api: &HidApi) -> Result<()> {
    let pads: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == VID_SONY && PIDS_DUALSENSE.contains(&d.product_id()))
        .collect();
    if pads.is_empty() {
        println!("No DualSense connected.");
        return Ok(());
    }
    for info in pads {
        let dev = match info.open_device(api) {
            Ok(d) => d,
            Err(e) => {
                println!("{:?}: could not open it ({e})", info.path());
                continue;
            }
        };
        let mut pairing = [0u8; 20];
        pairing[0] = 0x09;
        let ours = dev
            .get_feature_report(&mut pairing)
            .is_ok_and(|n| fd_usbds5::is_virtual_pairing_report(&pairing[..n]));
        println!(
            "\n{} {:04X}:{:04X} {}\n  {:?}",
            if ours { "[VIRTUAL FlyPad]" } else { "[DualSense]" },
            info.vendor_id(),
            info.product_id(),
            info.product_string().unwrap_or("?"),
            info.path()
        );
        for (id, len, name) in FEATURES {
            let mut buf = vec![0u8; len];
            buf[0] = id;
            match dev.get_feature_report(&mut buf) {
                Ok(n) => println!("  0x{id:02X} {name:<22} {}", hex(&buf[..n])),
                Err(e) => println!("  0x{id:02X} {name:<22} refused ({e})"),
            }
        }
    }
    Ok(())
}
