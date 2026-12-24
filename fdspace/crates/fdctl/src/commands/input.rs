//! `raw` (raw bytes) and `watch` (decoded state) of the controller's input.

use anyhow::Result;
use fd_hid::Dev;
use fd_proto::controller;
use fd_proto::device::DeviceKind;
use fd_proto::frame::hex;
use fd_proto::input::RawInput;
use hidapi::HidApi;
use std::io::Write;
use std::time::{Duration, Instant};

pub fn raw(api: &HidApi, v: bool, secs: u64, all: bool) -> Result<()> {
    let dev = Dev::open(api, DeviceKind::Controller, v)?;
    // Only turns the raw stream on; XInput is left alone (controller_data = None).
    dev.request(controller::enable_raw_data(None, Some(true), None, None, None), |_| true)?;
    println!("Raw data on for {secs}s. Move the buttons, sticks and triggers, and turn the controller around.");
    let start = Instant::now();
    let end = start + Duration::from_secs(secs);
    let mut last: Vec<u8> = vec![];
    let mut count = 0u32;
    while Instant::now() < end {
        if let Some(d) = dev.read(Duration::from_millis(100))? {
            count += 1;
            if all || d != last {
                println!("{:>7.3}s [{:>2}] {}", start.elapsed().as_secs_f32(), d.len(), hex(&d));
                last = d;
            }
        }
    }
    let _ = dev.request(controller::enable_raw_data(None, Some(false), None, None, None), |_| true);
    println!("Off. {count} reports in {secs}s ({:.0} Hz).", count as f32 / secs as f32);
    Ok(())
}

pub fn watch(api: &HidApi, v: bool, secs: u64) -> Result<()> {
    let dev = Dev::open(api, DeviceKind::Controller, v)?;
    dev.request(controller::enable_raw_data(None, Some(true), None, None, None), |_| true)?;
    println!("Showing input for {secs}s (Ctrl+C doesn't turn raw mode off; wait for the end).");
    let end = Instant::now() + Duration::from_secs(secs);
    let mut last_buttons = u32::MAX;
    let mut last_print = Instant::now();
    while Instant::now() < end {
        let Some(d) = dev.read(Duration::from_millis(100))? else { continue };
        let Some(r) = RawInput::parse(&d) else { continue };
        if r.buttons != last_buttons {
            let unk = r.unknown_bits();
            let extra = if unk != 0 { format!("  unknown bits: {unk:#010X}") } else { String::new() };
            // \x1b[2K clears the whole status line before writing the event
            println!("\r\x1b[2Kbuttons: [{}]{extra}", r.pressed().join(" "));
            last_buttons = r.buttons;
        }
        if last_print.elapsed() > Duration::from_millis(80) {
            print!(
                "\rL({:>6},{:>6}) R({:>6},{:>6}) LT {:>3} RT {:>3} gyro {:>6} {:>6} {:>6} acc {:>6} {:>6} {:>6}",
                r.lx, r.ly, r.rx, r.ry, r.lt, r.rt, r.gyro[0], r.gyro[1], r.gyro[2], r.accel[0], r.accel[1], r.accel[2]
            );
            let _ = std::io::stdout().flush();
            last_print = Instant::now();
        }
    }
    let _ = dev.request(controller::enable_raw_data(None, Some(false), None, None, None), |_| true);
    println!("\nRaw mode off.");
    Ok(())
}
