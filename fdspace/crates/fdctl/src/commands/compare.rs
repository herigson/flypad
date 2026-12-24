//! `compare`: side-by-side calibration.
//!
//! Builds a DualSense effect, applies it to the **real DualSense** (over USB, output report 0x02)
//! and its translation to the **Apex 5**. You press one trigger with each hand and compare.
//! The `--apex-*` options override the translated value, to find the number that feels like the DS5;
//! those numbers become the table in `fd_proto::ds5::Calibration`.
//!
//! Needs the DualSense on a USB cable (Bluetooth uses another format) and Steam closed
//! (Steam also writes to the DualSense and undoes the effect).

use super::trigger::{send_trigger, SideArg};
use anyhow::{Context, Result};
use clap::ValueEnum;
use fd_hid::Dev;
use fd_proto::controller::{Side, TriggerMode};
use fd_proto::device::DeviceKind;
use fd_proto::ds5::{translate, usb_output_report, Calibration, TriggerEffect};
use hidapi::HidApi;

#[derive(clap::Args)]
pub struct CompareArgs {
    effect: EffectArg,
    /// Start zone on the DualSense (0-9)
    #[arg(long, default_value_t = 4)]
    start: u8,
    /// End zone (weapon), 0-9
    #[arg(long, default_value_t = 8)]
    end: u8,
    /// Strength / amplitude on the DualSense (1-8)
    #[arg(long, default_value_t = 1)]
    strength: u8,
    /// Frequency (vibration), in Hz
    #[arg(long, default_value_t = 30)]
    frequency: u8,
    #[arg(long, value_enum, default_value = "right")]
    side: SideArg,
    /// Override the strength sent to the Apex (0-255)
    #[arg(long)]
    apex_strength: Option<u8>,
    /// Override the start position on the Apex (0-255)
    #[arg(long)]
    apex_stroke: Option<u8>,
    /// Override the end position on the Apex (weapon/recoil, 0-255)
    #[arg(long)]
    apex_end: Option<u8>,
    /// Use another of the Apex's modes (same position and strength), to compare how they feel
    #[arg(long, value_enum)]
    apex_mode: Option<ApexModeArg>,
}

#[derive(Clone, Copy, ValueEnum)]
enum ApexModeArg {
    /// Steady resistance from the start on
    Race,
    /// Resistance up to the end, then a kick
    Recoil,
    /// Locks at the start
    Lock,
}

#[derive(Clone, Copy, ValueEnum)]
enum EffectArg {
    Off,
    /// Steady resistance from `start` on
    Feedback,
    /// Resistance from `start` to `end`, which then snaps (a gun's trigger)
    Weapon,
    /// Vibration from `start` on
    Vibration,
}

pub fn run(api: &HidApi, v: bool, a: CompareArgs) -> Result<()> {
    let effect = build_effect(&a);
    let side = Side::from(a.side);

    // 1. Real DualSense
    let ds = Dev::open(api, DeviceKind::DualSense, v)
        .context("no DualSense found: connect it with a USB cable (and close Steam)")?;
    let (right, left) = match side {
        Side::Right => (Some(&effect), None),
        Side::Left => (None, Some(&effect)),
        Side::Both => (Some(&effect), Some(&effect)),
    };
    ds.write_report(&usb_output_report(right, left))?;

    // 2. Apex 5, with the current translation and the manual overrides
    let translated = translate(&effect, &Calibration::default());
    let mode = apply_overrides(translated, &a);
    let apex = Dev::open(api, DeviceKind::Controller, v)?;
    send_trigger(&apex, mode, side, false)?;

    println!("DualSense : {effect:?}");
    println!("Apex 5    : {mode:?}");
    if mode != translated {
        println!("            (the usual translation would be {translated:?})");
    }
    println!("Press both and compare. To turn it off: fdctl compare off --side both");
    Ok(())
}

fn build_effect(a: &CompareArgs) -> TriggerEffect {
    // zones from `start` to the end of the travel, all equally strong
    let from_start = |v: u8| {
        let mut zones = [0u8; 10];
        for z in a.start.min(9) as usize..10 {
            zones[z] = v.clamp(1, 8);
        }
        zones
    };
    match a.effect {
        EffectArg::Off => TriggerEffect::Off,
        EffectArg::Feedback => TriggerEffect::Feedback { forces: from_start(a.strength) },
        EffectArg::Weapon => TriggerEffect::Weapon {
            start: a.start.min(8),
            end: a.end.clamp(a.start.min(8) + 1, 9),
            strength: a.strength.clamp(1, 8),
        },
        EffectArg::Vibration => TriggerEffect::Vibration { amplitudes: from_start(a.strength), frequency: a.frequency },
    }
}

fn apply_overrides(mode: TriggerMode, a: &CompareArgs) -> TriggerMode {
    let mode = match a.apex_mode {
        Some(m) => change_mode(mode, m),
        None => mode,
    };
    match mode {
        TriggerMode::Race { stroke, resistance, match_stroke } => TriggerMode::Race {
            stroke: a.apex_stroke.unwrap_or(stroke),
            resistance: a.apex_strength.unwrap_or(resistance),
            match_stroke,
        },
        TriggerMode::Recoil { stroke, recoil_stroke, strength, match_stroke } => TriggerMode::Recoil {
            stroke: a.apex_stroke.unwrap_or(stroke),
            recoil_stroke: a.apex_end.unwrap_or(recoil_stroke),
            strength: a.apex_strength.unwrap_or(strength),
            match_stroke,
        },
        TriggerMode::Sniper { stroke, pressure, strength, frequency, match_stroke } => TriggerMode::Sniper {
            stroke: a.apex_stroke.unwrap_or(stroke),
            pressure,
            strength: a.apex_strength.unwrap_or(strength),
            frequency,
            match_stroke,
        },
        TriggerMode::Lock { stroke, strength, match_stroke } => TriggerMode::Lock {
            stroke: a.apex_stroke.unwrap_or(stroke),
            strength: a.apex_strength.unwrap_or(strength),
            match_stroke,
        },
        other => other,
    }
}

/// Changes the mode, keeping the translation's start, end and strength.
fn change_mode(mode: TriggerMode, to: ApexModeArg) -> TriggerMode {
    let (stroke, end, strength) = match mode {
        TriggerMode::Race { stroke, resistance, .. } => (stroke, 255, resistance),
        TriggerMode::Recoil { stroke, recoil_stroke, strength, .. } => (stroke, recoil_stroke, strength),
        TriggerMode::Lock { stroke, strength, .. } => (stroke, 255, strength),
        TriggerMode::Sniper { stroke, strength, .. } => (stroke, 255, strength),
        other => return other,
    };
    match to {
        ApexModeArg::Race => TriggerMode::Race { stroke, resistance: strength, match_stroke: false },
        ApexModeArg::Recoil => TriggerMode::Recoil { stroke, recoil_stroke: end, strength, match_stroke: false },
        ApexModeArg::Lock => TriggerMode::Lock { stroke, strength, match_stroke: false },
    }
}
