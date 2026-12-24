//! Saving a profile safely. The controller has two copies of the active profile: the one **in use**
//! (0xA4/0xA5 change it right away; it is what 0xA3 reads) and the **permanent** one (only 0xA6 updates it). A
//! failure halfway leaves the copy in use with part of the change. So:
//!
//! 1. read again and check that the controller is in a known state (otherwise, [`FailureKind::Conflict`]);
//! 2. send only what changed and **read back before storing**: nothing wrong reaches permanent memory;
//! 3. store and read back; if the acknowledgment is lost, the version in 0xA1 says whether it worked;
//! 4. if it fails before storing, undo the copy in use. "Nothing changed" is only said after checking.

use crate::{new_version, Controller, Transport};
use anyhow::{bail, Result};
use fd_proto::profile::write::{self, DATA_VERSION_OFFSET};
use fd_proto::profile::{light, Slots, PACKET_DATA};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// Checked: the profile is as it was before saving.
    Unchanged,
    /// The controller may have part of the change. Trying again (or undoing) solves it.
    Uncertain,
    /// The active profile or its contents changed from outside; nothing was sent. It has to be read again.
    Conflict,
}

/// What stopped the save, so that the caller can explain it in the person's language.
#[derive(Debug)]
pub enum SaveCause {
    /// Another profile is active now (0-3).
    OtherProfileActive(u8),
    ChangedOutside,
    /// The backup could not be made; without it, nothing is saved.
    Backup(anyhow::Error),
    /// The controller ended up with something different from what was sent.
    NotApplied,
    /// Communication or another error.
    Other(anyhow::Error),
}

#[derive(Debug)]
pub struct SaveFailure {
    pub kind: FailureKind,
    pub cause: SaveCause,
}

/// Marks, inside an `anyhow::Error`, that what was read back didn't match what was sent.
#[derive(Debug)]
struct Mismatch;

impl std::fmt::Display for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the profile read back differs from the one sent")
    }
}

impl std::error::Error for Mismatch {}

fn failure(kind: FailureKind, e: anyhow::Error) -> SaveFailure {
    let cause = if e.is::<Mismatch>() { SaveCause::NotApplied } else { SaveCause::Other(e) };
    SaveFailure { kind, cause }
}

/// The profile as it is now in the controller.
#[derive(Debug)]
pub struct Saved {
    pub block: Vec<u8>,
    pub slots: Slots,
}

impl<T: Transport> Controller<T> {
    /// Saves `target` to the **active** profile `slot`. `base` is the block read before the editing;
    /// `attempts`, the blocks of attempts that ended in [`FailureKind::Uncertain`]. The
    /// controller may have packets from any of them; anything else is a conflict.
    pub fn save_profile(&self, slot: u8, base: &[u8], attempts: &[Vec<u8>], target: &[u8]) -> Result<Saved, SaveFailure> {
        // Nothing has been sent so far; but after an uncertain attempt the state is still uncertain.
        let before = if attempts.is_empty() { FailureKind::Unchanged } else { FailureKind::Uncertain };
        self.ensure_tested().map_err(|e| failure(before, e))?;
        let slots = self.slots().map_err(|e| failure(before, e))?;
        if slots.active != slot {
            return Err(SaveFailure { kind: FailureKind::Conflict, cause: SaveCause::OtherProfileActive(slots.active) });
        }
        let current = self.read_active(slot).map_err(|e| failure(before, e))?;
        // The version inside the block belongs to the controller: it doesn't count as a difference and isn't sent.
        let version = data_version(&current);
        let mut base = with_version(base, version);
        let mut target = with_version(target, version);
        // A light nobody edited doesn't stop the rest from being saved (the dock may have changed it): the one
        // in the controller stays.
        if attempts.is_empty() && base.get(light::AREA) == target.get(light::AREA) {
            keep_light(&mut base, &current);
            keep_light(&mut target, &current);
        }
        let mut known = vec![base.clone(), target.clone()];
        known.extend(attempts.iter().map(|a| with_version(a, version)));
        if !made_of(&current, &known) {
            return Err(SaveFailure { kind: FailureKind::Conflict, cause: SaveCause::ChangedOutside });
        }

        if let Err(e) = self.apply(slot, &current, &target) {
            return Err(self.roll_back(slot, &base, e));
        }

        let old = slots.versions[slot as usize];
        let new = new_version(old);
        if let Err(e) = self.save_active(new) {
            match self.slots() {
                Ok(s) if s.versions[slot as usize] == new => {} // it was stored; only the acknowledgment was lost
                Ok(s) if s.versions[slot as usize] == old => return Err(self.roll_back(slot, &base, e)),
                _ => return Err(failure(FailureKind::Uncertain, e)),
            }
        }

        let check = || -> Result<Saved> {
            let block = self.read_active(slot)?;
            if block != with_version(&target, new) {
                bail!(Mismatch);
            }
            Ok(Saved { block, slots: self.slots()? })
        };
        check().map_err(|e| failure(FailureKind::Uncertain, e))
    }

    /// The active profile's block. Reading the one that is already active switches nothing.
    pub fn read_active(&self, slot: u8) -> Result<Vec<u8>> {
        Ok(self.read_profiles(&[slot], slot, |_, _| {})?.remove(0))
    }

    /// Takes the copy in use to `to` and checks by reading it back.
    fn apply(&self, slot: u8, from: &[u8], to: &[u8]) -> Result<()> {
        self.write_active(slot, from, to)?;
        if self.read_active(slot)? != to {
            bail!(Mismatch);
        }
        Ok(())
    }

    /// Returns the copy in use to `base` after a failure before storing.
    fn roll_back(&self, slot: u8, base: &[u8], cause: anyhow::Error) -> SaveFailure {
        let undone = self.read_active(slot).and_then(|now| self.apply(slot, &now, base));
        let kind = if undone.is_ok() { FailureKind::Unchanged } else { FailureKind::Uncertain };
        failure(kind, cause)
    }
}

fn data_version(block: &[u8]) -> u16 {
    match block.get(DATA_VERSION_OFFSET..DATA_VERSION_OFFSET + 2) {
        Some(b) => u16::from_le_bytes([b[0], b[1]]),
        None => 0xFFFF,
    }
}

fn keep_light(block: &mut [u8], current: &[u8]) {
    if let (Some(to), Some(from)) = (block.get_mut(light::AREA), current.get(light::AREA)) {
        to.copy_from_slice(from);
    }
}

fn with_version(block: &[u8], version: u16) -> Vec<u8> {
    let mut out = block.to_vec();
    if out.len() >= DATA_VERSION_OFFSET + 2 {
        write::set_data_version(&mut out, version);
    }
    out
}

/// Does each packet of `current` come from one of the known blocks? (an interrupted save
/// leaves new and old packets mixed)
fn made_of(current: &[u8], known: &[Vec<u8>]) -> bool {
    known.iter().all(|k| k.len() == current.len())
        && current.chunks(PACKET_DATA).enumerate().all(|(i, packet)| {
            let at = i * PACKET_DATA;
            known.iter().any(|k| &k[at..at + packet.len()] == packet)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeController;
    use fd_proto::profile::write::{set_key, set_name};

    /// A change in two separate stretches (buttons and name): several packets.
    fn edited(base: &[u8]) -> Vec<u8> {
        let mut out = base.to_vec();
        set_key(&mut out, 22, Some(8));
        set_name(&mut out, "Teste").unwrap();
        out
    }

    fn setup() -> (Controller<FakeController>, Vec<u8>, Vec<u8>) {
        let ctl = Controller::with_transport(FakeController::new());
        let base = ctl.dev().permanent(0);
        let target = edited(&base);
        (ctl, base, target)
    }

    #[test]
    fn the_light_is_saved_with_the_profile() {
        let (ctl, base, mut target) = setup();
        target[light::AREA.start + 100] ^= 0xFF;
        ctl.save_profile(0, &base, &[], &target).unwrap();
        ctl.dev().power_cycle();
        assert_eq!(ctl.read_active(0).unwrap()[light::AREA], target[light::AREA]);
    }

    #[test]
    fn a_light_changed_outside_only_matters_if_it_was_edited() {
        let (ctl, base, mut target) = setup();
        let mut outside = base.clone();
        outside[light::AREA.start + 40] ^= 0xFF;
        ctl.dev().set_in_use(&outside);
        let saved = ctl.save_profile(0, &base, &[], &target).unwrap();
        assert_eq!(saved.block[light::AREA], outside[light::AREA]);
        target[light::AREA.start + 100] ^= 0xFF;
        let conflict = ctl.save_profile(0, &base, &[], &target).unwrap_err();
        assert_eq!(conflict.kind, FailureKind::Conflict);
    }

    #[test]
    fn saves_and_survives_power_off() {
        let (ctl, base, target) = setup();
        let saved = ctl.save_profile(0, &base, &[], &target).unwrap();
        ctl.dev().power_cycle();
        let stored = ctl.read_active(0).unwrap();
        assert_eq!(stored, saved.block);
        assert_eq!(stored, with_version(&target, saved.slots.versions[0]));
    }

    #[test]
    fn failure_midway_is_undone() {
        let (ctl, base, target) = setup();
        ctl.dev().fail_once(0xA5, 2); // the second data packet is lost
        let e = ctl.save_profile(0, &base, &[], &target).unwrap_err();
        assert_eq!(e.kind, FailureKind::Unchanged);
        assert_eq!(ctl.dev().in_use(), base);
        assert_eq!(ctl.dev().permanent(0), base);
        ctl.save_profile(0, &base, &[], &target).unwrap(); // trying again works
    }

    #[test]
    fn retry_works_after_the_controller_dropped_midway() {
        let (ctl, base, target) = setup();
        ctl.dev().drop_link_after(0xA5, 2);
        let e = ctl.save_profile(0, &base, &[], &target).unwrap_err();
        assert_eq!(e.kind, FailureKind::Uncertain);
        assert_ne!(ctl.dev().in_use(), base, "it really was left halfway");

        // Still disconnected: it stays uncertain, it doesn't become "nothing changed".
        let attempts = [target.clone()];
        assert_eq!(ctl.save_profile(0, &base, &attempts, &target).unwrap_err().kind, FailureKind::Uncertain);

        ctl.dev().reconnect();
        let saved = ctl.save_profile(0, &base, &attempts, &target).unwrap();
        assert_eq!(ctl.dev().permanent(0), saved.block);
    }

    #[test]
    fn uncertain_save_can_be_undone_or_replaced() {
        for target_of_retry in [None, Some(4u8)] {
            let (ctl, base, target) = setup();
            ctl.dev().drop_link_after(0xA5, 2);
            ctl.save_profile(0, &base, &[], &target).unwrap_err();
            ctl.dev().reconnect();
            let mut wanted = base.clone();
            if let Some(key) = target_of_retry {
                set_key(&mut wanted, 23, Some(key)); // the person changed their mind
            }
            let saved = ctl.save_profile(0, &base, &[target], &wanted).unwrap();
            assert_eq!(ctl.dev().permanent(0), with_version(&wanted, saved.slots.versions[0]));
        }
    }

    #[test]
    fn lost_save_ack_is_resolved_by_the_version() {
        let (ctl, base, target) = setup();
        ctl.dev().lose_ack_once(0xA6); // it was stored, but the acknowledgment didn't arrive
        let saved = ctl.save_profile(0, &base, &[], &target).unwrap();
        assert_eq!(ctl.dev().permanent(0), saved.block);

        let (ctl, base, target) = setup();
        ctl.dev().fail_once(0xA6, 1); // it wasn't even stored
        assert_eq!(ctl.save_profile(0, &base, &[], &target).unwrap_err().kind, FailureKind::Unchanged);
        assert_eq!((ctl.dev().in_use(), ctl.dev().permanent(0)), (base.clone(), base));
    }

    #[test]
    fn corrupted_packet_never_reaches_permanent_memory() {
        let (ctl, base, target) = setup();
        ctl.dev().corrupt_once(0xA5);
        let e = ctl.save_profile(0, &base, &[], &target).unwrap_err();
        assert_eq!(e.kind, FailureKind::Unchanged);
        assert!(matches!(e.cause, SaveCause::NotApplied));
        assert_eq!(ctl.dev().permanent(0), base);
    }

    #[test]
    fn outside_changes_are_never_overwritten() {
        let (ctl, base, target) = setup();
        let mut other = base.clone();
        set_key(&mut other, 4, Some(5));
        ctl.dev().set_in_use(&other);
        assert_eq!(ctl.save_profile(0, &base, &[], &target).unwrap_err().kind, FailureKind::Conflict);
        assert_eq!(ctl.dev().in_use(), other);

        let (ctl, base, target) = setup();
        ctl.activate(2).unwrap();
        assert_eq!(ctl.save_profile(0, &base, &[], &target).unwrap_err().kind, FailureKind::Conflict);
    }
}
