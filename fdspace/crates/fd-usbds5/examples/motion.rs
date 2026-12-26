//! Records the motion a game gets from the virtual DualSense, read only.
//! Waits for DualSense Mode to be turned on, then writes one CSV line per report until the mode
//! is turned off (or the time is over): time in ms, gyro in degrees per second and accelerometer
//! in g, both converted with the calibration the device itself gives (feature 0x05), as SDL and Linux do.
//!
//! At rest on a table, a real DualSense gives accel Y = +1 g and gyro near 0.
//!
//! Run: `cargo run --release -p fd-usbds5 --example motion -- [seconds] > motion.csv`
//! With `--real` it reads a real DualSense on a USB cable instead, to compare the two.

use hidapi::{HidApi, HidDevice};
use std::io::Write;
use std::time::{Duration, Instant};

const WAIT_FOR_DEVICE: Duration = Duration::from_secs(600);

/// The virtual DualSense, or a real one on a cable to compare with.
fn open(api: &HidApi, real: bool) -> Option<HidDevice> {
    api.device_list().filter(|d| d.vendor_id() == 0x054C && d.product_id() == 0x0CE6).find_map(|d| {
        let dev = d.open_device(api).ok()?;
        let mut buf = [0u8; 20];
        buf[0] = 0x09;
        let n = dev.get_feature_report(&mut buf).ok()?;
        (fd_usbds5::is_virtual_pairing_report(&buf[..n]) != real).then_some(dev)
    })
}

fn i16_at(b: &[u8], i: usize) -> f64 {
    i16::from_le_bytes([b[i], b[i + 1]]) as f64
}

/// Units per raw step: gyro (degrees per second) and accelerometer (g), for each axis.
fn scales(dev: &HidDevice) -> Result<([f64; 3], [f64; 3]), hidapi::HidError> {
    let mut c = [0u8; 64];
    c[0] = 0x05;
    dev.get_feature_report(&mut c)?;
    let speed = i16_at(&c, 19) + i16_at(&c, 21);
    let range = |first: usize, k: usize| (i16_at(&c, first + 4 * k) - i16_at(&c, first + 2 + 4 * k)).abs();
    Ok(([0, 1, 2].map(|k| speed / range(7, k)), [0, 1, 2].map(|k| 2.0 / range(23, k))))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let real = args.iter().any(|a| a == "--real");
    let secs: u64 = args.iter().find_map(|a| a.parse().ok()).unwrap_or(120);
    let mut api = HidApi::new()?;
    let waiting = Instant::now();
    let dev = loop {
        if let Some(dev) = open(&api, real) {
            break dev;
        }
        if waiting.elapsed() > WAIT_FOR_DEVICE {
            return Err("no DualSense showed up".into());
        }
        std::thread::sleep(Duration::from_secs(1));
        api.refresh_devices()?;
    };
    let (gyro, accel) = scales(&dev)?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "ms,gyro_x,gyro_y,gyro_z,accel_x,accel_y,accel_z")?;
    let started = Instant::now();
    let mut buf = [0u8; 64];
    while started.elapsed() < Duration::from_secs(secs) {
        let Ok(n) = dev.read_timeout(&mut buf, 200) else { break }; // the mode was turned off
        if n < 28 || buf[0] != 0x01 {
            continue;
        }
        let g = [0, 1, 2].map(|k| i16_at(&buf, 16 + 2 * k) * gyro[k]);
        let a = [0, 1, 2].map(|k| i16_at(&buf, 22 + 2 * k) * accel[k]);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        writeln!(out, "{ms:.1},{:.2},{:.2},{:.2},{:.3},{:.3},{:.3}", g[0], g[1], g[2], a[0], a[1], a[2])?;
    }
    Ok(())
}
