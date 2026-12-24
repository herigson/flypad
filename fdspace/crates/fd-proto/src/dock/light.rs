//! The dock's light as it is chosen: an effect and only the settings it uses (docs/08-dock.md).
//!
//! The ranges and starting values are the ones Space Station offers. It doesn't offer the solid
//! effect ([`Effect::Solid`]), but the dock takes it.

use super::{frames, LedConfig, Rgb};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Off,
    Solid,
    /// The factory animation, stored in the dock itself.
    Factory,
    /// Frame by frame. The dock doesn't return the frames: we can tell it is in use, not edit it.
    Custom,
    DiagonalFlow,
    Breath,
    /// One color at a time, changing slowly.
    Gradient,
    WaveGradient,
    Rainbow,
    Pulse,
    Unknown(u8),
}

/// What an effect lets you adjust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controls {
    pub brightness: bool,
    pub colors: usize,
    /// Starting value and range, in the dock's steps: smaller = faster.
    pub period: Option<(u8, RangeInclusive<u8>)>,
    pub direction: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Right,
    Left,
    Down,
    Up,
}

pub const BRIGHTNESS: RangeInclusive<u8> = 1..=100;
const START_BRIGHTNESS: u8 = 50;
/// Period stored for the effects that don't use it.
const NO_PERIOD: u8 = 3;
const ONE_COLOR: [Rgb; 2] = [Rgb(0, 116, 255), Rgb(22, 230, 249)];
const TWO_COLORS: [Rgb; 2] = [Rgb(195, 32, 230), Rgb(22, 230, 249)];

impl Effect {
    /// The ones that can be chosen, in the order of the list.
    pub const CHOICES: [Effect; 9] = [
        Effect::Off,
        Effect::Solid,
        Effect::Breath,
        Effect::Pulse,
        Effect::Gradient,
        Effect::Rainbow,
        Effect::WaveGradient,
        Effect::DiagonalFlow,
        Effect::Factory,
    ];

    fn from_byte(mode: u8) -> Effect {
        match mode {
            0 => Effect::Off,
            1 => Effect::Solid,
            2 => Effect::Factory,
            3 => Effect::Custom,
            4 => Effect::DiagonalFlow,
            5 => Effect::Breath,
            6 => Effect::Gradient,
            7 => Effect::WaveGradient,
            8 => Effect::Rainbow,
            9 => Effect::Pulse,
            other => Effect::Unknown(other),
        }
    }

    fn byte(self) -> u8 {
        match self {
            Effect::Off => 0,
            Effect::Solid => 1,
            Effect::Factory => 2,
            Effect::Custom => 3,
            Effect::DiagonalFlow => 4,
            Effect::Breath => 5,
            Effect::Gradient => 6,
            Effect::WaveGradient => 7,
            Effect::Rainbow => 8,
            Effect::Pulse => 9,
            Effect::Unknown(other) => other,
        }
    }

    pub fn controls(self) -> Controls {
        let (colors, period, direction) = match self {
            Effect::Off | Effect::Factory | Effect::Custom | Effect::Unknown(_) => {
                return Controls { brightness: false, colors: 0, period: None, direction: false };
            }
            Effect::Solid => (1, None, false),
            Effect::Breath => (1, Some((3, 1..=5)), false),
            Effect::Pulse => (1, Some((2, 1..=5)), false),
            Effect::DiagonalFlow => (2, Some((2, 1..=5)), false),
            Effect::Gradient => (0, Some((5, 1..=10)), false),
            Effect::WaveGradient => (2, Some((2, 1..=5)), true),
            Effect::Rainbow => (0, Some((2, 1..=5)), true),
        };
        Controls { brightness: true, colors, period, direction }
    }
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Right, Direction::Left, Direction::Down, Direction::Up];

    fn from_byte(b: u8) -> Direction {
        match b {
            2 => Direction::Left,
            3 => Direction::Down,
            4 => Direction::Up,
            _ => Direction::Right,
        }
    }

    fn byte(self) -> u8 {
        self as u8 + 1
    }
}

/// Also keeps what the current effect doesn't use, so that trying another one doesn't lose the colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Light {
    pub effect: Effect,
    pub brightness: u8,
    pub period: u8,
    pub direction: Direction,
    pub colors: [Rgb; 2],
}

impl Light {
    pub fn read(c: &LedConfig) -> Light {
        let effect = Effect::from_byte(c.mode);
        let controls = effect.controls();
        let start = if controls.colors == 2 { TWO_COLORS } else { ONE_COLOR };
        let color = |i: usize| c.colors.get(i).copied().unwrap_or(start[i]);
        Light {
            effect,
            brightness: if controls.brightness { c.brightness.clamp(*BRIGHTNESS.start(), *BRIGHTNESS.end()) } else { START_BRIGHTNESS },
            period: controls.period.map_or(NO_PERIOD, |(_, range)| c.period.clamp(*range.start(), *range.end())),
            direction: Direction::from_byte(c.direction),
            colors: [color(0), color(1)],
        }
    }

    /// What is stored: the settings and the frames, which are what the dock shows.
    pub fn to_config(&self) -> LedConfig {
        LedConfig { frames: frames::render(self), ..self.settings() }
    }

    /// Only what the effect uses. That is also what the dock returns: it doesn't return the frames.
    fn settings(&self) -> LedConfig {
        let controls = self.effect.controls();
        LedConfig {
            mode: self.effect.byte(),
            brightness: if controls.brightness { self.brightness } else { START_BRIGHTNESS },
            period: if controls.period.is_some() { self.period } else { NO_PERIOD },
            direction: if controls.direction { self.direction.byte() } else { 0 },
            colors: self.colors[..controls.colors].to_vec(),
            frames: Vec::new(),
        }
    }

    /// Does the light look the same?
    pub fn same(&self, other: &Light) -> bool {
        self.settings() == other.settings()
    }

    /// Changes the effect, with its starting speed. The colors and the brightness stay.
    pub fn set_effect(&mut self, effect: Effect) {
        if self.effect != effect {
            self.effect = effect;
            self.period = effect.controls().period.map_or(NO_PERIOD, |(start, _)| start);
        }
    }

    /// The period as a speed: 1 = the slowest. `None` = the effect doesn't move.
    pub fn speed(&self) -> Option<(u8, RangeInclusive<u8>)> {
        let (_, range) = self.effect.controls().period?;
        Some((*range.end() + *range.start() - self.period, range))
    }

    pub fn set_speed(&mut self, speed: u8) {
        if let Some((_, range)) = self.effect.controls().period {
            self.period = *range.end() + *range.start() - speed.clamp(*range.start(), *range.end());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read from a real dock: breathing, with a second color the effect doesn't use.
    fn breath() -> LedConfig {
        LedConfig { mode: 5, brightness: 50, period: 3, direction: 1, colors: vec![Rgb(0x5F, 0x83, 0xFF), Rgb(0x16, 0xC7, 0x84)], frames: vec![] }
    }

    #[test]
    fn writes_only_what_the_effect_uses() {
        let light = Light::read(&breath());
        let expected = LedConfig { mode: 5, brightness: 50, period: 3, direction: 0, colors: vec![Rgb(0x5F, 0x83, 0xFF)], frames: vec![] };
        assert_eq!(light.settings(), expected);
        assert!(Light::read(&expected).same(&light));
    }

    #[test]
    fn trying_other_effects_keeps_the_colors() {
        let saved = Light::read(&breath());
        let mut light = saved.clone();
        light.set_effect(Effect::Off);
        assert_eq!(light.settings(), LedConfig { mode: 0, brightness: 50, period: 3, direction: 0, colors: vec![], frames: vec![] });
        light.set_effect(Effect::WaveGradient);
        assert_eq!((light.period, light.settings().colors.len(), light.settings().direction), (2, 2, 1));
        light.set_effect(Effect::Breath);
        assert!(light.same(&saved));
    }

    #[test]
    fn faster_is_a_shorter_period() {
        let mut light = Light::read(&breath());
        light.set_effect(Effect::Gradient);
        assert_eq!(light.speed(), Some((6, 1..=10)));
        light.set_speed(10);
        assert_eq!(light.period, 1);
        light.set_effect(Effect::Solid);
        assert_eq!(light.speed(), None);
    }

    #[test]
    fn every_effect_survives_a_round_trip() {
        for mode in 0..=12 {
            assert_eq!(Effect::from_byte(mode).byte(), mode);
        }
        for direction in Direction::ALL {
            assert_eq!(Direction::from_byte(direction.byte()), direction);
        }
    }
}
