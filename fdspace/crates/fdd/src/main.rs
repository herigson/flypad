//! `fdd`: DualSense Mode for the Flydigi Apex 5, in the terminal.
//!
//! The engine is the `fd-dsmode` crate (the same the app uses). Here are only the
//! command line, Ctrl+C and the settings typed in the terminal (`live`).

mod live;

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use fd_dsmode::{Backend, Config, DsMode, ExtraMapping, ExtraTarget, PadKind};
use hidapi::HidApi;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(name = "fdd", about = "Presents a Flydigi Apex 5 as a DualSense (adaptive triggers), no telemetry")]
struct Args {
    /// Show each trigger effect the game sends and the mode sent to the controller
    #[arg(short, long)]
    verbose: bool,
    /// Which virtual DualSense to use
    #[arg(long, value_enum, default_value = "auto")]
    backend: BackendArg,
    /// Don't pass on the game's rumble
    #[arg(long)]
    no_rumble: bool,
    /// Don't turn the game's haptics into vibration (usbip backend only)
    #[arg(long)]
    no_haptics: bool,
    /// Virtual DualSense without its sound card (usbip only): no haptics. For diagnosing games that
    /// don't accept the complete device
    #[arg(long)]
    no_audio: bool,
    /// Strength of the haptics in the ordinary vibration (1.0 = proportional to the actuators' audio;
    /// calibrated against a real DualSense in RE Requiem)
    #[arg(long, default_value_t = 1.0)]
    haptics_gain: f32,
    /// Minimum gap between trigger commands, in ms
    #[arg(long, default_value_t = 10)]
    trigger_gap_ms: u64,
    /// Send the state of the triggers again every N ms, against wireless losses (0 = off)
    #[arg(long, default_value_t = 500)]
    refresh_ms: u64,
    /// The shot's kick: a pulse in the ordinary vibration when a gun's wall is passed, this strong
    /// (0-255; 0 = off). 60 was calibrated against a real DualSense in RE Requiem
    #[arg(long, default_value_t = 60)]
    shot_kick: u8,
    /// How long the kick lasts, in ms
    #[arg(long, default_value_t = 80)]
    shot_kick_ms: u32,
    /// Stop after N seconds (useful for tests)
    #[arg(long)]
    secs: Option<u64>,
    /// Folder of Flydigi's virtual driver (flydigi backend; default: its app's)
    #[arg(long)]
    driver_dir: Option<PathBuf>,
    /// Don't apply the remapping of the controller's active profile
    #[arg(long)]
    no_profile: bool,
    /// What the left back button does on the DualSense
    #[arg(long, value_enum, default_value = "none")]
    rear_left: ExtraArg,
    #[arg(long, value_enum, default_value = "none")]
    rear_right: ExtraArg,
    /// What the left top button (next to LT) does
    #[arg(long, value_enum, default_value = "none")]
    top_left: ExtraArg,
    #[arg(long, value_enum, default_value = "none")]
    top_right: ExtraArg,
}

#[derive(Clone, Copy, ValueEnum)]
enum BackendArg {
    /// usbip if its driver is installed, otherwise flydigi
    Auto,
    Usbip,
    Flydigi,
}

impl From<BackendArg> for Backend {
    fn from(a: BackendArg) -> Self {
        match a {
            BackendArg::Auto => Backend::Auto,
            BackendArg::Usbip => Backend::Usbip,
            BackendArg::Flydigi => Backend::Flydigi,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum ExtraArg {
    None,
    Touchpad,
    Mute,
    L3,
    R3,
    Ps,
}

impl From<ExtraArg> for ExtraTarget {
    fn from(a: ExtraArg) -> Self {
        match a {
            ExtraArg::None => ExtraTarget::None,
            ExtraArg::Touchpad => ExtraTarget::Touchpad,
            ExtraArg::Mute => ExtraTarget::Mute,
            ExtraArg::L3 => ExtraTarget::L3,
            ExtraArg::R3 => ExtraTarget::R3,
            ExtraArg::Ps => ExtraTarget::Ps,
        }
    }
}

impl Args {
    fn config(&self) -> Config {
        Config {
            backend: self.backend.into(),
            flydigi_driver_dir: self.driver_dir.clone(),
            audio: !self.no_audio,
            rumble: !self.no_rumble,
            haptics_gain: if self.no_haptics { 0.0 } else { self.haptics_gain },
            kick_level: self.shot_kick,
            kick_ms: self.shot_kick_ms,
            trigger_gap: Duration::from_millis(self.trigger_gap_ms),
            refresh: (self.refresh_ms > 0).then(|| Duration::from_millis(self.refresh_ms)),
            extra: ExtraMapping {
                rear_left: self.rear_left.into(),
                rear_right: self.rear_right.into(),
                top_left: self.top_left.into(),
                top_right: self.top_right.into(),
            },
            follow_profile: !self.no_profile,
            verbose: self.verbose,
            ..Config::default()
        }
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let stop_requested = Arc::new(AtomicBool::new(false));
    {
        let s = stop_requested.clone();
        ctrlc::set_handler(move || s.store(true, Ordering::Relaxed)).context("setting up Ctrl+C")?;
    }
    let deadline = args.secs.map(|s| Instant::now() + Duration::from_secs(s));

    let api = HidApi::new()?;
    let mode = DsMode::start(&api, args.config())?;
    let c = mode.controller();
    println!("Controller: {} ({}), firmware {}, {}", c.name, c.code, c.firmware.as_deref().unwrap_or("?"), fd_proto::controller::connect_name(c.connect_type));
    let pad = match mode.pad_kind() {
        PadKind::UsbipFull => "usbip-win2 (complete: battery and haptics)",
        PadKind::UsbipNoAudio => "usbip-win2 without audio (battery, no haptics)",
        PadKind::Flydigi => "Flydigi's driver (no battery, no haptics)",
    };
    println!("Virtual DualSense created: {pad}.");
    println!("Ready: games now see a DualSense. Ctrl+C to quit.");
    println!("Live settings: type h <haptics strength>, c <kick strength>, cm <kick ms> or ? and Enter.");
    println!("[live] {}", mode.tuning().summary());
    live::spawn_console(mode.tuning().clone());

    let mut last_report = Instant::now();
    while mode.is_running() && !stop_requested.load(Ordering::Relaxed) && deadline.map_or(true, |d| Instant::now() < d) {
        std::thread::sleep(Duration::from_millis(100));
        if last_report.elapsed() > Duration::from_secs(10) {
            let s = mode.stats();
            eprintln!("[input] {} packets received, {} sent to the DS5", s.packets, s.sent);
            last_report = Instant::now();
        }
    }

    println!("\nStopping...");
    let stats = mode.stop()?;
    println!("Virtual DualSense removed. The controller is back to normal.");
    println!("{} input packets, {} sent to the DS5.", stats.packets, stats.sent);
    Ok(())
}
