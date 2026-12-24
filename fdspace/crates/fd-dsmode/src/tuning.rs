//! Settings that can change while DualSense Mode runs: strength of the haptics and of the kick.
//!
//! Why: restarting the mode plugs the virtual DualSense in again, and the game only takes a new controller
//! if it is reopened (docs/10-virtual-dualsense.md). To calibrate by comparing with a
//! real DualSense, the values have to change with everything running.
//!
//! Who changes them: `fdd`'s terminal (commands `h`, `c`, `cm`) or the app's controls.
//! Who reads them: `output_worker`, on every round. They are atomics, so there is no lock.

use crate::shot_kick::KickOptions;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::time::Duration;

/// Accepted limits (the app and the terminal show the same ones).
pub const HAPTICS_GAIN_MAX: f32 = 4.0;
pub const KICK_MS_RANGE: std::ops::RangeInclusive<u32> = 10..=1000;

pub struct Tuning {
    /// Haptics gain × 1000 (atomics can't hold an `f32`).
    haptics_gain_milli: AtomicU32,
    kick_level: AtomicU8,
    kick_ms: AtomicU32,
}

impl Tuning {
    pub fn new(haptics_gain: f32, kick_level: u8, kick_ms: u32) -> Tuning {
        Tuning {
            haptics_gain_milli: AtomicU32::new(to_milli(haptics_gain)),
            kick_level: AtomicU8::new(kick_level),
            kick_ms: AtomicU32::new(kick_ms.clamp(*KICK_MS_RANGE.start(), *KICK_MS_RANGE.end())),
        }
    }

    /// Haptics gain (0 = off).
    pub fn haptics_gain(&self) -> f32 {
        self.haptics_gain_milli.load(Ordering::Relaxed) as f32 / 1000.0
    }

    /// Strength of the kick, 0-255 (0 = off).
    pub fn kick_level(&self) -> u8 {
        self.kick_level.load(Ordering::Relaxed)
    }

    /// How long the kick lasts, in ms.
    pub fn kick_ms(&self) -> u32 {
        self.kick_ms.load(Ordering::Relaxed)
    }

    /// The current kick, or `None` if it is off.
    pub fn kick(&self) -> Option<KickOptions> {
        let level = self.kick_level();
        (level > 0).then(|| KickOptions { level, duration: Duration::from_millis(self.kick_ms() as u64) })
    }

    /// 0 to [`HAPTICS_GAIN_MAX`]; anything else is refused and the value stays.
    pub fn set_haptics_gain(&self, gain: f32) -> Result<(), String> {
        if !(0.0..=HAPTICS_GAIN_MAX).contains(&gain) {
            return Err(format!("haptics go from 0 to {HAPTICS_GAIN_MAX}"));
        }
        self.haptics_gain_milli.store(to_milli(gain), Ordering::Relaxed);
        Ok(())
    }

    pub fn set_kick_level(&self, level: u8) {
        self.kick_level.store(level, Ordering::Relaxed);
    }

    /// Inside [`KICK_MS_RANGE`]; anything else is refused and the value stays.
    pub fn set_kick_ms(&self, ms: u32) -> Result<(), String> {
        if !KICK_MS_RANGE.contains(&ms) {
            return Err(format!("the kick lasts from {} to {} ms", KICK_MS_RANGE.start(), KICK_MS_RANGE.end()));
        }
        self.kick_ms.store(ms, Ordering::Relaxed);
        Ok(())
    }

    pub fn summary(&self) -> String {
        let kick = match self.kick() {
            Some(k) => format!("{} for {} ms", k.level, k.duration.as_millis()),
            None => "off".into(),
        };
        format!("haptics {:.2} | kick {kick}", self.haptics_gain())
    }
}

fn to_milli(gain: f32) -> u32 {
    (gain.clamp(0.0, HAPTICS_GAIN_MAX) * 1000.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setters_validate_and_keep_old_values() {
        let t = Tuning::new(0.5, 0, 80);
        assert!(t.kick().is_none());
        t.set_haptics_gain(0.8).unwrap();
        assert!(t.set_haptics_gain(9.0).is_err());
        assert_eq!(t.haptics_gain(), 0.8);
        t.set_kick_level(60);
        t.set_kick_ms(120).unwrap();
        assert!(t.set_kick_ms(5).is_err());
        let k = t.kick().unwrap();
        assert_eq!((k.level, k.duration.as_millis()), (60, 120));
    }
}
