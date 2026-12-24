//! Imitation of a shot's kick (optional, `--shot-kick`).
//!
//! Why: games like Resident Evil Requiem shake the DualSense after a shot using
//! **haptics**, which on PC go through USB audio and don't reach a virtual DS5 without a sound card
//! (docs/04-adaptive-triggers.md). As an approximation, when the trigger goes past the "wall" of a
//! gun effect, we send a short pulse to the Apex's ordinary vibration.
//!
//! Who does what:
//! - `output_worker` knows which effect is active and publishes the wall's position in [`Walls`];
//! - `input_pump` reads the trigger's position and uses one [`KickDetector`] per side;
//! - the pulse itself is sent by `output_worker`, the only one that writes to the controller.

use fd_proto::controller::{Side, TriggerMode};
use fd_proto::ds5::TriggerEffect;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

/// Slack around the wall (0-255) so that a trembling finger doesn't fire it.
const MARGIN: u8 = 8;

/// Strength and duration of the pulse.
#[derive(Debug, Clone, Copy)]
pub struct KickOptions {
    pub level: u8,
    pub duration: Duration,
}

/// Position of each trigger's wall, shared between the threads. 0 = no wall.
#[derive(Default)]
pub struct Walls {
    left: AtomicU8,
    right: AtomicU8,
}

impl Walls {
    pub fn set(&self, side: Side, wall: Option<u8>) {
        let v = wall.map_or(0, |w| w.max(1));
        match side {
            Side::Left => self.left.store(v, Ordering::Relaxed),
            Side::Right => self.right.store(v, Ordering::Relaxed),
            Side::Both => {
                self.left.store(v, Ordering::Relaxed);
                self.right.store(v, Ordering::Relaxed);
            }
        }
    }

    pub fn get(&self, side: Side) -> Option<u8> {
        let v = match side {
            Side::Left => self.left.load(Ordering::Relaxed),
            _ => self.right.load(Ordering::Relaxed),
        };
        (v != 0).then_some(v)
    }
}

/// Only "gun" effects have the snap we want to imitate; steady resistance doesn't.
pub fn wall_for(effect: &TriggerEffect, mode: &TriggerMode) -> Option<u8> {
    let is_weapon = matches!(
        effect,
        TriggerEffect::Weapon { .. } | TriggerEffect::Bow { .. } | TriggerEffect::SimpleWeapon { .. }
    );
    match (is_weapon, mode) {
        (true, TriggerMode::Race { stroke, .. }) => Some(*stroke),
        _ => None,
    }
}

/// Fires once when the wall is crossed while pressing; rearms when the trigger goes back before it.
#[derive(Default)]
pub struct KickDetector {
    fired: bool,
}

impl KickDetector {
    /// `true` at the moment the kick should happen.
    pub fn update(&mut self, wall: Option<u8>, position: u8) -> bool {
        let Some(wall) = wall else {
            self.fired = false;
            return false;
        };
        if !self.fired && position >= wall.saturating_add(MARGIN) {
            self.fired = true;
            return true;
        }
        if self.fired && position < wall.saturating_sub(MARGIN) {
            self.fired = false;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_once_per_press() {
        let mut d = KickDetector::default();
        let wall = Some(100);
        assert!(!d.update(wall, 50));
        assert!(!d.update(wall, 105)); // inside the slack
        assert!(d.update(wall, 120)); // went past: kick
        assert!(!d.update(wall, 200)); // still pressed: doesn't repeat
        assert!(!d.update(wall, 95)); // came back, but still close to the wall
        assert!(!d.update(wall, 60)); // released: rearms
        assert!(d.update(wall, 130)); // another shot
    }

    #[test]
    fn no_wall_no_kick() {
        let mut d = KickDetector::default();
        assert!(!d.update(None, 255));
    }

    #[test]
    fn only_weapon_effects_have_walls() {
        let race = TriggerMode::Race { stroke: 97, resistance: 23, match_stroke: false };
        let weapon = TriggerEffect::Weapon { start: 4, end: 8, strength: 1 };
        let feedback = TriggerEffect::Feedback { forces: [0, 0, 0, 0, 1, 1, 1, 1, 1, 1] };
        assert_eq!(wall_for(&weapon, &race), Some(97));
        assert_eq!(wall_for(&feedback, &race), None);
    }
}
