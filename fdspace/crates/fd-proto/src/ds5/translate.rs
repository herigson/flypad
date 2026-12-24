//! Translation: DualSense effect -> one of the Flydigi firmware's own modes.
//!
//! The firmware only has ready-made modes (Race, Sniper, Recoil, Lock, Vibration), so each
//! effect becomes the closest one. Table and reasons in `docs/04-adaptive-triggers.md`.
//!
//! The strength and position scales are in [`Calibration`], tuned by comparing
//! side by side with a real DualSense (`fdctl compare`).

use super::effect::TriggerEffect;
use crate::controller::TriggerMode;

/// Matches the feel of the DualSense on the Apex 5.
/// The default values were measured side by side with a real DualSense (`docs/09-calibration.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calibration {
    /// Strength on the Apex (0-255) for each DualSense strength 1..=8, in the resistance effects
    /// (Feedback, Weapon, Bow).
    pub resistance: [u8; 8],
    /// Intensity on the Apex (0-255) for each DualSense amplitude 1..=8, in the vibration effects.
    pub vibration: [u8; 8],
    /// Position on the Apex = position on the DualSense × `stroke_scale_pct` / 100 + `stroke_offset`.
    /// The useful travel of the Apex's trigger is shorter, which is why the scale is below 100%.
    pub stroke_scale_pct: u16,
    pub stroke_offset: i16,
}

impl Default for Calibration {
    fn default() -> Self {
        Calibration {
            // Measured: strength 1 = 23, 4 = 114, 8 = 235; the middle confirmed that it is linear.
            resistance: [23, 53, 84, 114, 144, 174, 205, 235],
            // Not calibrated yet: linear scale.
            vibration: [31, 63, 95, 127, 159, 191, 223, 255],
            // Measured: zone 4 (102) -> 96 and zone 7 (179) -> 160.
            stroke_scale_pct: 84,
            stroke_offset: 11,
        }
    }
}

impl Calibration {
    /// DualSense zone (0..9) -> position along the Apex's travel (0..255).
    pub fn zone(&self, z: u8) -> u8 {
        self.position(((z.min(9) as u16 * 255 + 5) / 10) as u8)
    }

    /// DualSense position 0..255 -> Apex position.
    pub fn position(&self, p: u8) -> u8 {
        let scaled = (p as i32 * self.stroke_scale_pct as i32 + 50) / 100;
        (scaled + self.stroke_offset as i32).clamp(0, 255) as u8
    }

    /// DualSense strength 1..=8 -> Apex strength. 0 = no strength.
    pub fn resistance_level(&self, f: u8) -> u8 {
        level(&self.resistance, f)
    }

    pub fn vibration_level(&self, a: u8) -> u8 {
        level(&self.vibration, a)
    }

    /// Strength 0..255 ("simple" effects) -> level 1..8 -> Apex strength.
    fn resistance_byte(&self, s: u8) -> u8 {
        self.resistance_level(byte_to_level(s))
    }

    fn vibration_byte(&self, s: u8) -> u8 {
        self.vibration_level(byte_to_level(s))
    }
}

fn level(table: &[u8; 8], f: u8) -> u8 {
    if f == 0 { 0 } else { table[(f.min(8) - 1) as usize] }
}

/// 1..=255 -> 1..=8 (0 stays 0).
fn byte_to_level(s: u8) -> u8 {
    if s == 0 { 0 } else { ((s as u16 * 8 + 254) / 255) as u8 }
}

/// Turns a DualSense effect into the closest of the Apex 5's own modes.
pub fn translate(e: &TriggerEffect, cal: &Calibration) -> TriggerMode {
    match *e {
        TriggerEffect::Off | TriggerEffect::Unknown { .. } => TriggerMode::Off,

        // ---- steady resistance -> Race
        TriggerEffect::Feedback { forces } => {
            let active: Vec<(usize, u8)> = forces.iter().copied().enumerate().filter(|(_, f)| *f > 0).collect();
            let Some(&(first, _)) = active.first() else { return TriggerMode::Off };
            let avg = active.iter().map(|(_, f)| *f as u16).sum::<u16>() / active.len() as u16;
            TriggerMode::Race {
                stroke: cal.zone(first as u8),
                resistance: cal.resistance_level(avg as u8).max(1),
                match_stroke: false,
            }
        }
        TriggerEffect::SimpleFeedback { position, strength } => match strength {
            0 => TriggerMode::Off,
            s => TriggerMode::Race { stroke: cal.position(position), resistance: cal.resistance_byte(s), match_stroke: false },
        },

        // ---- a wall that snaps (a gun's trigger, a bow) -> also Race.
        // Compared with a real DualSense, the firmware's Recoil shakes a little after that
        // point, which the DualSense doesn't do; Race felt the same (docs/09-calibration.md).
        TriggerEffect::Weapon { start, strength, .. } | TriggerEffect::Bow { start, strength, .. } => {
            TriggerMode::Race { stroke: cal.zone(start), resistance: cal.resistance_level(strength), match_stroke: false }
        }
        TriggerEffect::SimpleWeapon { start, strength, .. } => match strength {
            0 => TriggerMode::Off,
            s => TriggerMode::Race { stroke: cal.position(start), resistance: cal.resistance_byte(s), match_stroke: false },
        },

        // ---- vibration -> Sniper (the mode that vibrates while pressed; Space Station uses it for 0x26/0x06 too)
        TriggerEffect::Vibration { amplitudes, frequency } => {
            let Some(z) = amplitudes.iter().position(|a| *a > 0) else { return TriggerMode::Off };
            let max = amplitudes.iter().copied().max().unwrap_or(0);
            sniper(cal.zone(z as u8), cal.vibration_level(max), frequency)
        }
        TriggerEffect::SimpleVibration { position, amplitude, frequency } => {
            if amplitude == 0 || frequency == 0 {
                TriggerMode::Off
            } else {
                sniper(cal.position(position), cal.vibration_byte(amplitude), frequency)
            }
        }
        TriggerEffect::Galloping { start, frequency, first_foot, second_foot, .. } => {
            sniper(cal.zone(start), cal.vibration_level(first_foot.max(second_foot) + 1), frequency)
        }
        TriggerEffect::Machine { start, amp_a, amp_b, frequency, .. } => {
            sniper(cal.zone(start), cal.vibration_level(amp_a.max(amp_b)), frequency)
        }
    }
}

fn sniper(stroke: u8, strength: u8, frequency: u8) -> TriggerMode {
    TriggerMode::Sniper { stroke, pressure: 1, strength, frequency: frequency.max(1), match_stroke: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn race(stroke: u8, resistance: u8) -> TriggerMode {
        TriggerMode::Race { stroke, resistance, match_stroke: false }
    }

    /// The points measured in the calibration have to come out (almost) equal from the default formula.
    #[test]
    fn calibrated_points() {
        let cal = Calibration::default();
        // Resident Evil Requiem while aiming; measured: Race 96 / 23
        let requiem = TriggerEffect::Weapon { start: 4, end: 8, strength: 1 };
        assert_eq!(translate(&requiem, &cal), race(97, 23));
        // measured: Race 160 / 114
        let zone7 = TriggerEffect::Weapon { start: 7, end: 9, strength: 4 };
        assert_eq!(translate(&zone7, &cal), race(161, 114));
        // measured: 235
        let max = TriggerEffect::Weapon { start: 4, end: 8, strength: 8 };
        assert_eq!(translate(&max, &cal), race(97, 235));
    }

    #[test]
    fn feedback_from_zone_4() {
        let e = TriggerEffect::Feedback { forces: [0, 0, 0, 0, 6, 6, 6, 6, 6, 6] };
        assert_eq!(translate(&e, &Calibration::default()), race(97, 174));
    }

    #[test]
    fn custom_calibration_is_applied() {
        let cal = Calibration {
            resistance: [80, 100, 120, 140, 160, 180, 200, 220],
            stroke_scale_pct: 100,
            stroke_offset: 20,
            ..Default::default()
        };
        let e = TriggerEffect::Weapon { start: 4, end: 8, strength: 1 };
        assert_eq!(translate(&e, &cal), race(122, 80));
    }

    #[test]
    fn byte_levels() {
        assert_eq!(byte_to_level(0), 0);
        assert_eq!(byte_to_level(1), 1);
        assert_eq!(byte_to_level(32), 2);
        assert_eq!(byte_to_level(255), 8);
    }
}
