//! The engine of **DualSense Mode** for the Apex 5: the game sees a DualSense; the Apex gets the trigger
//! effects, the vibration and the haptics. Used by `fdd` (terminal) and by the desktop app.
//!
//! Usage:
//!
//! ```no_run
//! # fn main() -> anyhow::Result<()> {
//! let api = hidapi::HidApi::new()?;
//! let mode = fd_dsmode::DsMode::start(&api, fd_dsmode::Config::default())?;
//! mode.tuning().set_kick_level(40);      // live setting
//! let stats = mode.stop()?;              // undoes everything
//! # Ok(()) }
//! ```
//!
//! Sequence:
//! 1. checks the controller (heartbeat);
//! 2. creates the virtual DualSense ([`virtual_pad`]: complete usbip-win2 or Flydigi's driver);
//! 3. turns raw data mode on and the controller's XInput off (the Xbox device still exists,
//!    but idle; games use the DualSense);
//! 4. two threads: `input_pump` (controller → DS5) and `output_worker` (game → controller);
//! 5. [`DsMode::stop`] (or dropping the `DsMode`) undoes everything, in the opposite order.
//!
//! Why the Xbox interface isn't hidden: when tested,
//! Windows only accepted disabling it "at the next restart" and then refused to enable it again until the
//! device was reconnected. Leaving the Xbox device idle is safer. See docs/04-adaptive-triggers.md.
//!
//! The mode **never turns on by itself**: only the person calls `start` (a principle of the product).

mod error;
mod input_pump;
mod output_worker;
mod profile_keys;
mod session;
mod shot_kick;
mod tuning;
mod vibration;
mod virtual_pad;

pub use fd_proto::ds5::{Calibration, ExtraMapping, ExtraTarget};
pub use tuning::{Tuning, HAPTICS_GAIN_MAX, KICK_MS_RANGE};
pub use error::DsError;
pub use session::Session;
pub use virtual_pad::{Backend, PadKind};
/// Is the usbip-win2 driver, which the complete virtual DualSense needs, installed and working?
pub use fd_usbds5::available as driver_available;

use anyhow::{bail, Context, Result};
use fd_control::Controller;
use fd_hid::Dev;
use fd_proto::controller::{self, Side, TriggerMode};
use fd_proto::device::DeviceKind;
use fd_proto::model::{self, Card};
use fd_proto::ds5::Battery;
use fd_proto::frame::Ack;
use hidapi::HidApi;
use shot_kick::Walls;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use virtual_pad::VirtualPad;

/// Options fixed for a session (the ones that can change live are in [`Tuning`]).
#[derive(Debug, Clone)]
pub struct Config {
    pub backend: Backend,
    /// Folder of Flydigi's virtual driver (flydigi backend); `None` = where its app installs it.
    pub flydigi_driver_dir: Option<PathBuf>,
    /// With usbip, include the sound card (haptics). `false` = HID-only DualSense (for diagnosis).
    pub audio: bool,
    /// Pass the game's rumble on to the grip motors.
    pub rumble: bool,
    /// Starting values of [`Tuning`]. Calibrated against a real DualSense in RE Requiem:
    /// haptics 1.0, kick 60 for 80 ms.
    pub haptics_gain: f32,
    pub kick_level: u8,
    pub kick_ms: u32,
    /// Minimum gap between trigger commands.
    pub trigger_gap: Duration,
    /// Send the state of the triggers again from time to time, against wireless losses.
    pub refresh: Option<Duration>,
    /// What the extra buttons (M1–M4) do on the DualSense.
    pub extra: ExtraMapping,
    /// Apply the active profile's remapping (in raw mode the controller doesn't).
    pub follow_profile: bool,
    pub calibration: Calibration,
    /// Show each effect received and each command sent (on stderr).
    pub verbose: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            backend: Backend::Auto,
            flydigi_driver_dir: None,
            audio: true,
            rumble: true,
            haptics_gain: 1.0,
            kick_level: 60,
            kick_ms: 80,
            trigger_gap: Duration::from_millis(10),
            refresh: Some(Duration::from_millis(500)),
            extra: ExtraMapping::default(),
            follow_profile: true,
            calibration: Calibration::default(),
            verbose: false,
        }
    }
}

/// The controller checked at the start.
#[derive(Debug, Clone)]
pub struct ControllerInfo {
    pub name: &'static str,
    pub code: &'static str,
    pub card: &'static Card,
    pub firmware: Option<String>,
    /// The heartbeat's connection type (`fd_proto::controller::connect_name`).
    pub connect_type: u8,
    pub battery: Battery,
}

/// The session's counters.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    /// Input packets received from the controller.
    pub packets: u64,
    /// Reports sent to the virtual DualSense (only when something changed).
    pub sent: u64,
}

/// Counters shared with the input thread.
#[derive(Default)]
struct Counters {
    packets: AtomicU64,
    sent: AtomicU64,
}

/// A running session of DualSense Mode.
pub struct DsMode {
    running: Arc<AtomicBool>,
    tuning: Arc<Tuning>,
    counters: Arc<Counters>,
    controller: ControllerInfo,
    pad_kind: PadKind,
    session: Session,
    /// The input thread creates, uses and drops the virtual DualSense (the one from Flydigi's driver can't
    /// change threads). It only drops it after the signal in `release`.
    input: Option<JoinHandle<Result<()>>>,
    release: Option<Sender<()>>,
    /// The output thread owns the writing connection and returns it at the end, for the cleanup.
    output: Option<JoinHandle<Dev>>,
}

/// What the input thread reports after creating the virtual DualSense.
struct PadReady {
    kind: PadKind,
    haptics: Option<Arc<fd_usbds5::HapticsMeter>>,
    output_reports: Receiver<Vec<u8>>,
}

impl DsMode {
    /// Turns the mode on. If something fails halfway, what was already done is undone before returning.
    pub fn start(api: &HidApi, config: Config) -> Result<DsMode> {
        // Two connections to the same interface: one only reads (input), the other only writes (output).
        let reader = Dev::open(api, DeviceKind::Controller, false)?;
        let writer = Dev::open(api, DeviceKind::Controller, false)?;

        // 1. Controller
        let controller = check_controller(&writer)?;
        // The profile is read now: after raw mode is on, the input packets would get in the way.
        let profile = if config.follow_profile { Some(profile_keys::read(&writer).context("reading the active profile")?) } else { None };

        let running = Arc::new(AtomicBool::new(true));
        let session = Session::new(running.clone(), config.extra, profile);
        let tuning = Arc::new(Tuning::new(config.haptics_gain, config.kick_level, config.kick_ms));
        let counters = Arc::new(Counters::default());
        // Kick: the two threads share the walls; the input tells the output through a channel.
        // Always on underneath: with strength 0, the output ignores the signal.
        let walls = Arc::new(Walls::default());
        let (kick_tx, kick_rx) = mpsc::channel();

        // 2. Virtual DualSense, created on the input thread (which keeps it until the end).
        let (ready_tx, ready_rx) = mpsc::channel::<Result<PadReady>>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let input = {
            let running = running.clone();
            let counters = counters.clone();
            let session = session.clone();
            let extra = config.extra;
            let kick = input_pump::KickSink { walls: walls.clone(), events: kick_tx };
            let driver_dir = fd_vds5::driver_dir(config.flydigi_driver_dir.clone());
            let (backend, battery, audio) = (config.backend, controller.battery, config.audio);
            std::thread::Builder::new().name("ds-input".into()).spawn(move || -> Result<()> {
                let (mut pad, output_reports) = match VirtualPad::create(backend, &driver_dir, battery, audio) {
                    Ok(created) => created,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return Ok(());
                    }
                };
                let ready = PadReady { kind: pad.kind(), haptics: pad.haptics(), output_reports };
                if ready_tx.send(Ok(ready)).is_err() {
                    return Ok(());
                }
                let result = input_pump::run(&reader, &mut pad, &session, &extra, kick, &counters, &running);
                // If the input stops (e.g. controller disconnected), the output stops too.
                running.store(false, Ordering::Relaxed);
                // The virtual DualSense only goes away after the controller is back to normal.
                let _ = release_rx.recv();
                drop(pad);
                result
            })?
        };
        let ready = match ready_rx.recv() {
            Ok(Ok(ready)) => ready,
            Ok(Err(e)) => {
                let _ = input.join();
                return Err(e);
            }
            Err(_) => bail!("the input thread ended before creating the virtual DualSense"),
        };
        let pad_kind = ready.kind;

        // 3. Raw mode on, the controller's XInput off. If it fails, undo step 2.
        let raw_mode = writer.request(controller::enable_raw_data(Some(false), Some(true), None, None, None), |_| true);
        if let Err(e) = raw_mode {
            running.store(false, Ordering::Relaxed);
            let _ = release_tx.send(());
            let _ = input.join();
            return Err(e.context("the controller didn't accept raw data mode"));
        }

        // 4. Output thread (game -> controller)
        let output = {
            let running = running.clone();
            let session = session.clone();
            let opts = output_worker::Options {
                trigger_gap: config.trigger_gap,
                rumble: config.rumble,
                verbose: config.verbose,
                calibration: config.calibration,
                refresh: config.refresh,
                tuning: tuning.clone(),
            };
            let inputs = output_worker::Inputs {
                reports: ready.output_reports,
                kick: output_worker::KickSource { walls, events: kick_rx },
                haptics: ready.haptics,
            };
            // `spawn` failing here is extremely rare; even so the `DsMode` built below would take care
            // of the cleanup, so the error is only passed on after building it.
            std::thread::Builder::new().name("ds-output".into()).spawn(move || {
                output_worker::run(&writer, inputs, &opts, &session, &running);
                writer
            })
        };

        let mut mode = DsMode {
            running,
            tuning,
            counters,
            controller,
            pad_kind,
            session,
            input: Some(input),
            release: Some(release_tx),
            output: None,
        };
        match output {
            Ok(handle) => mode.output = Some(handle),
            // Without the output thread the writing connection is lost; dropping `mode` stops the
            // input and removes the virtual DualSense. Raw mode stays on: `fdctl reset` fixes that.
            Err(e) => return Err(anyhow::Error::from(e).context("could not start the output thread; use `fdctl reset`")),
        }
        Ok(mode)
    }

    /// Live settings (haptics, kick).
    pub fn tuning(&self) -> &Arc<Tuning> {
        &self.tuning
    }

    pub fn controller(&self) -> &ControllerInfo {
        &self.controller
    }

    /// What can be done while the mode runs: see the sticks, change the profile, ask for a pause.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Which virtual DualSense is in use.
    pub fn pad_kind(&self) -> PadKind {
        self.pad_kind
    }

    pub fn stats(&self) -> Stats {
        Stats {
            packets: self.counters.packets.load(Ordering::Relaxed),
            sent: self.counters.sent.load(Ordering::Relaxed),
        }
    }

    /// `false` if the session stopped by itself (e.g. the controller disconnected). Call [`stop`](Self::stop)
    /// to clean up and find out why.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// Stops the threads, puts the controller back to normal and removes the virtual DualSense.
    /// Returns the input thread's error, if that is why it stopped.
    pub fn stop(mut self) -> Result<Stats> {
        self.shutdown()?;
        Ok(self.stats())
    }

    fn shutdown(&mut self) -> Result<()> {
        self.running.store(false, Ordering::Relaxed);
        let writer = self.output.take().map(|h| h.join());
        match writer {
            Some(Ok(writer)) => restore_controller(&writer, &self.session.profile_block()),
            Some(Err(_)) => eprintln!("[ds] the output thread panicked; use `fdctl reset`"),
            None => {}
        }
        // Only now may the input thread drop the virtual DualSense.
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        match self.input.take().map(|h| h.join()) {
            Some(Ok(result)) => result,
            Some(Err(_)) => bail!("the input thread panicked"),
            None => Ok(()),
        }
    }
}

impl Drop for DsMode {
    /// Makes sure of the cleanup even if the caller forgets `stop` (or panics).
    fn drop(&mut self) {
        if self.input.is_some() || self.output.is_some() {
            let _ = self.shutdown();
        }
    }
}

/// Checks that it is a tested controller and reads the battery, for the virtual DualSense to tell the game.
fn check_controller(dev: &Dev) -> Result<ControllerInfo> {
    let data = dev.request(controller::heartbeat(), |a| controller::parse_heartbeat(a).is_some())?;
    let hb = Ack::parse(&data).and_then(|a| controller::parse_heartbeat(&a)).context("invalid heartbeat")?;
    let model = model::identify(hb.device_type);
    let Some(card) = model.card else { bail!(DsError::UnsupportedController(model.name)) };
    Ok(ControllerInfo {
        name: model.name,
        code: model.code,
        card,
        firmware: hb.firmware.clone(),
        connect_type: hb.connect_type,
        battery: Battery::from_apex(hb.battery),
    })
}

/// Turns raw mode off, gives XInput back, releases the triggers (one side at a time) or puts them back in
/// the profile's modes, and stops the vibration.
fn restore_controller(dev: &Dev, profile_block: &[u8]) {
    let _ = dev.request(controller::enable_raw_data(Some(true), Some(false), None, None, None), |_| true);
    let _ = dev.send(controller::force_trigger(TriggerMode::Off, Side::Left, false));
    std::thread::sleep(Duration::from_millis(100));
    let _ = dev.send(controller::force_trigger(TriggerMode::Off, Side::Right, false));
    if !profile_block.is_empty() {
        std::thread::sleep(Duration::from_millis(100));
        let _ = Controller::with_transport(dev).apply_triggers(profile_block);
    }
    let _ = dev.send(controller::vibration(0, 0, 0, 0));
}
