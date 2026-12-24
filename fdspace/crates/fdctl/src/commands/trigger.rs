//! `trigger`: applies one of the firmware's own modes directly.

use anyhow::Result;
use clap::ValueEnum;
use fd_hid::Dev;
use fd_proto::controller::{self, Side, TriggerMode};
use fd_proto::device::DeviceKind;
use hidapi::HidApi;
use std::time::Duration;

#[derive(clap::Args)]
pub struct TriggerArgs {
    mode: ModeArg,
    #[arg(long, value_enum, default_value = "both")]
    side: SideArg,
    /// Where the effect starts along the trigger's travel (0-255)
    #[arg(long, default_value_t = 0)]
    stroke: u8,
    #[arg(long, default_value_t = 100)]
    resistance: u8,
    #[arg(long, default_value_t = 100)]
    strength: u8,
    #[arg(long, default_value_t = 50)]
    pressure: u8,
    #[arg(long, default_value_t = 20)]
    frequency: u8,
    /// End of the recoil (recoil mode)
    #[arg(long, default_value_t = 100)]
    recoil_stroke: u8,
    #[arg(long)]
    match_stroke: bool,
    /// Store it in the controller (without this it is only a preview)
    #[arg(long)]
    apply: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Off,
    Race,
    Sniper,
    Recoil,
    Lock,
    Vibration,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum SideArg {
    Left,
    Right,
    Both,
}

impl From<SideArg> for Side {
    fn from(s: SideArg) -> Self {
        match s {
            SideArg::Left => Side::Left,
            SideArg::Right => Side::Right,
            SideArg::Both => Side::Both,
        }
    }
}

pub fn run(api: &HidApi, v: bool, a: TriggerArgs) -> Result<()> {
    let m = a.match_stroke;
    let mode = match a.mode {
        ModeArg::Off => TriggerMode::Off,
        ModeArg::Race => TriggerMode::Race { stroke: a.stroke, resistance: a.resistance, match_stroke: m },
        ModeArg::Sniper => TriggerMode::Sniper {
            stroke: a.stroke, pressure: a.pressure, strength: a.strength, frequency: a.frequency, match_stroke: m,
        },
        ModeArg::Recoil => TriggerMode::Recoil {
            stroke: a.stroke, recoil_stroke: a.recoil_stroke, strength: a.strength, match_stroke: m,
        },
        ModeArg::Lock => TriggerMode::Lock { stroke: a.stroke, strength: a.strength, match_stroke: m },
        ModeArg::Vibration => TriggerMode::Vibration {
            stroke: a.stroke, pressure: a.pressure, strength: a.strength, frequency: a.frequency, match_stroke: m,
        },
    };
    let side = Side::from(a.side);
    let dev = Dev::open(api, DeviceKind::Controller, v)?;
    send_trigger(&dev, mode, side, a.apply)?;
    println!("Sent: {mode:?} side {side:?}{}", if a.apply { " (stored)" } else { " (preview)" });
    Ok(())
}

/// Sends a trigger mode. `Side::Both` becomes two commands 100 ms apart:
/// the firmware doesn't apply `side = 3` (tested).
pub fn send_trigger(dev: &Dev, mode: TriggerMode, side: Side, apply: bool) -> Result<()> {
    if side == Side::Both {
        dev.send(controller::force_trigger(mode, Side::Left, apply))?;
        std::thread::sleep(Duration::from_millis(100));
        dev.send(controller::force_trigger(mode, Side::Right, apply))?;
    } else {
        dev.send(controller::force_trigger(mode, side, apply))?;
    }
    Ok(())
}
