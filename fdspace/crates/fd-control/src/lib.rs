//! What can be done to an Apex 5, so that `fdctl` and the app share the same logic.
//!
//! `fd-hid` only sends and receives packets; `fd-proto` only builds and interprets bytes. Here are
//! the **sequences** and the care the hardware needs (docs/12-profile-format.md):
//!
//! - reading a profile (0xA3) makes it the active one, so [`Controller::read_profiles`] goes back at the
//!   end to the one that was active, even if the reading fails halfway;
//! - saving has two phases: changing the profile in use ([`Controller::write_active`]) and storing it
//!   in permanent memory with a new version ([`Controller::save_active`]);
//! - only the active profile can be changed;
//! - for the app, [`Controller::save_profile`] does the whole save, checking and undoing;
//! - on a controller that was never tested nothing is written ([`UntestedModel`]).

pub mod backup;
mod capture;
mod data_dir;
mod dock;
mod live;
mod save;
pub mod screen;
mod serial;
mod transport;
#[cfg(test)]
mod fake;

pub use data_dir::data_dir;
pub use dock::{Dock, DockState};
pub use fd_hid::HidError;
pub use live::Live;
pub use save::{FailureKind, SaveCause, SaveFailure, Saved};
pub use transport::Transport;

use anyhow::{bail, ensure, Context, Result};
use fd_hid::Dev;
use fd_proto::controller::{self, HeartbeatInfo};
use fd_proto::device::DeviceKind;
use fd_proto::frame::{Ack, Packet};
use fd_proto::model::{self, Model};
use fd_proto::profile::feel::TriggerFeel;
use fd_proto::profile::{self, light, write, Hand, ProfileAssembler, Slots};
use fd_proto::settings::{self, DeviceSettings, Toggle};
use hidapi::HidApi;
use std::cell::Cell;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Storing takes longer than the other commands: waits up to 10 s for the ack.
const SAVE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long each attempt of the other commands waits.
const TIMEOUT: Duration = Duration::from_millis(500);
const TRIGGER_GAP: Duration = Duration::from_millis(100);

/// The controller was never tested: writing to it could damage a profile, because its format may be another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UntestedModel(pub &'static str);

impl std::fmt::Display for UntestedModel {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the {} was never tested with this program, so nothing is written to it (docs/15-adding-a-controller.md)", self.0)
    }
}

impl std::error::Error for UntestedModel {}

/// Connection to the controller's configuration interface.
pub struct Controller<T = Dev> {
    dev: T,
    /// Asked once per connection.
    model: Cell<Option<&'static Model>>,
}

impl Controller {
    pub fn open(api: &HidApi, verbose: bool) -> Result<Controller> {
        Ok(Controller::with_transport(Dev::open(api, DeviceKind::Controller, verbose)?))
    }
}

impl<T: Transport> Controller<T> {
    /// On a channel that is already open.
    pub fn with_transport(dev: T) -> Controller<T> {
        Controller { dev, model: Cell::new(None) }
    }

    /// Direct access, for commands that have no operation here yet.
    pub fn dev(&self) -> &T {
        &self.dev
    }

    /// Model, firmware, battery and connection type.
    pub fn heartbeat(&self) -> Result<HeartbeatInfo> {
        let data = self.dev.request(controller::heartbeat(), TIMEOUT, &|a| controller::parse_heartbeat(a).is_some())?;
        Ack::parse(&data).and_then(|a| controller::parse_heartbeat(&a)).context("invalid heartbeat")
    }

    pub fn model(&self) -> Result<&'static Model> {
        if let Some(known) = self.model.get() {
            return Ok(known);
        }
        let model = model::identify(self.heartbeat()?.device_type);
        self.model.set(Some(model));
        Ok(model)
    }

    /// Every operation that changes something in the controller goes through here first.
    fn ensure_tested(&self) -> Result<()> {
        let model = self.model()?;
        ensure!(model.card.is_some(), UntestedModel(model.name));
        Ok(())
    }

    /// Device settings (0x03).
    pub fn settings(&self) -> Result<DeviceSettings> {
        let data = self.dev.request(settings::read_settings(), TIMEOUT, &|a| settings::parse_settings(a).is_some())?;
        Ack::parse(&data).and_then(|a| settings::parse_settings(&a)).context("invalid settings reply")
    }

    /// Turns a setting on or off ([`Toggle`]). Returns the settings read back: the caller
    /// checks whether it worked.
    pub fn set_option(&self, option: Toggle, on: bool) -> Result<DeviceSettings> {
        self.ensure_tested()?;
        let p = settings::write_feature(option, on);
        // For the screen's options the reply doesn't say which setting it is about, and may not come at all with this
        // command, although the controller obeys (seen on the device). What counts is the value read back.
        if let Err(e) = self.dev.request(p, TIMEOUT, &|_| true) {
            ensure!(matches!(e.downcast_ref(), Some(HidError::NoReply(_))), e);
        }
        let mut now = self.settings()?;
        for _ in 0..3 {
            if option.read(&now).enabled == on {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
            now = self.settings()?;
        }
        Ok(now)
    }

    /// Active profile and versions (0xA1).
    pub fn slots(&self) -> Result<Slots> {
        let data = self.dev.request(profile::read_slots(), TIMEOUT, &|a| profile::parse_slots(a).is_some())?;
        Ack::parse(&data).and_then(|a| profile::parse_slots(&a)).context("invalid profiles reply")
    }

    /// Reads the blocks of the profiles in `wanted` (0-3), in order. `progress(read, total)` is called
    /// after each one. If it read any that isn't `active`, goes back to it at the end (0xA2), because
    /// reading switches the active profile.
    pub fn read_profiles(&self, wanted: &[u8], active: u8, mut progress: impl FnMut(usize, usize)) -> Result<Vec<Vec<u8>>> {
        let mut blocks = Vec::with_capacity(wanted.len());
        let mut failure = None;
        for (i, &slot) in wanted.iter().enumerate() {
            match self.read_block(slot) {
                Ok(block) => blocks.push(block),
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
            progress(i + 1, wanted.len());
        }
        if wanted.iter().any(|&slot| slot != active) {
            self.activate(active)
                .with_context(|| format!("could not go back to profile {}; use `fdctl activate --profile {}`", active + 1, active + 1))?;
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(blocks),
        }
    }

    /// Switches the active profile (0xA2) and checks. Lights, buttons and triggers change with it.
    pub fn activate(&self, slot: u8) -> Result<()> {
        self.dev.request(write::apply_profile(slot), TIMEOUT, &|_| true)?;
        let now = self.slots()?.active;
        if now != slot {
            bail!("the controller didn't switch to profile {} (active: {})", slot + 1, now + 1);
        }
        Ok(())
    }

    /// Takes the **active** profile `slot` from `old` to `new`, sending only the 20-byte packets
    /// that changed (0xA4 + 0xA5). Takes effect right away; doesn't store. Returns how many data packets
    /// were sent (0 = nothing changed).
    pub fn write_active(&self, slot: u8, old: &[u8], new: &[u8]) -> Result<usize> {
        self.ensure_tested()?;
        let active = self.slots()?.active;
        if active != slot {
            bail!("profile {} is not the active one (that is {})", slot + 1, active + 1);
        }
        let runs = write::changed_runs(old, new)?;
        let packets = write::write_commands(slot, old, new)?;
        for p in packets {
            self.dev.request(p, TIMEOUT, &|_| true)?;
        }
        Ok(runs.iter().map(|r| r.packets.len()).sum())
    }

    /// Stores the active profile in permanent memory (0xA6) with `version`, which has to be new
    /// ([`new_version`]). The controller also writes it in bytes 225-226 of the block.
    pub fn save_active(&self, version: u16) -> Result<()> {
        self.ensure_tested()?;
        self.dev.request(write::save_active(version), SAVE_TIMEOUT, &|_| true)?;
        Ok(())
    }

    /// Puts on the triggers the modes stored in `block` (the active profile), without storing. Needed
    /// after reading or saving a profile.
    pub fn apply_triggers(&self, block: &[u8]) -> Result<()> {
        self.ensure_tested()?;
        self.dev.send(TriggerFeel::read(block, Hand::Left).command(Hand::Left))?;
        // One side at a time: two commands sent together sometimes get lost.
        std::thread::sleep(TRIGGER_GAP);
        self.dev.send(TriggerFeel::read(block, Hand::Right).command(Hand::Right))
    }

    /// A profile's raw block (0xA3), with its light (0xA7) at the end. **Makes the profile active**: use
    /// [`read_profiles`](Self::read_profiles).
    fn read_block(&self, slot: u8) -> Result<Vec<u8>> {
        let mut block = self.collect_block(profile::read_profile(slot), slot)?;
        // A profile of another size has another format: it goes without the light, and the Lights page says so.
        if block.len() == light::AREA.start {
            block.extend(self.collect_block(light::read(slot), slot)?);
        }
        Ok(block)
    }

    fn collect_block(&self, request: Packet, slot: u8) -> Result<Vec<u8>> {
        let mut asm = ProfileAssembler::new(request.cmd, slot);
        let mut block = None;
        self.dev.collect(request, &mut |a| {
            block = asm.push(a);
            block.is_some()
        })?;
        block.context("incomplete profile reply")
    }
}

/// What is connected to the PC now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Present {
    pub controller: bool,
    pub dock: bool,
}

/// Only looks at Windows' device list, sending nothing. With the dongle, the controller's
/// interfaces go away when it turns off or sleeps.
pub fn present(api: &HidApi) -> Present {
    let found = fd_hid::find_all(api);
    let has = |kind: DeviceKind| found.iter().any(|f| f.kind == kind);
    Present { controller: has(DeviceKind::Controller), dock: has(DeviceKind::Dock) }
}


/// A new version, different from the current one and from `FFFF` (which means "never saved").
/// The clock is random enough.
pub fn new_version(current: u16) -> u16 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let mut v = (nanos ^ (nanos >> 16)) as u16;
    while v == current || v == 0xFFFF {
        v = v.wrapping_add(1);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_modes_are_applied_one_side_at_a_time() {
        use fd_proto::profile::feel::FeelMode;
        let ctl = Controller::with_transport(fake::FakeController::new());
        let mut block = vec![0u8; 840];
        TriggerFeel::new(FeelMode::Racing).write(&mut block, Hand::Right);
        ctl.apply_triggers(&block).unwrap();
        let modes: Vec<_> = ctl.dev().sent().iter().map(|b| (b[6], b[7])).collect();
        assert_eq!(modes, [(1, 0), (2, 1)]);
    }

    #[test]
    fn screen_options_count_by_the_value_read_back() {
        let ctl = Controller::with_transport(fake::FakeController::new());
        for option in [Toggle::ScreenAnimation, Toggle::StatusBar] {
            for on in [true, false, true] {
                assert_eq!(option.read(&ctl.set_option(option, on).unwrap()).enabled, on);
            }
        }
    }

    #[test]
    fn nothing_is_written_to_an_untested_controller() {
        let ctl = Controller::with_transport(fake::FakeController::new());
        ctl.dev().become_type(84); // an Apex 4
        let before = ctl.dev().in_use();
        let mut target = before.clone();
        target[300] ^= 1;
        let refused = |r: Result<()>| assert_eq!(r.unwrap_err().downcast_ref(), Some(&UntestedModel("Apex 4")));
        refused(ctl.set_option(Toggle::QuickSwitch, true).map(drop));
        refused(ctl.write_active(0, &before, &target).map(drop));
        refused(ctl.save_active(0x4242));
        refused(ctl.apply_triggers(&before));
        let failure = ctl.save_profile(0, &before, &[], &target).unwrap_err();
        assert_eq!(failure.kind, FailureKind::Unchanged);
        assert!(matches!(failure.cause, SaveCause::Other(e) if e.is::<UntestedModel>()));
        assert_eq!((ctl.dev().in_use(), ctl.dev().permanent(0)), (before.clone(), before));
        assert!(!ctl.settings().unwrap().quick_switch.enabled);

        // The screen's picture, with the controller on the cable: doesn't even ask for the port.
        let black = vec![fd_proto::Rgb(0, 0, 0); fd_proto::screen::WIDTH * fd_proto::screen::HEIGHT];
        let clip = fd_proto::screen::Clip::new(&[black], 1).unwrap();
        refused(Controller::with_transport(ctl.dev()).upload_screen(&clip, &mut |_, _, _| {}));
        assert!(ctl.dev().sent().is_empty());
    }

    #[test]
    fn quick_switch_is_set_and_read_back() {
        let ctl = Controller::with_transport(fake::FakeController::new());
        assert!(ctl.set_option(Toggle::QuickSwitch, true).unwrap().quick_switch.enabled);
        assert!(!ctl.set_option(Toggle::QuickSwitch, false).unwrap().quick_switch.enabled);
    }

    #[test]
    fn new_version_avoids_current_and_never_written() {
        for current in [0u16, 0x1234, 0xFFFE, 0xFFFF] {
            let v = new_version(current);
            assert_ne!(v, current);
            assert_ne!(v, 0xFFFF);
        }
    }
}
