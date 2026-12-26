//! Raw input packet (`5A A5 EF ...`), sent at ~250-300 Hz after
//! `controller::enable_raw_data(_, Some(true), ..)`.
//! Mapped on the hardware (Apex 5, firmware 7.0.4.5), see `docs/03-hid-protocol.md`.

use crate::profile::keys::KeyMapping;

pub const CMD_RAW_INPUT: u8 = 0xEF;

/// Button bits (a `u32` made of `d[11] | d[12]<<8 | d[13]<<16 | d[14]<<24`).
pub mod btn {
    pub const UP: u32 = 1 << 0;
    pub const RIGHT: u32 = 1 << 1;
    pub const DOWN: u32 = 1 << 2;
    pub const LEFT: u32 = 1 << 3;
    pub const A: u32 = 1 << 4;
    pub const B: u32 = 1 << 5;
    pub const SELECT: u32 = 1 << 6;
    pub const X: u32 = 1 << 7;
    pub const Y: u32 = 1 << 8;
    pub const START: u32 = 1 << 9;
    pub const LB: u32 = 1 << 10;
    pub const RB: u32 = 1 << 11;
    pub const LT_DIGITAL: u32 = 1 << 12;
    pub const RT_DIGITAL: u32 = 1 << 13;
    pub const L3: u32 = 1 << 14;
    pub const R3: u32 = 1 << 15;
    // Extra buttons (the Apex 5 has M1..M6). Sides confirmed on the controller with `fdctl watch`.
    pub const REAR_RIGHT: u32 = 1 << (16 + 2);
    pub const REAR_LEFT: u32 = 1 << (16 + 3);
    /// The top ones, next to LT/RT.
    pub const TOP_RIGHT: u32 = 1 << (16 + 7);
    pub const TOP_LEFT: u32 = 1 << (16 + 6);
    /// Not seen yet; Space Station sends them to R3/L3 in its DualSense mode.
    pub const EXTRA_10: u32 = 1 << (16 + 4);
    pub const EXTRA_20: u32 = 1 << (16 + 5);
    /// Not seen yet; Space Station sends it to the touchpad click in its DualSense mode.
    pub const TOUCHPAD: u32 = 1 << 24;
    pub const HOME: u32 = 1 << (24 + 3);

    pub const NAMES: [(u32, &str); 24] = [
        (UP, "Up"), (DOWN, "Down"), (LEFT, "Left"), (RIGHT, "Right"),
        (A, "A"), (B, "B"), (X, "X"), (Y, "Y"),
        (LB, "LB"), (RB, "RB"), (LT_DIGITAL, "LT"), (RT_DIGITAL, "RT"),
        (L3, "L3"), (R3, "R3"), (SELECT, "Select"), (START, "Start"), (HOME, "Home"),
        (REAR_LEFT, "RearLeft"), (REAR_RIGHT, "RearRight"), (TOP_LEFT, "TopLeft"), (TOP_RIGHT, "TopRight"),
        (EXTRA_10, "Extra10"), (EXTRA_20, "Extra20"), (TOUCHPAD, "Touchpad"),
    ];
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RawInput {
    /// Sticks, i16 centered on 0 (full range ±32767). Positive Y = up.
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
    pub buttons: u32,
    /// Analog triggers, 0-255.
    pub lt: u8,
    pub rt: u8,
    /// Gyro: `[0]` pitch (+ pointing up), `[1]` roll (+ leaning right), `[2]` yaw (+ turning left). ~±8192 at most.
    pub gyro: [i16; 3],
    /// Accelerometer, 4096 ≈ 1 g: `[0]` + leaning left, `[1]` + pointing up, `[2]` + resting on a table.
    pub accel: [i16; 3],
}

impl RawInput {
    /// `data` without the report ID, starting at `5A A5 EF`.
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < 29 || data[0] != 0x5A || data[1] != 0xA5 || data[2] != CMD_RAW_INPUT {
            return None;
        }
        let i16_at = |i: usize| i16::from_le_bytes([data[i], data[i + 1]]);
        Some(RawInput {
            lx: i16_at(3),
            ly: i16_at(5),
            rx: i16_at(7),
            ry: i16_at(9),
            buttons: u32::from_le_bytes([data[11], data[12], data[13], data[14]]),
            lt: data[15],
            rt: data[16],
            gyro: [i16_at(17), i16_at(19), i16_at(21)],
            accel: [i16_at(23), i16_at(25), i16_at(27)],
        })
    }

    pub fn pressed(&self) -> Vec<&'static str> {
        btn::NAMES.iter().filter(|(b, _)| self.buttons & b != 0).map(|(_, n)| *n).collect()
    }

    /// Bits that are on and have no name yet (to find new buttons).
    pub fn unknown_bits(&self) -> u32 {
        let known = btn::NAMES.iter().fold(0, |a, (b, _)| a | b);
        self.buttons & !known
    }
}

/// Applies the profile's remapping to the raw packet. The controller only does that in Xbox mode; in raw
/// mode it sends the physical buttons (seen in a game: M1 → RB didn't arrive).
///
/// A button's position in the profile's table is the same as its bit in `buttons`.
/// Two buttons sent to the same one add up. LT/RT as a target get the full travel (or the
/// analog value, if the source is the other trigger). Turbo and macros depend on time: they run
/// in [`crate::remap::Remapper`]. Keyboard keys do nothing.
pub fn apply_profile(raw: &RawInput, keys: &[KeyMapping]) -> RawInput {
    if keys.is_empty() {
        return *raw;
    }
    const LT: u8 = 12;
    const RT: u8 = 13;
    /// Paddles (M3/M4): with nothing set in the profile they do nothing, as in Xbox mode. (Space Station
    /// sends them to R3/L3 in its DualSense mode, and `to_ds5` does the same when there is no profile.)
    const PADDLES: u32 = btn::EXTRA_10 | btn::EXTRA_20;

    let mapped = ((1u64 << keys.len().min(32)) - 1) as u32;
    // Bits outside the table go straight through.
    let mut out = RawInput { buttons: raw.buttons & !mapped, lt: 0, rt: 0, ..*raw };
    for (key, mapping) in keys.iter().enumerate().take(32) {
        let key = key as u8;
        let pressed = raw.buttons >> key & 1 == 1;
        let travel = match key {
            LT => raw.lt,
            RT => raw.rt,
            _ if pressed => 0xFF,
            _ => 0,
        };
        let target = match *mapping {
            KeyMapping::Same if PADDLES >> key & 1 == 1 => continue,
            KeyMapping::Same => key,
            KeyMapping::Key(to) if to < 32 => to,
            _ => continue,
        };
        if pressed {
            out.buttons |= 1 << target;
        }
        match target {
            LT => out.lt = out.lt.max(travel),
            RT => out.rt = out.rt.max(travel),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real capture: RT pressed (bit + analog 0xEA), controller in hand.
    #[test]
    fn parse_real_rt() {
        let d = [
            0x5A, 0xA5, 0xEF, 0xF8, 0xFF, 0xDC, 0xFF, 0x2C, 0x00, 0x04, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0xEA,
            0x5C, 0x00, 0x06, 0x00, 0x03, 0x00, 0x91, 0xFE, 0x72, 0x09, 0xD7, 0x0E, 0x00, 0x00,
        ];
        let r = RawInput::parse(&d).unwrap();
        assert_eq!((r.lx, r.ly, r.rx, r.ry), (-8, -36, 44, 4));
        assert_eq!(r.pressed(), vec!["RT"]);
        assert_eq!((r.lt, r.rt), (0, 0xEA));
        assert_eq!(r.gyro, [92, 6, 3]);
        assert_eq!(r.accel, [-367, 2418, 3799]);
        assert_eq!(r.unknown_bits(), 0);
    }

    #[test]
    fn button_bytes() {
        let mut d = [0u8; 31];
        d[..3].copy_from_slice(&[0x5A, 0xA5, 0xEF]);
        d[11] = 0x80; // X
        d[12] = 0x01; // Y
        d[14] = 0x08; // Home
        let r = RawInput::parse(&d).unwrap();
        assert_eq!(r.pressed(), vec!["X", "Y", "Home"]);
    }

    fn keys(changes: &[(usize, KeyMapping)]) -> Vec<KeyMapping> {
        let mut keys = vec![KeyMapping::Same; 32];
        for &(key, mapping) in changes {
            keys[key] = mapping;
        }
        keys
    }

    #[test]
    fn profile_moves_buttons() {
        // A real profile: M1 → RB, M2 → LB, L3 → LB.
        let keys = keys(&[(18, KeyMapping::Key(11)), (19, KeyMapping::Key(10)), (14, KeyMapping::Key(10))]);
        let press = |buttons| apply_profile(&RawInput { buttons, ..Default::default() }, &keys).buttons;
        assert_eq!(press(btn::REAR_RIGHT), btn::RB);
        assert_eq!(press(btn::REAR_LEFT), btn::LB);
        assert_eq!(press(btn::L3), btn::LB, "the original L3 stops acting");
        assert_eq!(press(btn::LB), btn::LB);
        assert_eq!(press(btn::A | btn::UP | btn::HOME), btn::A | btn::UP | btn::HOME);
        assert_eq!(press(btn::EXTRA_10), 0, "a paddle without a function doesn't become R3");
        assert_eq!(press(btn::TOP_LEFT), btn::TOP_LEFT, "still available to fdd's ExtraMapping");
    }

    #[test]
    fn profile_moves_triggers() {
        let raw = RawInput { buttons: btn::LT_DIGITAL, lt: 90, rt: 7, ..Default::default() };
        let same = apply_profile(&raw, &keys(&[]));
        assert_eq!(same, raw, "no remapping, nothing changes");
        assert_eq!(apply_profile(&raw, &[]), raw, "no profile, nothing changes");
        let to_rt = apply_profile(&raw, &keys(&[(12, KeyMapping::Key(13))]));
        assert_eq!((to_rt.lt, to_rt.rt, to_rt.buttons), (0, 90, btn::RT_DIGITAL));
        let to_a = apply_profile(&raw, &keys(&[(12, KeyMapping::Key(4))]));
        assert_eq!((to_a.lt, to_a.buttons), (0, btn::A));
        let a = RawInput { buttons: btn::A, ..Default::default() };
        assert_eq!(apply_profile(&a, &keys(&[(4, KeyMapping::Key(12))])).lt, 0xFF);
        assert_eq!(apply_profile(&a, &keys(&[(4, KeyMapping::Macro)])).buttons, 0);
    }
}
