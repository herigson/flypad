//! Smoke test of the virtual DualSense through usbip-win2 (touches no real controller).
//!
//! 1. creates the device;
//! 2. finds its HID in Windows (by the pairing address, feature 0x09);
//! 3. sends an input with the battery at 100% and reads it back, as a game would;
//! 4. writes an output report (trigger effect) as a game would and checks that it arrived;
//! 5. stays up for a few seconds so that the sound card can be checked in Windows.
//!
//! Run: `cargo run --release -p fd-usbds5 --example smoke`

use fd_usbds5::{VirtualDualSense, INPUT_REPORT_LEN};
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
    println!("usbip-win2 installed: {}", fd_usbds5::available());
    println!("default sound before: {:?}", fd_usbds5::default_playback_device());
    let started = Instant::now();
    let (pad, outputs) = VirtualDualSense::create(fd_usbds5::Layout::Full)?;
    println!("1. Virtual DualSense plugged in after {:?}", started.elapsed());

    // 3. input with the battery at 100% (status: level 10, discharging)
    let mut report = [0u8; INPUT_REPORT_LEN];
    report[0] = 0x01;
    report[1..5].copy_from_slice(&[0x80; 4]);
    report[8] = 0x08;
    report[33] = 0x80;
    report[37] = 0x80;
    report[53] = 0x0A;
    pad.set_input(&report);

    // 2. find our HID (Windows takes a moment to load the drivers)
    let mut api = HidApi::new()?;
    let mut found = None;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(250));
        api.refresh_devices()?;
        found = api
            .device_list()
            .find(|d| d.vendor_id() == 0x054C && d.product_id() == 0x0CE6 && is_ours(&api, d))
            .cloned();
        if found.is_some() {
            break;
        }
    }
    let Some(info) = found else {
        return Err("Windows didn't show the virtual DualSense's HID".into());
    };
    println!("2. HID found: {} ({:?})", info.product_string().unwrap_or("?"), info.path());
    let hid = info.open_device(&api)?;

    let mut buf = [0u8; 128];
    let n = hid.read_timeout(&mut buf, 500)?;
    println!(
        "3. input read: {n} bytes, report {:#04X}, battery (byte 53) = {:#04X}{}",
        buf[0],
        buf[53],
        if buf[53] == 0x0A { "  OK" } else { "  DIFFERENT" }
    );

    // 4. output report like a game's: right trigger with the Weapon effect (zones 4 and 8, strength 1)
    let mut out = [0u8; 48];
    out[0] = 0x02;
    out[1] = 0x04; // flag: right trigger
    out[11..15].copy_from_slice(&[0x25, 0x10, 0x01, 0x00]);
    hid.write(&out)?;
    match outputs.recv_timeout(Duration::from_secs(2)) {
        Ok(data) => println!(
            "4. output received: {} bytes, report {:#04X}, R2 effect {:#04X}{}",
            data.len(),
            data[0],
            data.get(11).copied().unwrap_or(0),
            if data.get(11) == Some(&0x25) { "  OK" } else { "" }
        ),
        Err(_) => println!("4. NO output arrived"),
    }

    println!("5. up for 6 s (check the sound card)... alive: {}", pad.alive());
    for _ in 0..3 {
        std::thread::sleep(Duration::from_secs(2));
        println!("   default sound now: {:?}", fd_usbds5::default_playback_device());
    }
    println!("   haptics: {:?}, audio blocks: {}", pad.haptics().levels(), pad.haptics().blocks());
    drop(pad);
    println!("Virtual DualSense removed.");
    std::thread::sleep(Duration::from_secs(1));
    println!("default sound after: {:?}", fd_usbds5::default_playback_device());
    Ok(())
}
