//! The opposite way from `effect`: building effects and the USB output report for a **real**
//! DualSense. Used for calibration (`fdctl compare`): the same effect goes to the DualSense
//! and, translated, to the Apex 5, and you compare the two by hand.

use super::effect::TriggerEffect;

/// Size of the DualSense's USB output report, including the report ID 0x02.
pub const USB_OUTPUT_REPORT_LEN: usize = 48;

/// Zone mask with one bit at `start` and another at `end` (Weapon, Bow, Galloping, Machine).
fn start_end_mask(start: u8, end: u8) -> u16 {
    (1u16 << start.min(9)) | (1u16 << end.min(9))
}

/// Mask of active zones + 3-bit values per zone (Feedback, Vibration).
fn zone_values(values: &[u8; 10]) -> (u16, u32) {
    let mut mask = 0u16;
    let mut packed = 0u32;
    for (z, &v) in values.iter().enumerate() {
        if v > 0 {
            mask |= 1 << z;
            packed |= ((v.min(8) - 1) as u32) << (3 * z);
        }
    }
    (mask, packed)
}

/// `[mode, p0..p9]`, a trigger's 11-byte block.
pub fn encode_effect(e: &TriggerEffect) -> [u8; 11] {
    let mut b = [0u8; 11];
    let (mode, p) = b.split_at_mut(1);
    let put_mask = |p: &mut [u8], m: u16| p[..2].copy_from_slice(&m.to_le_bytes());
    mode[0] = match *e {
        TriggerEffect::Off | TriggerEffect::Unknown { .. } => 0x05,
        TriggerEffect::SimpleFeedback { position, strength } => {
            p[0] = position;
            p[1] = strength;
            0x01
        }
        TriggerEffect::SimpleWeapon { start, end, strength } => {
            p[0] = start;
            p[1] = end;
            p[2] = strength;
            0x02
        }
        TriggerEffect::SimpleVibration { position, amplitude, frequency } => {
            p[0] = frequency;
            p[1] = amplitude;
            p[2] = position;
            0x06
        }
        TriggerEffect::Feedback { forces } => {
            let (mask, packed) = zone_values(&forces);
            put_mask(p, mask);
            p[2..6].copy_from_slice(&packed.to_le_bytes());
            0x21
        }
        TriggerEffect::Vibration { amplitudes, frequency } => {
            let (mask, packed) = zone_values(&amplitudes);
            put_mask(p, mask);
            p[2..6].copy_from_slice(&packed.to_le_bytes());
            p[8] = frequency;
            0x26
        }
        TriggerEffect::Weapon { start, end, strength } => {
            put_mask(p, start_end_mask(start, end));
            p[2] = strength.clamp(1, 8) - 1;
            0x25
        }
        TriggerEffect::Bow { start, end, strength, snap } => {
            put_mask(p, start_end_mask(start, end));
            let pair = (strength.clamp(1, 8) - 1) as u16 | (((snap.clamp(1, 8) - 1) as u16) << 3);
            p[2..4].copy_from_slice(&pair.to_le_bytes());
            0x22
        }
        TriggerEffect::Galloping { start, end, first_foot, second_foot, frequency } => {
            put_mask(p, start_end_mask(start, end));
            p[2] = (second_foot & 7) | ((first_foot & 7) << 3);
            p[3] = frequency;
            0x23
        }
        TriggerEffect::Machine { start, end, amp_a, amp_b, frequency, period } => {
            put_mask(p, start_end_mask(start, end));
            p[2] = (amp_a.clamp(1, 8) - 1) | ((amp_b.clamp(1, 8) - 1) << 3);
            p[3] = frequency;
            p[4] = period;
            0x27
        }
    };
    b
}

/// USB output report (`0x02`) that only changes the given triggers (`Some`).
/// Rumble, LEDs and audio are left alone.
pub fn usb_output_report(right: Option<&TriggerEffect>, left: Option<&TriggerEffect>) -> [u8; USB_OUTPUT_REPORT_LEN] {
    let mut r = [0u8; USB_OUTPUT_REPORT_LEN];
    r[0] = 0x02;
    if let Some(e) = right {
        r[1] |= 0x04;
        r[11..22].copy_from_slice(&encode_effect(e));
    }
    if let Some(e) = left {
        r[1] |= 0x08;
        r[22..33].copy_from_slice(&encode_effect(e));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds5::effect::{decode_effect, parse_output};

    /// Everything that is encoded has to come back equal from the decoder.
    #[test]
    fn round_trip() {
        let effects = [
            TriggerEffect::Off,
            TriggerEffect::Weapon { start: 4, end: 8, strength: 1 },
            TriggerEffect::Feedback { forces: [0, 0, 3, 3, 3, 5, 5, 8, 8, 8] },
            TriggerEffect::Vibration { amplitudes: [0, 0, 0, 0, 6, 6, 6, 6, 6, 6], frequency: 30 },
            TriggerEffect::Bow { start: 2, end: 5, strength: 8, snap: 4 },
            TriggerEffect::Machine { start: 1, end: 9, amp_a: 2, amp_b: 7, frequency: 5, period: 3 },
            TriggerEffect::SimpleFeedback { position: 100, strength: 200 },
        ];
        for e in effects {
            assert_eq!(decode_effect(&encode_effect(&e)), e, "{e:?}");
        }
    }

    #[test]
    fn report_flags_and_parse() {
        let w = TriggerEffect::Weapon { start: 4, end: 8, strength: 1 };
        let r = usb_output_report(Some(&w), None);
        assert_eq!(r[1], 0x04);
        let parsed = parse_output(&r).unwrap();
        assert_eq!(parsed.right, Some(w));
        assert_eq!(parsed.left, None);
    }
}
