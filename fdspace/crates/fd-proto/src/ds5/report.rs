//! The DualSense's complete USB input report (`0x01`, 64 bytes), for virtual DualSenses that
//! take the whole report (`fd-usbds5`). Layout from Linux's `hid-playstation` driver,
//! moved by 1 byte because of the report ID:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0 | report ID `0x01` |
//! | 1–4 | LX, LY, RX, RY |
//! | 5–6 | analog L2, R2 |
//! | 7 | sequence counter |
//! | 8–10 | buttons (hat + face, shoulders/sticks/menus, PS/touchpad/mute) |
//! | 16–27 | gyro + accelerometer (6 × i16) |
//! | 28–31 | sensor timestamp (units of 1/3 µs) |
//! | 33–36, 37–40 | two touches on the touchpad (bit 7 of the 1st byte = "no touch") |
//! | 53 | status: battery level 0–10 (low nibble) and charging (high nibble) |
//! | 54 | connection: `0x18` = USB with data and power (what a real wired DualSense sends) |
//!
//! The bytes we don't fill in (12–15, 32, touchpad coordinates, 41–52, 55–63) come from a
//! **template** copied from a real DualSense, not from zeros: the virtual DS5 of Flydigi's driver uses
//! this same template and RE Requiem accepts it, while it ignored ours with zeros there
//! (docs/10-virtual-dualsense.md).

use super::input::Ds5Input;

pub const USB_INPUT_REPORT_LEN: usize = 64;

/// Byte 54 of a real DualSense on a cable (USB data and power bits).
const USB_CONNECTED: u8 = 0x18;

/// Input report of a real wired DualSense at rest, as Flydigi's driver reproduces it (read
/// from its virtual DS5's HID). The fields we build are written over it.
const TEMPLATE: [u8; USB_INPUT_REPORT_LEN] = [
    0x01, 0x80, 0x7F, 0x80, 0x7F, 0x00, 0x00, 0x94, 0x08, 0x00, 0x00, 0x00, 0xA7, 0xA1, 0xED, 0x31,
    0x0C, 0x00, 0x02, 0x00, 0xF5, 0xFF, 0x8A, 0xFF, 0x0E, 0x10, 0x8A, 0x00, 0x63, 0x52, 0x11, 0xA2,
    0x10, 0x80, 0xE4, 0xB2, 0x10, 0x80, 0x00, 0x00, 0x00, 0xB6, 0x09, 0x09, 0xA8, 0xC0, 0x7E, 0xE0,
    0x00, 0x02, 0x6E, 0x11, 0xA2, 0x10, 0x18, 0x00, 0xD2, 0x61, 0x31, 0xA3, 0x1D, 0xAB, 0xE4, 0x0C,
];

/// Battery the way the DualSense reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// 0 to 10 (each step = 10%).
    pub level: u8,
    pub charging: bool,
}

impl Battery {
    /// Converts the battery field of the Apex 5's heartbeat: high nibble 1 = charging;
    /// the low one is the level from 0 to 5, also while charging.
    pub fn from_apex(raw: u8) -> Battery {
        Battery { level: (raw & 0x0F).min(5) * 2, charging: raw >> 4 == 1 }
    }

    fn status_byte(self) -> u8 {
        let charging = if self.charging { 0x10 } else { 0x00 };
        charging | self.level.min(10)
    }
}

/// Builds the complete input report. `sequence` has to go up with each report and
/// `timestamp` is the sensor's time in units of 1/3 µs.
pub fn usb_input_report(i: &Ds5Input, sequence: u8, timestamp: u32, battery: Battery) -> [u8; USB_INPUT_REPORT_LEN] {
    let mut r = TEMPLATE;
    r[1..5].copy_from_slice(&[i.lx, i.ly, i.rx, i.ry]);
    r[5] = i.lt;
    r[6] = i.rt;
    r[7] = sequence;
    r[8] = i.buttons1;
    r[9] = i.buttons2;
    r[10] = i.special;
    r[16..28].copy_from_slice(&i.motion);
    r[28..32].copy_from_slice(&timestamp.to_le_bytes());
    r[33] |= 0x80; // no finger on the touchpad (the template is already like that)
    r[37] |= 0x80;
    r[53] = battery.status_byte();
    r[54] = USB_CONNECTED;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        let i = Ds5Input { lx: 1, ly: 2, rx: 3, ry: 4, lt: 5, rt: 6, buttons1: 0x28, buttons2: 0x01, special: 0x01, motion: [9; 12] };
        let r = usb_input_report(&i, 7, 0x0102_0304, Battery { level: 10, charging: false });
        assert_eq!(&r[..11], &[0x01, 1, 2, 3, 4, 5, 6, 7, 0x28, 0x01, 0x01]);
        assert_eq!(&r[16..28], &[9; 12]);
        assert_eq!(&r[28..32], &[0x04, 0x03, 0x02, 0x01]);
        assert_eq!((r[33], r[37], r[53], r[54]), (0x80, 0x80, 0x0A, 0x18));
        assert_eq!(&r[12..16], &TEMPLATE[12..16]); // the rest comes from the template
        assert_eq!(&r[56..], &TEMPLATE[56..]);
    }

    #[test]
    fn apex_battery() {
        assert_eq!(Battery::from_apex(0x14), Battery { level: 8, charging: true });
        assert_eq!(Battery::from_apex(0x05), Battery { level: 10, charging: false });
        assert_eq!(Battery::from_apex(0x02), Battery { level: 4, charging: false });
    }
}
