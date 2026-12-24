//! What the app can do while the mode runs: see the sticks, change the profile being applied and ask for a
//! pause to talk to the controller.
//!
//! In raw mode the controller sends ~250 packets per second, which would get in the way of saving. During the
//! pause it stops sending them; the virtual DualSense stays connected to the game, with everything released.

use crate::profile_keys;
use anyhow::{anyhow, Result};
use fd_control::{Controller, Transport};
use fd_proto::controller::enable_raw_data;
use fd_proto::ds5::ExtraMapping;
use fd_proto::input::RawInput;
use fd_proto::profile::keys::KeyMapping;
use fd_proto::profile::response::StickResponse;
use fd_proto::profile::{self, Hand, Profile, Slots};
use fd_proto::remap::Remapper;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(500);

/// The profile the engine is applying (empty = none).
#[derive(Default)]
struct Applied {
    block: Vec<u8>,
    keys: Vec<KeyMapping>,
}

/// A handle to a session of the mode; it can go to another thread and outlive it.
#[derive(Clone)]
pub struct Session(Arc<Shared>);

struct Shared {
    running: Arc<AtomicBool>,
    paused: AtomicBool,
    latest: Mutex<Option<RawInput>>,
    slots: Mutex<Option<Slots>>,
    applied: Mutex<Applied>,
    /// A new profile, waiting for the input thread.
    next: Mutex<Option<Remapper>>,
    extra: ExtraMapping,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Session {
    pub(crate) fn new(running: Arc<AtomicBool>, extra: ExtraMapping, profile: Option<Profile>) -> Session {
        let session = Session(Arc::new(Shared {
            running,
            paused: AtomicBool::new(false),
            latest: Mutex::default(),
            slots: Mutex::default(),
            applied: Mutex::default(),
            next: Mutex::default(),
            extra,
        }));
        match profile {
            Some(profile) => session.apply(profile),
            None => {
                let mut keys = Vec::new();
                profile_keys::prefer_extras(&mut keys, &extra);
                *lock(&session.0.next) = Some(Remapper::new(keys, Vec::new()));
            }
        }
        session
    }

    /// The last physical position of sticks and triggers.
    pub fn latest_input(&self) -> Option<RawInput> {
        *lock(&self.0.latest)
    }

    /// Active profile and versions, as the controller last said (the engine asks every second).
    /// Used to notice a switch made on it (Fn + letter). `None` = no reply yet.
    pub fn slots(&self) -> Option<Slots> {
        lock(&self.0.slots).clone()
    }

    /// The remapping the engine is applying (empty = no profile).
    pub fn keys(&self) -> Vec<KeyMapping> {
        lock(&self.0.applied).keys.clone()
    }

    /// Starts applying the profile `block` (buttons, turbo, macros and sticks).
    pub fn set_profile(&self, slot: u8, block: &[u8]) -> Result<()> {
        self.apply(profile::parse(slot, block).map_err(|e| anyhow!("unreadable profile: {e}"))?);
        Ok(())
    }

    fn apply(&self, profile: Profile) {
        let Profile { mut keys, macros, raw, .. } = profile;
        profile_keys::prefer_extras(&mut keys, &self.0.extra);
        let sticks = Hand::BOTH.map(|hand| StickResponse::read(&raw, hand));
        *lock(&self.0.next) = Some(Remapper::new(keys.clone(), macros).with_sticks(sticks));
        *lock(&self.0.applied) = Applied { block: raw, keys };
    }

    /// Stops the reading, does `work` and goes back. If the controller doesn't return to raw mode, the session ends
    /// (the game would be left with a dead controller). With the session already over, it only does `work`: turning
    /// raw mode on again would leave the controller with nobody in charge.
    pub fn pause_for<T: Transport, R>(&self, ctl: &Controller<T>, work: impl FnOnce() -> R) -> Result<R> {
        if !self.0.running.load(Ordering::SeqCst) {
            return Ok(work());
        }
        self.0.paused.store(true, Ordering::SeqCst);
        // `None` = XInput stays off.
        let quiet = ctl.dev().request(enable_raw_data(None, Some(false), None, None, None), TIMEOUT, &|_| true);
        let result = quiet.map(|_| work());
        let back = ctl.dev().request(enable_raw_data(Some(false), Some(true), None, None, None), TIMEOUT, &|_| true);
        if back.is_err() {
            self.0.running.store(false, Ordering::SeqCst);
        }
        // The work may have switched or saved the profile: the reply from before is no longer valid.
        *lock(&self.0.slots) = None;
        self.0.paused.store(false, Ordering::SeqCst);
        result
    }

    // ---- For the engine's threads ----

    pub(crate) fn is_paused(&self) -> bool {
        self.0.paused.load(Ordering::SeqCst)
    }

    pub(crate) fn publish(&self, raw: RawInput) {
        *lock(&self.0.latest) = Some(raw);
    }

    pub(crate) fn publish_slots(&self, slots: Slots) {
        *lock(&self.0.slots) = Some(slots);
    }

    pub(crate) fn take_remapper(&self) -> Option<Remapper> {
        lock(&self.0.next).take()
    }

    pub(crate) fn profile_block(&self) -> Vec<u8> {
        lock(&self.0.applied).block.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_proto::frame::{Ack, Packet};
    use fd_proto::profile::write::set_key;
    use std::cell::RefCell;

    /// Writes down the raw mode requests; can stop answering from one of them on.
    struct Line {
        raw_mode: RefCell<Vec<(u8, u8)>>,
        answers: usize,
    }

    impl Transport for Line {
        fn request(&self, p: Packet, _: Duration, _: &dyn Fn(&Ack) -> bool) -> Result<Vec<u8>> {
            self.raw_mode.borrow_mut().push((p.bytes[5], p.bytes[6]));
            if self.raw_mode.borrow().len() > self.answers {
                anyhow::bail!("no reply");
            }
            Ok(Vec::new())
        }
        fn collect(&self, _: Packet, _: &mut dyn FnMut(&Ack) -> bool) -> Result<()> {
            Ok(())
        }
        fn send(&self, _: Packet) -> Result<()> {
            Ok(())
        }
        fn read(&self, _: Duration) -> Result<Option<Vec<u8>>> {
            Ok(None)
        }
    }

    fn session() -> (Arc<AtomicBool>, Session) {
        let running = Arc::new(AtomicBool::new(true));
        (running.clone(), Session::new(running, ExtraMapping::default(), None))
    }

    #[test]
    fn pause_keeps_xinput_off_and_comes_back() {
        let (running, s) = session();
        let ctl = Controller::with_transport(Line { raw_mode: RefCell::default(), answers: 9 });
        assert!(s.pause_for(&ctl, || s.is_paused()).unwrap(), "o trabalho roda com o motor parado");
        assert_eq!(*ctl.dev().raw_mode.borrow(), [(0xFF, 0), (0, 1)]);
        assert!(!s.is_paused() && running.load(Ordering::SeqCst));
    }

    #[test]
    fn a_pause_forgets_the_old_slots() {
        let (_, s) = session();
        let slots = Slots { active: 1, active_ns: 0, versions: [1, 2, 3, 4] };
        s.publish_slots(slots.clone());
        assert_eq!(s.slots(), Some(slots));
        let ctl = Controller::with_transport(Line { raw_mode: RefCell::default(), answers: 9 });
        s.pause_for(&ctl, || ()).unwrap();
        assert_eq!(s.slots(), None);
    }

    #[test]
    fn an_ended_session_does_not_touch_the_mode() {
        let (running, s) = session();
        running.store(false, Ordering::SeqCst);
        let ctl = Controller::with_transport(Line { raw_mode: RefCell::default(), answers: 9 });
        assert_eq!(s.pause_for(&ctl, || 7).unwrap(), 7);
        assert!(ctl.dev().raw_mode.borrow().is_empty());
    }

    #[test]
    fn a_controller_that_does_not_come_back_ends_the_session() {
        for answers in [0, 1] {
            let (running, s) = session();
            let ctl = Controller::with_transport(Line { raw_mode: RefCell::default(), answers });
            assert_eq!(s.pause_for(&ctl, || ()).is_ok(), answers == 1, "without silence, nothing is saved");
            assert!(!running.load(Ordering::SeqCst) && !s.is_paused());
        }
    }

    #[test]
    fn a_new_profile_replaces_the_applied_one() {
        let (_, s) = session();
        assert!(s.take_remapper().is_some() && s.keys().is_empty());
        let mut block = vec![0xFFu8; 840];
        block[..2].copy_from_slice(&[1, 3]);
        set_key(&mut block, 18, Some(11));
        s.set_profile(0, &block).unwrap();
        assert_eq!((s.keys()[18], s.profile_block()), (KeyMapping::Key(11), block));
        assert!(s.take_remapper().is_some() && s.take_remapper().is_none());
        assert!(s.set_profile(0, &[0; 10]).is_err());
    }
}
