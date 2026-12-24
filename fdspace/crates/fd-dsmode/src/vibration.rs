//! Mixer of the Apex 5's ordinary vibration (grip motors).
//!
//! Three sources may ask for vibration at the same time:
//! - the game's **rumble** (motors in the DualSense's output report);
//! - the game's **haptics** (the actuators' audio, only with the virtual DualSense through usbip);
//! - the **kick** (`--shot-kick`), a short pulse when a gun's wall is passed.
//!
//! Each one says what it wants; the motor gets the **maximum** of them, and only when the value changes.
//! Pure logic, no I/O: `output_worker` does the sending.

use std::time::Instant;

/// Below this (from 0 to 32767), the actuators' audio is taken as silence/noise.
const HAPTICS_NOISE_FLOOR: u16 = 300;

#[derive(Default)]
pub struct VibrationMixer {
    game: (u8, u8),
    haptics: (u8, u8),
    kick: Option<(u8, Instant)>,
    sent: Option<(u8, u8)>,
}

impl VibrationMixer {
    /// Rumble the game asked for: (left/heavy, right/light).
    pub fn set_game(&mut self, left: u8, right: u8) {
        self.game = (left, right);
    }

    /// Peaks of the actuators (0..32767) from the haptics meter, with gain.
    pub fn set_haptics(&mut self, peaks: (u16, u16), gain: f32) {
        self.haptics = (haptic_level(peaks.0, gain), haptic_level(peaks.1, gain));
    }

    /// A pulse of `level` on both motors until `until`.
    pub fn kick(&mut self, level: u8, until: Instant) {
        self.kick = Some((level, until));
    }

    /// What the motors should be doing now, if it changed since the last send.
    pub fn next(&mut self, now: Instant) -> Option<(u8, u8)> {
        if self.kick.is_some_and(|(_, until)| now >= until) {
            self.kick = None;
        }
        let k = self.kick.map_or(0, |(level, _)| level);
        let target = (self.game.0.max(self.haptics.0).max(k), self.game.1.max(self.haptics.1).max(k));
        if self.sent == Some(target) {
            return None;
        }
        self.sent = Some(target);
        Some(target)
    }
}

/// Audio peak (0..32767) -> motor intensity (0..255).
fn haptic_level(peak: u16, gain: f32) -> u8 {
    if peak < HAPTICS_NOISE_FLOOR {
        return 0;
    }
    ((peak as f32 / 32767.0) * 255.0 * gain).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn takes_the_strongest_source_and_sends_only_changes() {
        let now = Instant::now();
        let mut m = VibrationMixer::default();
        assert_eq!(m.next(now), Some((0, 0)));
        assert_eq!(m.next(now), None); // nothing changed
        m.set_game(100, 0);
        m.set_haptics((32767, 16384), 1.0);
        assert_eq!(m.next(now), Some((255, 128)));
        m.kick(200, now + Duration::from_millis(80));
        m.set_haptics((0, 0), 1.0);
        assert_eq!(m.next(now), Some((200, 200)));
        assert_eq!(m.next(now + Duration::from_millis(100)), Some((100, 0))); // the kick is over
    }

    #[test]
    fn haptics_noise_is_ignored() {
        assert_eq!(haptic_level(100, 1.0), 0);
        assert_eq!(haptic_level(32767, 0.5), 128);
    }
}
