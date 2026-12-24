//! Profiles stored in the controller (4 on the Apex 5): reading and interpreting them.
//!
//! Commands 0xA1 (versions and active profile) and 0xA3 (contents). The format is in
//! `docs/12-profile-format.md`.
//! Inventory of the options: `docs/11-settings-inventory.md`.
//!
//! The profile arrives as a binary block (~840 bytes), in packets of 20 bytes. Map of the block:
//!
//! | Bytes | Contents |
//! |---|---|
//! | 0–1 | protocol version (LE; Apex 5 = 0x0301) |
//! | 2 | number of packets according to the format (77); not the count when reading |
//! | 3–12 | old LED area (10 bytes, kept as is) |
//! | 13–108 | buttons: 32 × `[target, activation, frequency]` ([`keys`]) |
//! | 109–122 | sticks: 2 × 7 ([`sticks`]) |
//! | 123–136 | trigger travel: 2 × 7 ([`triggers`]) |
//! | 137–144 | gyro ([`gyro`]) |
//! | 145–153 | grip vibration ([`grip`]) |
//! | 154–182 | trigger vibration |
//! | 183–184 | wheel, which the Apex 5 doesn't have (kept as is) |
//! | 185–224 | adaptive triggers: 2 × 20 |
//! | 225–226 | data version (LE) |
//! | 230–767 | macros ([`macros`]) |
//! | 770–789 | name, UTF-16LE (up to 10 characters) |
//! | 790–813 | extra (≥ 0x0301): sticks, 2 × 12 |
//! | 820–824 | extra: macro intervals (× 10 ms) |
//! | 830–835 | extra: gyro smoothing |
//! | 840–1219 | the light ([`light`]), which the controller sends and receives separately |
//!
//! The raw block is kept in [`Profile::raw`]: writing only changes the bytes
//! that are different, and only the packets that changed are sent.

pub mod directions;
pub mod factory;
pub mod feel;
pub mod grip;
pub mod gyro;
pub mod keys;
pub mod light;
pub mod macros;
pub mod recorder;
pub mod response;
pub mod sticks;
pub mod triggers;
pub mod write;

use crate::frame::{Ack, Packet};

/// Commands that read profiles.
pub mod cmd {
    /// Active profile + version (a random id) of each of the 4 profiles.
    pub const READ_SLOTS: u8 = 0xA1;
    /// A whole profile, in several packets.
    pub const READ_PROFILE: u8 = 0xA3;
}

/// Bytes of the profile in each packet.
pub const PACKET_DATA: usize = 20;
/// One of the two sticks, triggers or grips. The value is its position in the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Left = 0,
    Right = 1,
}

impl Hand {
    pub const BOTH: [Hand; 2] = [Hand::Left, Hand::Right];

    pub fn other(self) -> Hand {
        match self {
            Hand::Left => Hand::Right,
            Hand::Right => Hand::Left,
        }
    }
}

/// Profiles the controller stores.
pub const SLOTS: usize = 4;

pub fn read_slots() -> Packet {
    Packet::framed(cmd::READ_SLOTS, &[])
}

/// `slot` from 0 to 3.
pub fn read_profile(slot: u8) -> Packet {
    Packet::framed(cmd::READ_PROFILE, &[slot, PACKET_DATA as u8])
}

/// Reply to 0xA1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slots {
    /// Active profile (0-3).
    pub active: u8,
    /// Profile of the Nintendo Switch mode.
    pub active_ns: u8,
    /// Version of each profile (changes when the profile is saved).
    pub versions: [u16; SLOTS],
}

pub fn parse_slots(ack: &Ack) -> Option<Slots> {
    let d = ack.data;
    // The command has to be checked: Space Station's service may be talking to the
    // controller at the same time, and a 0xA3 packet (byte 5 = profile) must not become "active".
    if d.len() < 15 || d[2] != cmd::READ_SLOTS {
        return None;
    }
    // 0-3 as is, 4-7 = the same profiles with another mark, above 7 → 0.
    let active = match d[5] {
        0..=3 => d[5],
        4..=7 => d[5] - 4,
        _ => 0,
    };
    let version = |i: usize| u16::from_le_bytes([d[6 + 2 * i], d[7 + 2 * i]]);
    Some(Slots { active, active_ns: d[14], versions: [version(0), version(1), version(2), version(3)] })
}

/// Puts together the packets of the reply to 0xA3 (or to 0xA7, the profile's light). Each one (no report ID):
/// `[5A][A5][command][total][index][profile][20 bytes]`. Returns the block once they have all arrived.
/// Packets of another profile (from a read made by another program) are ignored.
#[derive(Debug)]
pub struct ProfileAssembler {
    cmd: u8,
    slot: u8,
    data: Vec<u8>,
    received: Vec<bool>,
}

impl ProfileAssembler {
    /// Assembles the reply to `cmd` for profile `slot` (0-3).
    pub fn new(cmd: u8, slot: u8) -> Self {
        Self { cmd, slot, data: Vec::new(), received: Vec::new() }
    }

    /// Adds a packet; `Some(block)` when the last one arrives.
    pub fn push(&mut self, ack: &Ack) -> Option<Vec<u8>> {
        let d = ack.data;
        if d.len() < 6 + PACKET_DATA || d[2] != self.cmd || d[5] != self.slot {
            return None;
        }
        let (total, index) = (d[3] as usize, d[4] as usize);
        if total == 0 || index >= total {
            return None;
        }
        if self.received.len() != total {
            self.data = vec![0xFF; total * PACKET_DATA];
            self.received = vec![false; total];
        }
        self.data[index * PACKET_DATA..(index + 1) * PACKET_DATA].copy_from_slice(&d[6..6 + PACKET_DATA]);
        self.received[index] = true;
        self.received.iter().all(|&r| r).then(|| std::mem::take(&mut self.data))
    }

    /// Is it the last packet of the sequence? (`total == index + 1`)
    pub fn is_last(ack: &Ack) -> bool {
        ack.data.len() > 4 && ack.data[3] as usize == ack.data[4] as usize + 1
    }
}

/// An interpreted profile.
#[derive(Debug, Clone)]
pub struct Profile {
    pub slot: u8,
    /// Protocol version of the block (Apex 5: 0x0301).
    pub proto: u16,
    pub name: String,
    /// 32 entries; the index is the button (`keys::key_name`).
    pub keys: Vec<keys::KeyMapping>,
    pub left_stick: sticks::Stick,
    pub right_stick: sticks::Stick,
    pub triggers: triggers::Triggers,
    pub gyro: gyro::Gyro,
    pub grip: grip::GripVibration,
    pub macros: Vec<macros::Macro>,
    /// The original block, so that writing only changes what is needed.
    pub raw: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    TooShort(usize),
    UnknownVersion(u16),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ParseError::TooShort(n) => write!(f, "profile too short ({n} bytes)"),
            ParseError::UnknownVersion(v) => write!(f, "unknown profile version 0x{v:04X}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Smallest size of the main area (up to the name).
const MAIN_LEN: usize = 790;

pub fn parse(slot: u8, raw: &[u8]) -> Result<Profile, ParseError> {
    if raw.len() < MAIN_LEN {
        return Err(ParseError::TooShort(raw.len()));
    }
    let proto = u16::from_le_bytes([raw[0], raw[1]]);
    if proto >> 8 != 3 {
        return Err(ParseError::UnknownVersion(proto));
    }
    // Extra area only if the minor version >= 1 and the block is long enough.
    let extra = |range: std::ops::Range<usize>| (proto & 0xF >= 1 && raw.len() >= range.end).then(|| &raw[range]);

    let keys = raw[13..109]
        .chunks_exact(3)
        .enumerate()
        .map(|(i, e)| keys::parse_key(i as u8, [e[0], e[1], e[2]]))
        .collect();
    let stick_extra = extra(790..814);
    let macros = if proto & 0xF < 2 { macros::parse_macros(&raw[230..768], extra(820..825), proto) } else { Vec::new() };

    Ok(Profile {
        slot,
        proto,
        name: utf16_name(&raw[770..790]),
        keys,
        left_stick: sticks::parse_stick(&raw[109..116], stick_extra.map(|e| &e[0..12])),
        right_stick: sticks::parse_stick(&raw[116..123], stick_extra.map(|e| &e[12..24])),
        triggers: triggers::parse_triggers(&raw[123..137], &raw[154..183], &raw[185..225]),
        gyro: gyro::Gyro::read(raw),
        grip: grip::parse_grip(&raw[grip::GRIP]),
        macros,
        raw: raw.to_vec(),
    })
}

/// Name in UTF-16LE, ended by 0x0000 or 0xFFFF.
/// Name in the raw block.
pub fn block_name(block: &[u8]) -> String {
    let at = write::NAME_OFFSET;
    block.get(at..at + 2 * write::NAME_UNITS).map(utf16_name).unwrap_or_default()
}

fn utf16_name(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0 && u != 0xFFFF)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ack(bytes: &[u8]) -> Vec<u8> {
        bytes.to_vec()
    }

    #[test]
    fn slots() {
        // [5A A5 A1 len ?] active=5 (→ 1), versions 0x1234, 1, 2, 3, Switch profile 0
        let d = ack(&[0x5A, 0xA5, 0xA1, 0x0C, 0, 5, 0x34, 0x12, 1, 0, 2, 0, 3, 0, 0]);
        let s = parse_slots(&Ack { data: &d }).unwrap();
        assert_eq!(s, Slots { active: 1, active_ns: 0, versions: [0x1234, 1, 2, 3] });
    }

    #[test]
    fn slots_ignores_other_commands() {
        // 0xA3 packet of profile 4: byte 5 = 3 must not become "active".
        let mut d = vec![0x5A, 0xA5, 0xA3, 42, 0, 3];
        d.extend([0u8; PACKET_DATA]);
        assert!(parse_slots(&Ack { data: &d }).is_none());
    }

    #[test]
    fn assembles_out_of_order() {
        let mut asm = ProfileAssembler::new(cmd::READ_PROFILE, 0);
        let pkt = |index: u8, slot: u8, fill: u8| {
            let mut v = vec![0x5A, 0xA5, 0xA3, 2, index, slot];
            v.extend([fill; PACKET_DATA]);
            v
        };
        let (p1, p0, other) = (pkt(1, 0, 0xBB), pkt(0, 0, 0xAA), pkt(0, 3, 0xCC));
        assert!(asm.push(&Ack { data: &p1 }).is_none());
        assert!(asm.push(&Ack { data: &other }).is_none());
        let block = asm.push(&Ack { data: &p0 }).unwrap();
        assert_eq!((block.len(), block[0], block[20]), (40, 0xAA, 0xBB));
    }

    #[test]
    fn parses_a_minimal_block() {
        let mut raw = vec![0xFFu8; 840];
        raw[0] = 0x01;
        raw[1] = 0x03;
        raw[230] = 0; // no macros
        // name "Tiro" in UTF-16LE
        for (i, u) in "Tiro".encode_utf16().enumerate() {
            raw[770 + 2 * i..772 + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        raw[778..780].copy_from_slice(&[0, 0]);
        // left stick: default curve, center 10, points, end 100
        raw[109..116].copy_from_slice(&[0, 10, 63, 63, 127, 127, 100]);
        // M1 (18) becomes A (4)
        raw[13 + 18 * 3] = 4;
        let p = parse(2, &raw).unwrap();
        assert_eq!((p.slot, p.proto, p.name.as_str()), (2, 0x0301, "Tiro"));
        assert_eq!(p.keys[18], keys::KeyMapping::Key(4));
        assert_eq!(p.keys[4], keys::KeyMapping::Same);
        assert_eq!((p.left_stick.center, p.left_stick.end), (10, 100));
        assert!(p.macros.is_empty());
        assert_eq!(parse(0, &raw[..100]).unwrap_err(), ParseError::TooShort(100));
    }
}
