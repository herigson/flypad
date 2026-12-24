//! Replies to the feature reports that games ask the DualSense for (feature `GET_REPORT`).
//!
//! - `0x05` calibration (41 bytes): neutral values (no bias, ranges of ±8192), which is what
//!   `fd_proto::ds5` assumes when converting the Apex's gyro/accelerometer;
//! - `0x09` pairing (20 bytes): our "local" address (ends in "FDS"), the rest as in a
//!   real DualSense;
//! - `0x20` firmware and `0x22` hardware (64 bytes): **copies of a real DualSense's**, the way
//!   Flydigi's virtual driver answers them (read with `fdctl ds5-features`), with
//!   the address replaced by ours. With fields zeroed here (hardware model, firmware type and
//!   series) RE Requiem refused the device; Steam, which only reads date and version, didn't.
//!
//! The other feature reports the HID descriptor declares are answered with zeros of the right
//! size, instead of being refused (STALL).
//!
//! Initial structure ported from DSZ (github.com/MaximumFreak/dsz, `virt/mirror.rs`, MIT).

use crate::descriptors::HID_REPORT_DESCRIPTOR;

const CALIBRATION_LEN: usize = 41;
const PAIRING_LEN: usize = 20;
const INFO_LEN: usize = 64;

/// Locally administered address, with "FDS" (from fdspace, the app's old name) in the low bytes.
const ADDRESS: [u8; 6] = [0x02, 0x00, 0x00, b'F', b'D', b'S'];

/// A real DualSense's `0x20`: build "Dec 16 2022" "02:44:31", firmware type 2, series 4,
/// hardware 0x0513, main firmware 0x01070008, update version 0x0356.
const FIRMWARE_INFO: [u8; INFO_LEN] = [
    0x20, 0x44, 0x65, 0x63, 0x20, 0x31, 0x36, 0x20, 0x32, 0x30, 0x32, 0x32, 0x30, 0x32, 0x3A, 0x34,
    0x34, 0x3A, 0x33, 0x31, 0x02, 0x00, 0x04, 0x00, 0x13, 0x05, 0x00, 0x00, 0x08, 0x00, 0x07, 0x01,
    0x50, 0x58, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x56, 0x03, 0x00, 0x00,
    0x38, 0x00, 0x01, 0x00, 0x0B, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// A real DualSense's `0x22`; the controller's address is in bytes 17-22.
const HARDWARE_INFO: [u8; INFO_LEN] = [
    0x22, 0x02, 0x00, 0x13, 0x05, 0x00, 0x00, 0x08, 0x00, 0x07, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x73, 0x29, 0x45, 0x46, 0xC7, 0xBC, 0x0B, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00, 0x00, 0x18,
    0x00, 0x00, 0x00, 0x21, 0x28, 0x01, 0x00, 0x02, 0x00, 0x01, 0x03, 0x00, 0x00, 0x0C, 0xE2, 0x2F,
    0x12, 0x1B, 0x42, 0x0B, 0x00, 0x38, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
const HARDWARE_INFO_ADDRESS: std::ops::Range<usize> = 17..23;

/// Is the feature report 0x09 (pairing) read from a DualSense our virtual DualSense's?
/// This is how the virtual one is told from a real one, since neither has a serial.
pub fn is_virtual_pairing_report(report: &[u8]) -> bool {
    report.len() >= 7 && report[0] == 0x09 && report[1..7] == address_bytes()
}

/// Reply to feature report `id`, or `None` if the descriptor doesn't declare that id
/// (then the request is refused on USB, as in a real DualSense).
pub fn answer(id: u8) -> Option<Vec<u8>> {
    match id {
        0x05 => Some(calibration()),
        0x09 => Some(pairing()),
        0x20 => Some(FIRMWARE_INFO.to_vec()),
        0x22 => Some(hardware_info()),
        _ => declared_len(id).map(|len| {
            let mut v = vec![0u8; len];
            v[0] = id;
            v
        }),
    }
}

/// Size (with the id byte) of feature report `id` according to the HID descriptor.
///
/// Goes through the descriptor's short items keeping the global Report ID / Size / Count;
/// each Feature item adds to the current report.
pub fn declared_len(id: u8) -> Option<usize> {
    let d = &HID_REPORT_DESCRIPTOR;
    let (mut report_id, mut size, mut count) = (0u8, 0usize, 0usize);
    let mut bits = 0usize;
    let mut i = 0;
    while i < d.len() {
        let prefix = d[i];
        let len = match prefix & 0x03 { 3 => 4, n => n as usize };
        let mut value = 0usize;
        for (k, b) in d.get(i + 1..i + 1 + len)?.iter().enumerate() {
            value |= (*b as usize) << (8 * k);
        }
        match prefix & 0xFC {
            0x84 => report_id = value as u8, // Report ID
            0x74 => size = value,            // Report Size
            0x94 => count = value,           // Report Count
            0xB0 if report_id == id => bits += size * count, // Feature
            _ => {}
        }
        i += 1 + len;
    }
    (bits > 0).then(|| 1 + bits / 8)
}

fn calibration() -> Vec<u8> {
    // pitch/yaw/roll bias; gyro +/- per axis; gyro speed +/-; accelerometer +/- per axis
    const VALUES: [i16; 17] = [0, 0, 0, 8192, -8192, 8192, -8192, 8192, -8192, 540, 540, 8192, -8192, 8192, -8192, 8192, -8192];
    let mut v = vec![0u8; CALIBRATION_LEN];
    v[0] = 0x05;
    for (i, x) in VALUES.iter().enumerate() {
        v[1 + 2 * i..3 + 2 * i].copy_from_slice(&x.to_le_bytes());
    }
    v
}

/// The address as the DualSense sends it: from the least to the most significant byte.
fn address_bytes() -> [u8; 6] {
    let mut a = ADDRESS;
    a.reverse();
    a
}

/// Pairing: our address, then the 3 fixed bytes a real DualSense sends
/// (`08 25 00`) and no paired console/PC.
fn pairing() -> Vec<u8> {
    let mut v = vec![0u8; PAIRING_LEN];
    v[0] = 0x09;
    v[1..7].copy_from_slice(&address_bytes());
    v[7..10].copy_from_slice(&[0x08, 0x25, 0x00]);
    v
}

fn hardware_info() -> Vec<u8> {
    let mut v = HARDWARE_INFO.to_vec();
    v[HARDWARE_INFO_ADDRESS].copy_from_slice(&address_bytes());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_ids() {
        assert_eq!(answer(0x05).unwrap().len(), CALIBRATION_LEN);
        assert_eq!(answer(0x09).unwrap()[0], 0x09);
        assert_eq!(&answer(0x20).unwrap()[44..46], &[0x56, 0x03]);
        assert_eq!(&answer(0x22).unwrap()[17..23], b"SDF\0\0\x02");
        // sizes match the descriptor
        assert_eq!(declared_len(0x05), Some(CALIBRATION_LEN));
        assert_eq!(declared_len(0x09), Some(PAIRING_LEN));
        assert_eq!(declared_len(0x20), Some(INFO_LEN));
        assert_eq!(declared_len(0x22), Some(INFO_LEN));
        // others declared: zeros of the right size
        assert_eq!(answer(0x82).unwrap(), {
            let mut v = vec![0u8; 10];
            v[0] = 0x82;
            v
        });
        assert_eq!(answer(0xF5).unwrap().len(), 4);
        assert!(is_virtual_pairing_report(&answer(0x09).unwrap()));
        assert!(!is_virtual_pairing_report(&[0x09, 1, 2, 3, 4, 5, 6]));
        // not declared: refused
        assert_eq!(answer(0x01), None);
        assert_eq!(answer(0x33), None);
    }
}
