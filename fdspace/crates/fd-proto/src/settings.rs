//! Device settings (outside the profiles): command 0x03.
//!
//! Reply (without the report ID): `[5A][A5][03][len][?][available][on][avail./screen][on/screen]
//! [sleep][rate][precision][sensitivity]`. In "available" and "on", bit by bit:
//! 0 quick profile switch, 1 Home as Xbox, 2 gyro debounce, 3 mapping
//! switch, 4 stick debounce, 5 auto calibration, 6 rebound, 7 status bar.
//! In byte 7: bit 0 = screen animation available, bit 1 = audio available; in byte 8, the
//! same bits say whether they are on.

use crate::frame::{Ack, Packet};

pub const READ_SETTINGS: u8 = 0x03;

pub fn read_settings() -> Packet {
    Packet::framed(READ_SETTINGS, &[])
}

/// Changes an on/off setting: `[setting, 0 or 1]`. The
/// ack repeats the setting in `d[5]`.
pub const WRITE_FEATURE: u8 = 0x13;

/// The on/off settings we know how to change, with each one's number in the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// Switching profiles on the controller with Fn + A/B/X/Y.
    QuickSwitch = 1,
    /// Status bar always visible on the screen.
    StatusBar = 8,
    /// Stored picture or animation, on the screen.
    ScreenAnimation = 9,
}

impl Toggle {
    pub fn read(self, settings: &DeviceSettings) -> Feature {
        match self {
            Toggle::QuickSwitch => settings.quick_switch,
            Toggle::StatusBar => settings.status_bar_always_on,
            Toggle::ScreenAnimation => settings.screen_animation,
        }
    }
}

pub fn write_feature(feature: Toggle, on: bool) -> Packet {
    Packet::framed(WRITE_FEATURE, &[feature as u8, on as u8])
}

/// An on/off feature: whether the device has it and whether it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feature {
    pub available: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSettings {
    pub quick_switch: Feature,
    pub xbox_home: Feature,
    pub motion_debounce: Feature,
    pub mapping_switch: Feature,
    pub stick_debounce: Feature,
    pub auto_calibration: Feature,
    pub rebound: Feature,
    pub status_bar_always_on: Feature,
    /// Shows the stored picture or animation: on = it appears
    /// (seen on the device).
    pub screen_animation: Feature,
    pub audio: Feature,
    /// Minutes until it sleeps; 0 = never. Space Station offers 1, 5, 15, 60 and 180.
    pub sleep_time: u8,
    /// Raw value of the rate (1 = 1000 Hz, 2 = 500, 4 = 250, 8 = 125).
    /// 0 = the device doesn't let you change it, so the option is hidden (the Apex 5 sends 0).
    /// Precision and sensitivity follow the same rule (0 = hidden).
    pub report_rate: u8,
    /// 1 = 8 bits, 2 = 10 bits, ... ([`precision_name`])
    pub precision: u8,
    /// 14 (highest) to 20 (lowest), 17 = medium.
    pub sensitivity: u8,
}

pub fn parse_settings(ack: &Ack) -> Option<DeviceSettings> {
    let d = ack.data;
    if d.len() < 13 || d[2] != READ_SETTINGS {
        return None;
    }
    let bit = |byte: u8, n: u8| byte >> n & 1 == 1;
    let feature = |n: u8| Feature { available: bit(d[5], n), enabled: bit(d[6], n) };
    Some(DeviceSettings {
        quick_switch: feature(0),
        xbox_home: feature(1),
        motion_debounce: feature(2),
        mapping_switch: feature(3),
        stick_debounce: feature(4),
        auto_calibration: feature(5),
        rebound: feature(6),
        status_bar_always_on: feature(7),
        screen_animation: Feature { available: bit(d[7], 0), enabled: bit(d[8], 0) },
        audio: Feature { available: bit(d[7], 1), enabled: bit(d[8], 1) },
        sleep_time: d[9],
        report_rate: d[10],
        precision: d[11],
        sensitivity: d[12],
    })
}

/// Time to sleep as text: "15 min", "3 h", "never".
pub fn sleep_name(minutes: u8) -> String {
    match minutes {
        0 => "never".into(),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{m} min"),
    }
}

/// Report rate in Hz, if the value is known.
pub fn report_rate_hz(raw: u8) -> Option<u16> {
    match raw {
        1 => Some(1000),
        2 => Some(500),
        4 => Some(250),
        8 => Some(125),
        _ => None,
    }
}

pub fn precision_name(raw: u8) -> &'static str {
    match raw {
        1 => "8 bits",
        2 => "10 bits",
        3 => "12 bits",
        4 => "9 bits",
        5 => "11 bits",
        6 => "14 bits",
        7 => "16 bits",
        _ => "?",
    }
}

pub fn sensitivity_name(raw: u8) -> &'static str {
    match raw {
        14 => "highest",
        15 => "high",
        16 => "medium-high",
        17 => "medium",
        18 => "medium-low",
        19 => "low",
        20 => "lowest",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_and_values() {
        let d = [0x5A, 0xA5, 0x03, 0x0B, 0, 0b1111_0011, 0b0011_0001, 0b11, 0b10, 5, 1, 2, 17];
        let s = parse_settings(&Ack { data: &d }).unwrap();
        assert_eq!(s.quick_switch, Feature { available: true, enabled: true });
        assert_eq!(s.xbox_home, Feature { available: true, enabled: false });
        assert_eq!(s.motion_debounce, Feature { available: false, enabled: false });
        assert_eq!(s.auto_calibration, Feature { available: true, enabled: true });
        assert_eq!(s.audio, Feature { available: true, enabled: true });
        assert_eq!(s.screen_animation, Feature { available: true, enabled: false });
        assert_eq!((report_rate_hz(s.report_rate), precision_name(s.precision), sensitivity_name(s.sensitivity)), (Some(1000), "10 bits", "medium"));
    }
}
