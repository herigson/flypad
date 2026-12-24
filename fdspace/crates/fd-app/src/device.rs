//! What the app knows about the controller, and how it reads it. **Blocking** functions: the interface calls
//! them on a background thread (`cx.background_executor()`), never on the window's.
//!
//! A hardware detail (docs/12-profile-format.md): reading a profile makes it the active one, and the light and
//! the buttons change with it. So, when it opens, the app reads **only the active profile**; the other three
//! only when asked ([`read_all_profiles`]), going back to the active one at the end.

use anyhow::Result;
use fd_control::screen::Stage;
use fd_control::{backup, Controller, Dock, DockState, FailureKind, Live, Present, SaveCause, SaveFailure, Saved};
use fd_dsmode::{Backend, Config, DsMode, Session};
use fd_proto::model::{self, Card, Model};
use fd_proto::controller::HeartbeatInfo;
use fd_proto::dock::{LedConfig, Setting};
use fd_proto::input::RawInput;
use fd_proto::profile::feel::TriggerFeel;
use fd_proto::profile::{self, Hand, Profile, Slots, SLOTS};
use fd_proto::screen::Clip;
use fd_proto::settings::{DeviceSettings, Toggle};
use crate::i18n::tr;
use crate::system::driver;
use hidapi::HidApi;
use fd_proto::profile::macros::Press;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

/// One conversation with the controller at a time. Each operation opens its own connection and Windows
/// delivers the replies to all of them: two together (e.g. a read during a save) would get mixed up.
static TALK: Mutex<()> = Mutex::new(());
/// How many operations are waiting their turn: the live reading ends when there is one.
static WAITING: AtomicUsize = AtomicUsize::new(0);

fn exclusive() -> MutexGuard<'static, ()> {
    WAITING.fetch_add(1, Ordering::SeqCst);
    let guard = lock();
    WAITING.fetch_sub(1, Ordering::SeqCst);
    guard
}

fn lock() -> MutexGuard<'static, ()> {
    TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Waits for the operations in progress to finish (quitting the app during a save would interrupt it).
pub fn wait_idle() {
    drop(exclusive());
    drop(DOCK_TALK.lock());
}

/// Battery as the Apex 5 reports it: a level from 0 to 5, also while charging (which matches the
/// dock's charging animation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub level: u8,
    pub charging: bool,
}

impl Battery {
    fn from_heartbeat(raw: u8) -> Battery {
        Battery { level: (raw & 0x0F).min(5), charging: raw >> 4 == 1 }
    }

    /// Level 1 of 5 or less, off the charger.
    pub fn is_low(self) -> bool {
        !self.charging && self.level <= 1
    }

    /// The word next to the icon, only when it adds something: "5 of 5" next to 5
    /// bars is redundant. A normal level is shown by the icon alone.
    pub fn label(self) -> Option<&'static str> {
        if self.charging {
            Some(tr().charging)
        } else {
            self.is_low().then(|| tr().low_battery)
        }
    }
}

/// Everything that was read from the controller.
#[derive(Debug, Clone)]
pub struct DeviceSnapshot {
    /// `DeviceType`: the model and the edition.
    pub device_type: u8,
    pub model: &'static Model,
    pub card: &'static Card,
    pub firmware: Option<String>,
    /// The heartbeat's connection type (1 cable, 2 dongle, 3 Bluetooth).
    pub connect_type: u8,
    pub battery: Battery,
    pub settings: DeviceSettings,
    pub slots: Slots,
    /// One per profile; `None` = not read yet.
    pub profiles: [Option<Profile>; SLOTS],
}

/// A controller the app recognizes but that was never tested: all we know is what the heartbeat says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untested {
    pub model: &'static Model,
    pub firmware: Option<String>,
    pub connect_type: u8,
    pub battery: Battery,
}

/// The controller that answered.
pub enum Found {
    Ready(Box<DeviceSnapshot>),
    Untested(Untested),
}

impl DeviceSnapshot {
    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles[self.slots.active as usize].as_ref()
    }
}

/// One conversation with the controller, in its turn. With DualSense Mode on (`ds`), the engine
/// pauses meanwhile.
fn talk<R>(ds: Option<&Session>, work: impl FnOnce(&Controller) -> Result<R>) -> Result<R> {
    let _talk = exclusive();
    let ctl = Controller::open(&HidApi::new()?, false)?;
    match ds {
        Some(ds) => ds.pause_for(&ctl, || work(&ctl))?,
        None => work(&ctl),
    }
}

/// Reads device, settings and the active profile. Doesn't switch profiles. From a controller never tested, only
/// the heartbeat: the rest may have another format.
pub fn read_snapshot(ds: Option<&Session>) -> Result<Found> {
    let found = talk(ds, |ctl| {
        let hb = ctl.heartbeat()?;
        let model = model::identify(hb.device_type);
        match model.card {
            Some(card) => Ok(Found::Ready(Box::new(snapshot(ctl, hb, model, card)?))),
            None => Ok(Found::Untested(Untested { model, battery: Battery::from_heartbeat(hb.battery), connect_type: hb.connect_type, firmware: hb.firmware })),
        }
    })?;
    if let (Some(ds), Found::Ready(snapshot)) = (ds, &found) {
        if let Some(profile) = snapshot.active_profile() {
            ds.set_profile(profile.slot, &profile.raw)?;
        }
    }
    Ok(found)
}

fn snapshot(ctl: &Controller, hb: HeartbeatInfo, model: &'static Model, card: &'static Card) -> Result<DeviceSnapshot> {
    let settings = ctl.settings()?;
    let slots = ctl.slots()?;
    let active = slots.active;
    let block = ctl.read_profiles(&[active], active, |_, _| {})?.remove(0);
    let mut profiles: [Option<Profile>; SLOTS] = Default::default();
    profiles[active as usize] = profile::parse(active, &block).ok();
    Ok(DeviceSnapshot {
        device_type: hb.device_type,
        model,
        card,
        firmware: hb.firmware,
        connect_type: hb.connect_type,
        battery: Battery::from_heartbeat(hb.battery),
        settings,
        slots,
        profiles,
    })
}

/// Are the controller and the dock on Windows' device list? It doesn't talk to them: it only looks at the
/// list. With the dongle, the controller's interfaces go away when it turns off or sleeps.
pub fn present() -> Present {
    HidApi::new().map(|api| fd_control::present(&api)).unwrap_or_default()
}

// ---- Dock ----

/// One conversation with the dock at a time. It is another device: it doesn't wait for the controller's turn.
static DOCK_TALK: Mutex<()> = Mutex::new(());

fn talk_to_dock<R>(work: impl FnOnce(&Dock) -> Result<R>) -> Result<R> {
    let _talk = DOCK_TALK.lock().unwrap_or_else(|p| p.into_inner());
    work(&Dock::open(&HidApi::new()?, false)?)
}

pub fn read_dock() -> Result<DockState> {
    talk_to_dock(Dock::state)
}

pub fn write_dock_led(led: &LedConfig) -> Result<DockState> {
    talk_to_dock(|dock| dock.write_led(led))
}

pub fn set_dock_option(setting: Setting, on: bool) -> Result<DockState> {
    talk_to_dock(|dock| dock.set(setting, on))
}


/// What changes by itself in the controller.
pub struct Status {
    pub battery: Battery,
    pub connect_type: u8,
    pub slots: Slots,
}

/// A light read that changes nothing in the controller. Also used to notice that the profile was switched
/// or saved elsewhere (Fn + letter, Space Station) and that the cable was plugged in or out.
pub fn read_status() -> Result<Status> {
    let _talk = exclusive();
    let api = HidApi::new()?;
    let ctl = Controller::open(&api, false)?;
    let hb = ctl.heartbeat()?;
    Ok(Status { battery: Battery::from_heartbeat(hb.battery), connect_type: hb.connect_type, slots: ctl.slots()? })
}

/// Turns a device setting on or off and reads them all again.
pub fn set_option(option: Toggle, on: bool, ds: Option<&Session>) -> Result<DeviceSettings> {
    talk(ds, |ctl| ctl.set_option(option, on))
}

/// Uploads a picture to the screen, with the controller on the cable. It takes from seconds to a minute, and the
/// controller restarts at the end. `progress` gets the stage and how much is done, in %.
pub fn send_screen(clip: &Clip, progress: impl Fn(Stage, u8)) -> Result<()> {
    let _talk = exclusive();
    Controller::open(&HidApi::new()?, false)?.upload_screen(clip, &mut |stage, done, total| progress(stage, percent(stage, done, total)))
}

/// Erasing takes about 40% of the time; writing, the rest.
fn percent(stage: Stage, done: usize, total: usize) -> u8 {
    let part = |from: usize, size: usize| (from + size * done / total.max(1)) as u8;
    match stage {
        Stage::Waiting => 0,
        Stage::Erasing => part(0, 40),
        Stage::Writing => part(40, 60),
        Stage::Finishing => 100,
    }
}

/// Turns DualSense Mode on, after the conversation in progress (if any) ends.
pub fn start_ds_mode() -> Result<DsMode> {
    let _talk = exclusive();
    DsMode::start(&HidApi::new()?, Config { backend: Backend::Usbip, ..Config::default() })
}

/// Installs the driver of DualSense Mode. The USB devices stop for a moment, so nobody talks to the controller or the dock meanwhile.
pub fn install_driver() -> Result<()> {
    let _talk = exclusive();
    let _dock = DOCK_TALK.lock();
    driver::install()
}

/// Turns DualSense Mode off, after the conversation in progress (if any) ends.
pub fn stop_ds_mode(mode: DsMode) -> Result<()> {
    let _talk = exclusive();
    mode.stop().map(drop)
}

/// Records the presses of a macro until `stop` (or the limit). `live` follows the recording: the
/// last packet and the presses.
pub fn capture_macro(max_presses: usize, stop: &AtomicBool, live: &Mutex<(Option<RawInput>, Vec<Press>)>) -> Result<Vec<Press>> {
    let _talk = exclusive();
    let ctl = Controller::open(&HidApi::new()?, false)?;
    ctl.capture_macro(max_presses, stop, |raw, presses| {
        *live.lock().unwrap_or_else(|p| p.into_inner()) = (Some(*raw), presses.to_vec())
    })
}

/// What the live reading last saw.
#[derive(Default)]
pub struct Seen {
    pub input: Option<RawInput>,
    pub slots: Option<Slots>,
}

/// Follows sticks, triggers, buttons and the active profile in `latest` until `stop` or until another operation needs the controller.
pub fn watch_input(stop: &AtomicBool, latest: &Mutex<Seen>) -> Result<()> {
    let _talk = lock();
    let ctl = Controller::open(&HidApi::new()?, false)?;
    ctl.stream_input(
        || !stop.load(Ordering::Relaxed) && WAITING.load(Ordering::SeqCst) == 0,
        |packet| {
            let mut seen = latest.lock().unwrap_or_else(|p| p.into_inner());
            match packet {
                Live::Input(raw) => seen.input = Some(raw),
                Live::Slots(slots) => seen.slots = Some(slots),
            }
            true
        },
    )
}

/// Activates profile `slot` (0xA2) and reads its block. Reading the profile that is already active switches
/// nothing; the switch itself is the goal here.
pub fn activate_and_read(slot: u8, ds: Option<&Session>) -> Result<(Slots, Option<Profile>)> {
    let (slots, block) = talk(ds, |ctl| {
        ctl.activate(slot)?;
        Ok((ctl.slots()?, ctl.read_active(slot)?))
    })?;
    if let Some(ds) = ds {
        ds.set_profile(slot, &block)?;
    }
    Ok((slots, profile::parse(slot, &block).ok()))
}

/// Saves `target` to the active profile `slot`: first makes a backup of `base` (the profile as it
/// was) and then follows the safe sequence of `Controller::save_profile`. No backup, no save.
pub fn save_profile(slot: u8, version: u16, base: &[u8], attempts: &[Vec<u8>], target: &[u8], ds: Option<&Session>) -> Result<Saved, SaveFailure> {
    let _talk = exclusive();
    let kind = if attempts.is_empty() { FailureKind::Unchanged } else { FailureKind::Uncertain };
    backup::default_dir()
        .and_then(|dir| backup::save(&dir, slot, version, base))
        .map_err(|e| SaveFailure { kind, cause: SaveCause::Backup(e) })?;
    let ctl = HidApi::new()
        .map_err(anyhow::Error::from)
        .and_then(|api| Controller::open(&api, false))
        .map_err(|e| SaveFailure { kind, cause: SaveCause::Other(e) })?;
    let save = || ctl.save_profile(slot, base, attempts, target);
    let saved = match ds {
        Some(ds) => ds.pause_for(&ctl, save).map_err(|e| SaveFailure { kind, cause: SaveCause::Other(e) })??,
        None => save()?,
    };
    if let Some(ds) = ds {
        // It has just been saved and checked: it is a readable profile. The triggers belong to the game.
        let _ = ds.set_profile(slot, &saved.block);
        return Ok(saved);
    }
    // The trigger's new mode takes effect right away. It is already stored: if this
    // command gets lost, it counts the next time the profile is activated.
    if Hand::BOTH.iter().any(|&h| TriggerFeel::read(base, h) != TriggerFeel::read(target, h)) {
        let _ = ctl.apply_triggers(target);
    }
    Ok(saved)
}

/// Reads the 4 profiles and goes back to the active one. The controller's light changes meanwhile.
pub fn read_all_profiles(active: u8) -> Result<[Option<Profile>; SLOTS]> {
    let _talk = exclusive();
    let api = HidApi::new()?;
    let ctl = Controller::open(&api, false)?;
    let wanted: Vec<u8> = (0..SLOTS as u8).collect();
    let blocks = ctl.read_profiles(&wanted, active, |_, _| {})?;
    let mut profiles: [Option<Profile>; SLOTS] = Default::default();
    for (slot, block) in wanted.into_iter().zip(blocks) {
        profiles[slot as usize] = profile::parse(slot, &block).ok();
    }
    Ok(profiles)
}

/// Names nobody chose: the factory one (`配置N`, "configuration N") and the word "default" as
/// Space Station writes it in each language.
fn is_unnamed(name: &str) -> bool {
    name.is_empty() || name.starts_with("配置") || matches!(name, "Padrão" | "Default" | "默认")
}

/// Name to show; without a chosen one, "Profile N".
pub fn shown_name(slot: u8, name: &str) -> String {
    if is_unnamed(name) {
        (tr().profile_n)(slot + 1)
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_never_invents_percent() {
        assert_eq!(Battery::from_heartbeat(0x04).label(), None);
        assert_eq!(Battery::from_heartbeat(0x01).label(), Some(tr().low_battery));
        assert_eq!(Battery::from_heartbeat(0x13), Battery { level: 3, charging: true });
        assert!(Battery::from_heartbeat(0x01).is_low());
        assert!(!Battery::from_heartbeat(0x11).is_low());
    }

    #[test]
    fn factory_names_become_profile_n() {
        assert_eq!(shown_name(1, ""), "Profile 2");
        assert_eq!(shown_name(0, "Padrão"), "Profile 1");
        assert_eq!(shown_name(3, "配置4"), "Profile 4");
        assert_eq!(shown_name(0, "FPS"), "FPS");
    }

    #[test]
    fn upload_progress_never_goes_back() {
        let steps = [(Stage::Waiting, 0, 1), (Stage::Erasing, 0, 9), (Stage::Erasing, 8, 9), (Stage::Writing, 0, 900), (Stage::Writing, 899, 900), (Stage::Finishing, 1, 1)];
        assert_eq!(steps.map(|(s, d, t)| percent(s, d, t)), [0, 0, 35, 40, 99, 100]);
    }
}
