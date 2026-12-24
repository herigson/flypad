//! Gyro in the profile: using the controller's motion as one of the sticks.
//!
//! 8 bytes: `[target, button, activation, compensation, sensitivity,
//! sensitivity, use, second button]`.
//!
//! - Space Station stores the same sensitivity in both bytes and reads the larger one. From the factory they
//!   differ (25 and 20): here they only change if the sensitivity does.
//! - The use follows the target: left stick = racing, right stick = FPS.
//! - The second button only counts with the "hold" activation; from the factory the byte is 0, meaning nothing.
//! - The "compensation" isn't a dead zone, it is the
//!   opposite: it gets past the game's dead zone.
//!
//! The response curve (bytes 830–835) exists in the format, but Space Station doesn't show it.

use super::Hand;

pub const AREA: std::ops::Range<usize> = 137..145;
/// Sensitivity and compensation go from 0 to this value.
pub const MAX: u8 = 100;

const NO_KEY: u8 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Off,
    Stick(Hand),
    /// What moves the mouse is Space Station, on the PC; the controller only stores the choice.
    Mouse,
    Unknown(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    /// One press turns it on, another turns it off.
    Toggle,
    /// Only while the button is held.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gyro {
    pub target: Target,
    pub activation: Activation,
    /// The button that turns it on ([`super::keys`]).
    pub key: Option<u8>,
    /// Another button that turns it on; only with [`Activation::Hold`].
    pub second_key: Option<u8>,
    pub sensitivity: u8,
    pub compensation: u8,
}

impl Target {
    fn from_byte(b: u8) -> Target {
        match b {
            0 => Target::Off,
            1 => Target::Stick(Hand::Left),
            2 => Target::Stick(Hand::Right),
            3 => Target::Mouse,
            other => Target::Unknown(other),
        }
    }

    fn byte(self) -> u8 {
        match self {
            Target::Off => 0,
            Target::Stick(Hand::Left) => 1,
            Target::Stick(Hand::Right) => 2,
            Target::Mouse => 3,
            Target::Unknown(other) => other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Target::Off => "off",
            Target::Stick(Hand::Left) => "left stick",
            Target::Stick(Hand::Right) => "right stick",
            Target::Mouse => "mouse",
            Target::Unknown(_) => "?",
        }
    }
}

impl Gyro {
    pub fn read(block: &[u8]) -> Gyro {
        let b = &block[AREA];
        let key = |id: u8| Some(id).filter(|&k| k != NO_KEY);
        let activation = if b[2] == 1 { Activation::Hold } else { Activation::Toggle };
        Gyro {
            target: Target::from_byte(b[0]),
            activation,
            key: key(b[1]),
            second_key: key(b[7]).filter(|_| activation == Activation::Hold),
            sensitivity: b[4].max(b[5]),
            compensation: b[3],
        }
    }

    pub fn write(&self, block: &mut [u8]) {
        let sensitivity_changed = Gyro::read(block).sensitivity != self.sensitivity;
        let b = &mut block[AREA];
        b[0] = self.target.byte();
        b[1] = self.key.unwrap_or(NO_KEY);
        b[2] = (self.activation == Activation::Hold) as u8;
        b[3] = self.compensation;
        if sensitivity_changed {
            b[4..6].fill(self.sensitivity);
        }
        if let Target::Stick(hand) = self.target {
            b[6] = (hand == Hand::Left) as u8;
        }
        if self.activation == Activation::Hold {
            b[7] = self.second_key.unwrap_or(NO_KEY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::factory;

    #[test]
    fn reads_the_factory_profile() {
        let gyro = Gyro::read(&factory::block(0));
        let expected = Gyro {
            target: Target::Off,
            activation: Activation::Toggle,
            key: Some(12),
            second_key: None,
            sensitivity: 25,
            compensation: 4,
        };
        assert_eq!(gyro, expected);
    }

    #[test]
    fn writes_only_what_changed() {
        let mut block = factory::block(0);
        let original = block.clone();
        let mut gyro = Gyro::read(&block);
        gyro.write(&mut block);
        assert_eq!(block, original);

        gyro.target = Target::Stick(Hand::Left);
        gyro.write(&mut block);
        assert_eq!(block[AREA], [1, 12, 0, 4, 25, 20, 1, 0]);

        gyro.target = Target::Stick(Hand::Right);
        gyro.activation = Activation::Hold;
        gyro.sensitivity = 60;
        gyro.write(&mut block);
        // No second button: the factory 0 would mean "up".
        assert_eq!(block[AREA], [2, 12, 1, 4, 60, 60, 0, 255]);
        assert_eq!(Gyro::read(&block), gyro);

        gyro.second_key = Some(18);
        gyro.write(&mut block);
        assert_eq!(Gyro::read(&block).second_key, Some(18));
    }
}
