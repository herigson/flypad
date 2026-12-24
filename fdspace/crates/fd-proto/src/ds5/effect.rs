//! The DualSense's output report (what the game sends): rumble and trigger effects.
//!
//! Effect format: reverse engineered by the community (Nielk1 / TriggerEffectGenerator).
//! Each trigger takes 11 bytes: `[mode, p0..p9]`.

/// A DualSense trigger effect, already decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerEffect {
    Off,
    /// Resistance per zone (10 zones); strength 0 = inactive zone, 1..=8.
    Feedback { forces: [u8; 10] },
    /// Resistance between `start` and `end` (zones), which snaps after the end.
    Weapon { start: u8, end: u8, strength: u8 },
    Bow { start: u8, end: u8, strength: u8, snap: u8 },
    Galloping { start: u8, end: u8, first_foot: u8, second_foot: u8, frequency: u8 },
    /// Vibration per zone; amplitude 0 = inactive, 1..=8.
    Vibration { amplitudes: [u8; 10], frequency: u8 },
    Machine { start: u8, end: u8, amp_a: u8, amp_b: u8, frequency: u8, period: u8 },
    /// The "simple"/"limited" variants: positions 0-255.
    SimpleFeedback { position: u8, strength: u8 },
    SimpleWeapon { start: u8, end: u8, strength: u8 },
    SimpleVibration { position: u8, amplitude: u8, frequency: u8 },
    Unknown { mode: u8 },
}

fn zones_mask(p: &[u8]) -> u16 {
    u16::from_le_bytes([p[0], p[1]]) & 0x3FF
}

fn start_end(mask: u16) -> (u8, u8) {
    let start = if mask == 0 { 0 } else { mask.trailing_zeros() as u8 };
    let end = if mask == 0 { 9 } else { 15 - mask.leading_zeros() as u8 };
    (start, end)
}

/// Decodes `[mode, p0..p9]` (11 bytes per trigger in the output report).
pub fn decode_effect(b: &[u8]) -> TriggerEffect {
    if b.len() < 11 {
        return TriggerEffect::Unknown { mode: b.first().copied().unwrap_or(0) };
    }
    let mode = b[0];
    let p = &b[1..11];
    match mode {
        0x00 | 0x05 => TriggerEffect::Off,
        0x01 => TriggerEffect::SimpleFeedback { position: p[0], strength: p[1] },
        0x02 => TriggerEffect::SimpleWeapon { start: p[0], end: p[1], strength: p[2] },
        0x06 => TriggerEffect::SimpleVibration { frequency: p[0], amplitude: p[1], position: p[2] },
        // "Limited": strength 0..10
        0x11 => TriggerEffect::SimpleFeedback { position: p[0], strength: p[1].min(10) * 25 },
        0x12 => TriggerEffect::SimpleWeapon { start: p[0], end: p[1], strength: p[2].min(10) * 25 },
        0x21 | 0x26 => {
            let mask = zones_mask(p);
            let packed = u32::from_le_bytes([p[2], p[3], p[4], p[5]]);
            let mut vals = [0u8; 10];
            for (z, v) in vals.iter_mut().enumerate() {
                if mask & (1 << z) != 0 {
                    *v = ((packed >> (3 * z)) & 7) as u8 + 1;
                }
            }
            if mode == 0x21 {
                TriggerEffect::Feedback { forces: vals }
            } else {
                TriggerEffect::Vibration { amplitudes: vals, frequency: p[8] }
            }
        }
        0x25 => {
            let (start, end) = start_end(zones_mask(p));
            TriggerEffect::Weapon { start, end, strength: (p[2] & 7) + 1 }
        }
        0x22 => {
            let (start, end) = start_end(zones_mask(p));
            let pair = u16::from_le_bytes([p[2], p[3]]);
            TriggerEffect::Bow { start, end, strength: (pair & 7) as u8 + 1, snap: ((pair >> 3) & 7) as u8 + 1 }
        }
        0x23 => {
            let (start, end) = start_end(zones_mask(p));
            TriggerEffect::Galloping {
                start,
                end,
                second_foot: p[2] & 7,
                first_foot: (p[2] >> 3) & 7,
                frequency: p[3],
            }
        }
        0x27 => {
            let (start, end) = start_end(zones_mask(p));
            TriggerEffect::Machine {
                start,
                end,
                amp_a: (p[2] & 7) + 1,
                amp_b: ((p[2] >> 3) & 7) + 1,
                frequency: p[3],
                period: p[4],
            }
        }
        m => TriggerEffect::Unknown { mode: m },
    }
}

/// The DualSense's USB output report (`0x02`), as the virtual driver's callback delivers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ds5Output {
    pub flags0: u8,
    pub flags1: u8,
    /// Right motor (light/high frequency) and left motor (heavy).
    pub motor_right: u8,
    pub motor_left: u8,
    pub right: Option<TriggerEffect>,
    pub left: Option<TriggerEffect>,
    pub rumble_valid: bool,
}

pub fn parse_output(d: &[u8]) -> Option<Ds5Output> {
    // accepted with or without the report ID 0x02 in front
    let d = if d.first() == Some(&0x02) { &d[1..] } else { d };
    if d.len() < 32 {
        return None;
    }
    let (f0, f1) = (d[0], d[1]);
    Some(Ds5Output {
        flags0: f0,
        flags1: f1,
        motor_right: d[2],
        motor_left: d[3],
        rumble_valid: f0 & 0x03 != 0,
        // valid bits: 0x04 = right trigger, 0x08 = left trigger
        right: (f0 & 0x04 != 0).then(|| decode_effect(&d[10..21])),
        left: (f0 & 0x08 != 0).then(|| decode_effect(&d[21..32])),
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_flags() {
        let mut d = [0u8; 48];
        d[0] = 0x02;
        d[1] = 0x04 | 0x01; // right trigger + rumble
        d[3] = 10; // right motor
        d[4] = 200; // left motor
        d[11] = 0x05; // right effect's mode = off
        let o = parse_output(&d).unwrap();
        assert!(o.rumble_valid);
        assert_eq!((o.motor_right, o.motor_left), (10, 200));
        assert_eq!(o.right, Some(TriggerEffect::Off));
        assert_eq!(o.left, None);
    }
}
