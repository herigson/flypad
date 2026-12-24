//! How each trigger resists the finger in Xbox mode, per profile: the Apex 5's 6 modes.
//!
//! They are the same effects as in `controller::TriggerMode`, stored in the profile's "adaptive"
//! area (20 bytes per trigger from 185 on). The travel (123–136) and the "trigger vibration"
//! (154–182) exist in the block, but aren't used on the Apex 5: they belong to other models.
//!
//! The names `Sniper` and `Recoil` in `TriggerMode` (modes 2 and 3) are the opposite of what Space
//! Station shows on screen; here the ones on screen count: 2 = machine gun, 3 = sniper.

use super::Hand;
use crate::controller::{force_trigger, trigger_with_grip, Side, TriggerMode};
use crate::frame::Packet;
use std::ops::{Range, RangeInclusive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeelMode {
    Normal = 0,
    Racing = 1,
    MachineGun = 2,
    Sniper = 3,
    Lock = 4,
    /// Vibrates along with the grip on the same side.
    Vibration = 5,
}

impl FeelMode {
    pub const ALL: [FeelMode; 6] = [FeelMode::Normal, FeelMode::Racing, FeelMode::MachineGun, FeelMode::Sniper, FeelMode::Lock, FeelMode::Vibration];
}

/// A setting of the mode. The ranges are the ones Space Station offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
    /// Range of the travel that counts (normal mode).
    From,
    To,
    /// Where the resistance starts.
    Start,
    Resistance,
    /// Machine gun: strength to start, intensity and frequency of the jolts.
    Pressure,
    Strength,
    Frequency,
    /// Sniper: how much travel the resistance lasts before it gives way.
    Travel,
    /// Vibration: intensity, least game vibration to react to, and travel.
    Intensity,
    Ignore,
    Stroke,
}

impl Param {
    pub fn range(self, mode: FeelMode) -> RangeInclusive<u8> {
        match self {
            Param::From | Param::To => 0..=255,
            Param::Start if mode == FeelMode::Lock => 20..=200,
            Param::Start => 0..=192,
            Param::Intensity => 0..=200,
            Param::Stroke => 1..=200,
            _ => 1..=255,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerFeel {
    pub mode: FeelMode,
    /// In the order of [`TriggerFeel::params`]; the rest is 0.
    values: [u8; 4],
    /// Machine gun and sniper: the game only gets the trigger from the resistance point on.
    pub from_start: bool,
}

const ADAPTIVE: usize = 185;
/// Positions inside the 20 bytes: the link to the grip and the mode's parameters.
const BIND: usize = 1;
const PARAMS: usize = 10;

impl TriggerFeel {
    /// The mode with its starting values.
    pub fn new(mode: FeelMode) -> TriggerFeel {
        let (values, from_start) = match mode {
            FeelMode::Normal => ([0, 255, 0, 0], false),
            FeelMode::Racing => ([10, 30, 0, 0], false),
            FeelMode::MachineGun => ([30, 50, 50, 17], true),
            FeelMode::Sniper => ([50, 60, 60, 0], true),
            FeelMode::Lock => ([80, 0, 0, 0], false),
            FeelMode::Vibration => ([50, 10, 1, 128], false),
        };
        TriggerFeel { mode, values, from_start }
    }

    /// This mode's settings, in the order they are shown.
    pub fn params(&self) -> &'static [Param] {
        match self.mode {
            FeelMode::Normal => &[Param::From, Param::To],
            FeelMode::Racing => &[Param::Start, Param::Resistance],
            FeelMode::MachineGun => &[Param::Start, Param::Pressure, Param::Strength, Param::Frequency],
            FeelMode::Sniper => &[Param::Start, Param::Travel, Param::Resistance],
            FeelMode::Lock => &[Param::Start],
            FeelMode::Vibration => &[Param::Intensity, Param::Ignore, Param::Stroke, Param::Frequency],
        }
    }

    pub fn get(&self, param: Param) -> u8 {
        self.params().iter().position(|&p| p == param).map_or(0, |i| self.values[i])
    }

    pub fn set(&mut self, param: Param, value: u8) {
        let range = param.range(self.mode);
        if let Some(i) = self.params().iter().position(|&p| p == param) {
            self.values[i] = value.clamp(*range.start(), *range.end());
        }
    }

    /// Does the mode take "only from the resistance point on"?
    pub fn has_from_start(&self) -> bool {
        matches!(self.mode, FeelMode::MachineGun | FeelMode::Sniper)
    }

    pub fn area(hand: Hand) -> Range<usize> {
        let at = ADAPTIVE + 20 * hand as usize;
        at..at + 20
    }

    pub fn read(block: &[u8], hand: Hand) -> TriggerFeel {
        let a = &block[Self::area(hand)];
        let mode = FeelMode::ALL.into_iter().find(|&m| m as u8 == a[0]).unwrap_or(FeelMode::Normal);
        let p = &a[PARAMS..];
        let values = match mode {
            // [link, filter, intensity, travel, pressure, strength, frequency, _]
            FeelMode::Vibration => [a[BIND + 2], a[BIND + 1], a[BIND + 3], a[BIND + 6]],
            FeelMode::Lock => [p[0], 0, 0, 0],
            // Factory profiles that were never touched have 0 and 0: the full travel.
            FeelMode::Normal if p[1] <= p[0] => [0, 255, 0, 0],
            FeelMode::Normal | FeelMode::Racing => [p[0], p[1], 0, 0],
            FeelMode::Sniper => [p[0], p[1], p[2], 0],
            FeelMode::MachineGun => [p[0], p[1], p[2], p[3]],
        };
        let mut feel = TriggerFeel { mode, values, from_start: false };
        feel.from_start = feel.has_from_start() && p[4] == 1;
        feel
    }

    /// Writes the mode and its parameters; the link to the grip only changes in vibration mode, and the
    /// bytes we don't know stay as they were.
    pub fn write(&self, block: &mut [u8], hand: Hand) {
        let a = &mut block[Self::area(hand)];
        let [v0, v1, v2, v3] = self.values;
        let from_start = self.from_start as u8;
        a[0] = self.mode as u8;
        a[BIND] = if self.mode == FeelMode::Vibration { 2 } else { 0 };
        let params = match self.mode {
            FeelMode::Normal | FeelMode::Racing => [v0, v1, 0, 0, 0],
            FeelMode::MachineGun => [v0, v1, v2, v3, from_start],
            FeelMode::Sniper => [v0, v1, v2, 0, from_start],
            FeelMode::Lock => [v0, 255, 1, 0, 0],
            FeelMode::Vibration => {
                a[BIND + 1..BIND + 8].copy_from_slice(&[v1, v0, v2, 1, 1, v3, 0]);
                [v2, v3, 1, 90, 0]
            }
        };
        a[PARAMS..PARAMS + 5].copy_from_slice(&params);
    }

    /// The command that puts this effect on the trigger now, without storing it. Needed after
    /// reading or saving a profile.
    pub fn command(&self, hand: Hand) -> Packet {
        let side = match hand {
            Hand::Left => Side::Left,
            Hand::Right => Side::Right,
        };
        let [v0, v1, v2, v3] = self.values;
        let match_stroke = self.from_start;
        let mode = match self.mode {
            FeelMode::Normal => TriggerMode::Off,
            FeelMode::Racing => TriggerMode::Race { stroke: v0, resistance: v1, match_stroke },
            FeelMode::MachineGun => TriggerMode::Sniper { stroke: v0, pressure: v1, strength: v2, frequency: v3, match_stroke },
            FeelMode::Sniper => TriggerMode::Recoil { stroke: v0, recoil_stroke: v1, strength: v2, match_stroke },
            FeelMode::Lock => TriggerMode::Lock { stroke: v0, strength: 255, match_stroke: true },
            FeelMode::Vibration => return trigger_with_grip(side, v1, v0, v2, v3),
        };
        force_trigger(mode, side, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_round_trips() {
        for mode in FeelMode::ALL {
            for hand in [Hand::Left, Hand::Right] {
                let mut block = vec![0xAAu8; 840];
                let feel = TriggerFeel::new(mode);
                feel.write(&mut block, hand);
                assert_eq!(TriggerFeel::read(&block, hand), feel);
                let area = TriggerFeel::area(hand);
                assert!((0..840).filter(|i| !area.contains(i)).all(|i| block[i] == 0xAA));
            }
        }
    }

    #[test]
    fn reads_the_factory_profile() {
        // The Apex 5's factory profile, 185-204.
        let mut block = vec![0u8; 840];
        block[185..205].copy_from_slice(&[0, 0, 10, 10, 100, 1, 255, 70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(TriggerFeel::read(&block, Hand::Left), TriggerFeel::new(FeelMode::Normal), "0 e 0 = inteiro");
        block[196] = 255;
        assert_eq!(TriggerFeel::read(&block, Hand::Left), TriggerFeel::new(FeelMode::Normal));
    }

    #[test]
    fn same_bytes_as_the_original() {
        let mut block = vec![0u8; 840];
        let mut feel = TriggerFeel::new(FeelMode::Vibration);
        feel.set(Param::Intensity, 250); // the maximum is 200
        feel.write(&mut block, Hand::Right);
        assert_eq!(&block[205..220], &[5, 2, 10, 200, 1, 1, 1, 128, 0, 0, 1, 128, 1, 90, 0]);
        assert_eq!(&feel.command(Hand::Right).bytes[1..13], &[0x5A, 0xA5, 0x52, 11, 2, 2, 10, 200, 1, 1, 1, 128]);
        let racing = TriggerFeel::new(FeelMode::Racing).command(Hand::Left);
        assert_eq!(&racing.bytes[1..11], &[0x5A, 0xA5, 0x51, 10, 0, 1, 1, 10, 30, 0]);
    }
}
