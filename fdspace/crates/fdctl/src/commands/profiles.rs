//! `fdctl profiles`: reads (read only) the device settings and the 4 profiles stored in the controller.
//!
//! Without `--profile`, a summary of each one; with `--profile N`, one in detail.
//! Reading a profile makes it active on the Apex 5; at the end, the command goes back to the one that was active.
//! `--out FOLDER` saves the raw block of each profile read (`profile-N.bin`), to compare
//! before and after changing something: that is how the format was confirmed.

use anyhow::Result;
use clap::Args;
use fd_control::Controller;
use fd_proto::profile::gyro::Activation;
use fd_proto::profile::{self, keys, macros, sticks, triggers, Profile};
use fd_proto::settings::{self, DeviceSettings};
use hidapi::HidApi;
use std::path::PathBuf;

#[derive(Args)]
pub struct ProfilesArgs {
    /// Show only this profile (1-4), in detail
    #[arg(long = "profile")]
    slot: Option<u8>,
    /// Folder where to save the raw block of each profile read
    #[arg(long = "out")]
    save: Option<PathBuf>,
}

/// On a controller without a card, every one the Apex 5's format has, to help writing that card.
const ALL_BUTTONS: [u8; 32] = {
    let mut all = [0; 32];
    let mut i = 0;
    while i < 32 {
        all[i] = i as u8;
        i += 1;
    }
    all
};

pub fn run(api: &HidApi, verbose: bool, args: ProfilesArgs) -> Result<()> {
    let ctl = Controller::open(api, verbose)?;
    let model = ctl.model()?;
    let buttons = model.card.map_or(&ALL_BUTTONS[..], |card| card.keys);
    if model.card.is_none() {
        println!("The {} was never tested: what follows is read as if it were an Apex 5, and may be wrong.\n", model.name);
    }
    print_settings(&ctl.settings()?);

    let slots = ctl.slots()?;
    println!("\nActive profile: {} (versions: {:04X} {:04X} {:04X} {:04X})", slots.active + 1, slots.versions[0], slots.versions[1], slots.versions[2], slots.versions[3]);

    let wanted: Vec<u8> = match args.slot {
        Some(n) if (1..=4).contains(&n) => vec![n - 1],
        Some(n) => anyhow::bail!("there is no profile {n} (use 1 to 4)"),
        None => (0..profile::SLOTS as u8).collect(),
    };
    if let Some(dir) = &args.save {
        std::fs::create_dir_all(dir)?;
    }
    let blocks = ctl.read_profiles(&wanted, slots.active, |_, _| {})?;
    for (slot, raw) in wanted.into_iter().zip(blocks) {
        if let Some(dir) = &args.save {
            let path = dir.join(format!("profile-{}.bin", slot + 1));
            std::fs::write(&path, &raw)?;
            println!("(raw block saved in {})", path.display());
        }
        match profile::parse(slot, &raw) {
            Ok(p) if args.slot.is_some() => print_detail(&p, slot == slots.active, buttons),
            Ok(p) => print_summary(&p, slot == slots.active, buttons),
            Err(e) => println!("\nProfile {}: {e} ({} bytes)", slot + 1, raw.len()),
        }
    }
    Ok(())
}

fn on_off(f: settings::Feature) -> &'static str {
    match (f.available, f.enabled) {
        (false, _) => "not present",
        (true, true) => "on",
        (true, false) => "off",
    }
}

fn print_settings(s: &DeviceSettings) {
    println!("Device settings");
    let rate = match (s.report_rate, settings::report_rate_hz(s.report_rate)) {
        (0, _) => "not adjustable on this device".to_string(),
        (_, Some(hz)) => format!("{hz} Hz"),
        (raw, None) => format!("? ({raw})"),
    };
    println!("  report rate            {rate}");
    println!("  sleep after            {}", settings::sleep_name(s.sleep_time));
    println!("  stick precision        {}", settings::precision_name(s.precision));
    println!("  sensitivity            {} ({})", settings::sensitivity_name(s.sensitivity), s.sensitivity);
    for (name, f) in [
        ("quick profile switch", s.quick_switch),
        ("Home as Xbox", s.xbox_home),
        ("stick debounce", s.stick_debounce),
        ("auto calibration", s.auto_calibration),
        ("rebound", s.rebound),
        ("gyro debounce", s.motion_debounce),
        ("mapping switch", s.mapping_switch),
        ("status bar always on", s.status_bar_always_on),
        ("screen animation", s.screen_animation),
        ("audio", s.audio),
    ] {
        println!("  {name:<22} {}", on_off(f));
    }
}

fn print_summary(p: &Profile, active: bool, buttons: &[u8]) {
    println!("\nProfile {}{}: \"{}\"  (protocol 0x{:04X}, {} bytes)", p.slot + 1, if active { " [active]" } else { "" }, p.name, p.proto, p.raw.len());
    let r = keys::remapped(&p.keys, buttons);
    println!("  remapped buttons: {}", if r.is_empty() { "none".into() } else { r.join(", ") });
    println!("  macros: {}   gyro: {}", p.macros.len(), p.gyro.target.name());
    println!("  sticks: left {}; right {}", stick_brief(&p.left_stick), stick_brief(&p.right_stick));
    println!(
        "  triggers: LT {}, RT {}; grip vibration {}",
        triggers::kind_name(p.triggers.left.travel.kind),
        triggers::kind_name(p.triggers.right.travel.kind),
        if p.grip.enabled { "on" } else { "off" }
    );
}

/// A stick in short: the edge (extra area) when there is one; otherwise the end of the old curve.
fn stick_brief(s: &sticks::Stick) -> String {
    let limit = match s.edge {
        Some(edge) => format!("edge {edge:+}"),
        None => format!("end {:+}", s.end),
    };
    format!("curve {}, center {:+}, {limit}", sticks::curve_name(s.curve), s.center)
}

fn print_stick(name: &str, s: &sticks::Stick) {
    println!("  {name}: curve {} ({}), center {:+}, old end {:+}, points {:?} {:?}", sticks::curve_name(s.curve), s.curve, s.center, s.end, s.point1, s.point2);
    if let (Some(points), Some(circ), Some(edge)) = (s.curve_points, s.circularity, s.edge) {
        println!("    sampled curve {points:?}, {}, edge {edge:+}", if circ == 1 { "circular" } else { "square" });
    }
}

fn print_trigger(name: &str, t: &triggers::Trigger) {
    let tr = &t.travel;
    println!("  {name}: {} (kind {}), zero {}, end {}, points {:?} {:?}", triggers::kind_name(tr.kind), tr.kind, tr.zero, tr.end, tr.point1, tr.point2);
    let a = &t.adaptive;
    println!("    adaptive: mode {}, bind {}/{}/{} {:?}, border {}, parameters {:?}", a.mode, a.bind_kind, a.bind_filter, a.bind_scale, a.bind_params, a.mixed_border, a.params);
    let (l, m) = (&t.vibration.linear, &t.vibration.micro);
    println!("    linear vibration {}–{} (scale {}), micro {}–{} (scale {})", l.min, l.max, l.scale, m.min, m.max, m.scale);
}

fn print_detail(p: &Profile, active: bool, buttons: &[u8]) {
    print_summary(p, active, buttons);
    println!("\nButtons");
    for &k in buttons {
        if let Some(mapping) = p.keys.get(k as usize) {
            println!("  {:<10} {mapping:?}", keys::key_name(k));
        }
    }
    println!("\nSticks");
    print_stick("left", &p.left_stick);
    print_stick("right", &p.right_stick);
    println!("\nTriggers (trigger vibration {})", if p.triggers.vibration_enabled { "on" } else { "off" });
    print_trigger("LT", &p.triggers.left);
    print_trigger("RT", &p.triggers.right);
    let m = &p.gyro;
    let key = |k: Option<u8>| keys::key_name(k.unwrap_or(255));
    println!("\nGyro: {}, activation {}, buttons {} / {}, compensation {}, sensitivity {}",
        m.target.name(),
        if m.activation == Activation::Hold { "hold" } else { "press" },
        key(m.key),
        key(m.second_key),
        m.compensation,
        m.sensitivity);
    let g = &p.grip;
    println!("\nGrip vibration: {}; left {}–{} scale {}; right {}–{} scale {}",
        if g.enabled { "on" } else { "off" }, g.left.min, g.left.max, g.left.scale, g.right.min, g.right.max, g.right.scale);
    println!("\nMacros: {}", p.macros.len());
    for mac in &p.macros {
        println!("  {} ({}, interval {:?} ms): {} steps", keys::key_name(mac.key), macros::activation_name(mac.activation), mac.interval_ms, mac.steps.len());
        for s in &mac.steps {
            println!("    +{:>5} ms  {} {}", s.delay_ms, macros::event_name(s.event), keys::key_name(s.key));
        }
    }
}
