//! Writing profiles. Details in `docs/12-profile-format.md`.
//!
//! There are two phases:
//!
//! 1. **Change** the profile in use: for each stretch of 20-byte packets that changed,
//!    `0xA4 [profile, start, count, 20]` and then one `0xA5 [i, 20 bytes]` per packet
//!    (`i` counts from 0 inside the stretch). It takes effect right away.
//! 2. **Store** it in permanent memory: `0xA6 [version LE]`, with a new version (a random
//!    number different from the current one). Without this the change isn't kept.
//!
//! Only the active profile can be changed; for another one, switch first with `0xA2 [profile]`.
//!
//! The block isn't built again from the settings: only the bytes that change are touched
//! in the block that was read, so fields we don't understand yet stay exactly as they were.

use super::{light, PACKET_DATA};
use crate::frame::Packet;

pub mod cmd {
    /// Switches the active profile.
    pub const APPLY: u8 = 0xA2;
    /// Start of a stretch being written.
    pub const WRITE_START: u8 = 0xA4;
    /// A 20-byte packet of the stretch.
    pub const WRITE_PACKET: u8 = 0xA5;
    /// Stores the active profile in permanent memory.
    pub const SAVE: u8 = 0xA6;
}

/// Data version inside the block (u16 LE). The controller changes it by itself when storing (0xA6).
pub const DATA_VERSION_OFFSET: usize = 225;

/// Puts the version in the block, as the controller does after storing.
pub fn set_data_version(block: &mut [u8], version: u16) {
    block[DATA_VERSION_OFFSET..DATA_VERSION_OFFSET + 2].copy_from_slice(&version.to_le_bytes());
}

/// Button table: 32 × `[target, activation, frequency]` from byte 13 on.
pub const KEYS_OFFSET: usize = 13;

/// Changes what a button does in the block: `None` = its own job (not remapped);
/// `Some(to)` = becomes the button `to`. In the block,
/// "not remapped" (or mapped to itself) is `[FF, 0, 0]`; remapped is `[to, 0, 0]`.
/// Macros are in [`super::macros`].
pub fn set_key(block: &mut [u8], key: u8, to: Option<u8>) {
    let at = KEYS_OFFSET + key as usize * 3;
    let target = match to {
        Some(to) if to != key => to,
        _ => 0xFF,
    };
    block[at..at + 3].copy_from_slice(&[target, 0, 0]);
}

/// Turbo: while active, presses `output` `frequency` times per second. `[output, activation,
/// frequency]`; Space Station goes up to 30 per second, with 15 as the default.
pub fn set_turbo(block: &mut [u8], key: u8, output: u8, activation: TurboActivation, frequency: u8) {
    let at = KEYS_OFFSET + key as usize * 3;
    block[at..at + 3].copy_from_slice(&[output, activation as u8, frequency.clamp(1, TURBO_MAX)]);
}

pub const TURBO_MAX: u8 = 30;
pub const TURBO_DEFAULT: u8 = 15;

/// How the turbo is turned on (0 = off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurboActivation {
    /// Only while the button is held.
    Hold = 1,
    /// One press turns it on, another turns it off.
    Toggle = 2,
}

/// Size of the name: 10 UTF-16 characters (bytes 770-789).
pub const NAME_OFFSET: usize = 770;
pub const NAME_UNITS: usize = 10;

pub fn apply_profile(slot: u8) -> Packet {
    Packet::framed(cmd::APPLY, &[slot])
}

fn write_start(cmd: u8, slot: u8, start: u8, count: u8) -> Packet {
    Packet::framed(cmd, &[slot, start, count, PACKET_DATA as u8])
}

fn write_packet(cmd: u8, index_in_run: u8, data: &[u8; PACKET_DATA]) -> Packet {
    let mut payload = [0u8; 1 + PACKET_DATA];
    payload[0] = index_in_run;
    payload[1..].copy_from_slice(data);
    Packet::framed(cmd, &payload)
}

pub fn save_active(version: u16) -> Packet {
    Packet::framed(cmd::SAVE, &version.to_le_bytes())
}

/// A run of changed packets in a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Index of the first packet (in 20-byte packets).
    pub start: u8,
    pub packets: Vec<[u8; PACKET_DATA]>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WriteError {
    /// Both blocks must have the same size (a multiple of 20).
    SizeMismatch { old: usize, new: usize },
    NameTooLong(usize),
    NameEmpty,
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::SizeMismatch { old, new } => write!(f, "blocks of different sizes ({old} and {new} bytes)"),
            WriteError::NameTooLong(n) => write!(f, "name with {n} characters (at most {NAME_UNITS})"),
            WriteError::NameEmpty => write!(f, "nome vazio"),
        }
    }
}

impl std::error::Error for WriteError {}

/// Compares the blocks packet by packet and groups the different ones into runs.
pub fn changed_runs(old: &[u8], new: &[u8]) -> Result<Vec<Run>, WriteError> {
    if old.len() != new.len() || new.len() % PACKET_DATA != 0 {
        return Err(WriteError::SizeMismatch { old: old.len(), new: new.len() });
    }
    let mut runs: Vec<Run> = Vec::new();
    let pairs = old.chunks_exact(PACKET_DATA).zip(new.chunks_exact(PACKET_DATA));
    for (i, (o, n)) in pairs.enumerate() {
        if o == n {
            continue;
        }
        let packet: [u8; PACKET_DATA] = n.try_into().expect("20-byte chunk");
        match runs.last_mut() {
            Some(run) if run.start as usize + run.packets.len() == i => run.packets.push(packet),
            _ => runs.push(Run { start: i as u8, packets: vec![packet] }),
        }
    }
    Ok(runs)
}

/// Packets to send, in order, to take the active profile `slot` from `old` to `new`, light included.
pub fn write_commands(slot: u8, old: &[u8], new: &[u8]) -> Result<Vec<Packet>, WriteError> {
    let split = |block: &[u8]| light::AREA.start.min(block.len());
    let ((old, old_light), (new, new_light)) = (old.split_at(split(old)), new.split_at(split(new)));
    let mut out = part_commands((cmd::WRITE_START, cmd::WRITE_PACKET), slot, old, new)?;
    out.extend(part_commands((light::cmd::WRITE_START, light::cmd::WRITE_PACKET), slot, old_light, new_light)?);
    Ok(out)
}

fn part_commands((start, packet): (u8, u8), slot: u8, old: &[u8], new: &[u8]) -> Result<Vec<Packet>, WriteError> {
    let mut out = Vec::new();
    for run in changed_runs(old, new)? {
        out.push(write_start(start, slot, run.start, run.packets.len() as u8));
        out.extend(run.packets.iter().enumerate().map(|(i, p)| write_packet(packet, i as u8, p)));
    }
    Ok(out)
}

/// Changes the name in the block: UTF-16LE, up to 10 characters, the rest `FF`.
pub fn set_name(block: &mut [u8], name: &str) -> Result<(), WriteError> {
    let units: Vec<u16> = name.encode_utf16().collect();
    if units.is_empty() {
        return Err(WriteError::NameEmpty);
    }
    if units.len() > NAME_UNITS {
        return Err(WriteError::NameTooLong(units.len()));
    }
    let area = &mut block[NAME_OFFSET..NAME_OFFSET + 2 * NAME_UNITS];
    area.fill(0xFF);
    for (i, u) in units.iter().enumerate() {
        area[2 * i..2 * i + 2].copy_from_slice(&u.to_le_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_changed_packets_into_runs() {
        let old = vec![0u8; 100];
        let mut new = old.clone();
        new[5] = 1; // packet 0
        new[25] = 1; // packet 1 (follows 0)
        new[85] = 1; // packet 4
        let runs = changed_runs(&old, &new).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].start, runs[0].packets.len()), (0, 2));
        assert_eq!((runs[1].start, runs[1].packets.len()), (4, 1));
        assert!(changed_runs(&old, &old).unwrap().is_empty());
        assert!(changed_runs(&old, &new[..80]).is_err());
    }

    #[test]
    fn write_frames_match_the_app() {
        // 0xA4: len 6, [profile, start, count, 20]
        let p = write_start(cmd::WRITE_START, 1, 38, 2);
        assert_eq!(&p.bytes[1..9], &[0x5A, 0xA5, 0xA4, 6, 1, 38, 2, 20]);
        // 0xA5: len 23, [i, 20 bytes], checksum in [26]
        let p = write_packet(cmd::WRITE_PACKET, 1, &[0xAB; PACKET_DATA]);
        assert_eq!(&p.bytes[3..7], &[0xA5, 23, 1, 0xAB]);
        assert_eq!(p.bytes[25], 0xAB);
        // 0xA6: version LE
        assert_eq!(&save_active(0x1234).bytes[3..7], &[0xA6, 4, 0x34, 0x12]);
        assert_eq!(&apply_profile(2).bytes[3..6], &[0xA2, 3, 2]);
    }

    #[test]
    fn renaming_touches_only_the_name_packets() {
        let mut old = vec![0xFFu8; 840];
        set_name(&mut old, "Padrão").unwrap();
        assert_eq!(&old[770..784], &[0x50, 0, 0x61, 0, 0x64, 0, 0x72, 0, 0xE3, 0, 0x6F, 0, 0xFF, 0xFF]);
        let mut new = old.clone();
        set_name(&mut new, "Teste").unwrap();
        let cmds = write_commands(0, &old, &new).unwrap();
        // name in 770-789 = packets 38 (760-779) and 39 (780-799)
        assert_eq!(cmds.len(), 3);
        assert_eq!(&cmds[0].bytes[5..8], &[0, 38, 2]);
        assert_eq!(set_name(&mut new, "Nome grande demais"), Err(WriteError::NameTooLong(18)));
    }

    #[test]
    fn the_light_goes_in_its_own_commands() {
        let old = vec![0u8; light::AREA.end];
        let mut new = old.clone();
        (new[839], new[840], new[1219]) = (1, 1, 1);
        let sent: Vec<_> = write_commands(2, &old, &new).unwrap().iter().map(|p| (p.cmd, p.bytes[5], p.bytes[6], p.bytes[7])).collect();
        assert_eq!(sent, [(0xA4, 2, 41, 1), (0xA5, 0, 0, 0), (0xA8, 2, 0, 1), (0xA9, 0, 1, 0), (0xA8, 2, 18, 1), (0xA9, 0, 0, 0)]);
    }

    #[test]
    fn set_key_matches_the_bytes_read_from_the_controller() {
        // Seen in a real profile: M1 (18) → RB (11) at 67 = `0B 00 00`; the rest `FF 00 00`.
        let mut block = vec![0u8; 840];
        set_key(&mut block, 18, Some(11));
        assert_eq!(&block[67..70], &[0x0B, 0, 0]);
        set_key(&mut block, 18, None);
        assert_eq!(&block[67..70], &[0xFF, 0, 0]);
        set_key(&mut block, 18, Some(18)); // to itself = not remapped
        assert_eq!(&block[67..70], &[0xFF, 0, 0]);
        assert_eq!(crate::profile::keys::parse_key(18, [0x0B, 0, 0]), crate::profile::keys::KeyMapping::Key(11));
    }

    #[test]
    fn turbo_round_trips() {
        use crate::profile::keys::{parse_key, KeyMapping};
        let mut block = vec![0xFFu8; 840];
        set_turbo(&mut block, 4, 4, TurboActivation::Hold, 15);
        assert_eq!(&block[25..28], &[4, 1, 15]);
        assert_eq!(parse_key(4, [4, 1, 15]), KeyMapping::Turbo { output: 4, activation: 1, frequency: 15 });
        set_turbo(&mut block, 4, 5, TurboActivation::Toggle, 200);
        assert_eq!(&block[25..28], &[5, 2, TURBO_MAX]);
    }

    #[test]
    fn data_version_is_little_endian_at_225() {
        // Seen on an Apex 5: after storing with 0x4079, the block had `79 40` at 225-226.
        let mut block = vec![0xFFu8; 840];
        set_data_version(&mut block, 0x4079);
        assert_eq!(&block[225..227], &[0x79, 0x40]);
    }
}
