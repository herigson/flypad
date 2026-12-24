//! `fdctl`: the command line tool for diagnosing, setting up and calibrating.
//!
//! This file only defines the command line and hands over. Each group of subcommands is in `commands/`:
//! a short function that opens the device with `fd_hid::Dev`, builds the packet with `fd_proto`
//! and shows the result. No state, no network.

mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};
use commands::{compare, device, dock, ds5, input, light, profile_write, profiles, rumble, screen, trigger};
use hidapi::HidApi;

#[derive(Parser)]
#[command(name = "fdctl", about = "Flydigi Apex 5 controller and dock from the command line, no telemetry")]
struct Cli {
    /// Show the bytes sent and received
    #[arg(short, long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List the connected Flydigi (and DualSense) HID interfaces
    List,
    /// The controller's model, firmware, battery and UID
    Info,
    /// Put the controller back to normal: raw mode off, XInput on, triggers and vibration cleared
    Reset,
    /// Apply one of the Apex 5's own adaptive trigger modes
    Trigger(trigger::TriggerArgs),
    /// Apply the same effect to a real DualSense (USB) and, translated, to the Apex 5, to compare them
    Compare(compare::CompareArgs),
    /// Test the Apex 5's vibration motors
    Rumble(rumble::RumbleArgs),
    /// Turn raw data mode on and show the reports that arrive
    Raw {
        /// Seconds to run
        #[arg(long, default_value_t = 5)]
        secs: u64,
        /// Show every report, not only the ones that changed
        #[arg(long)]
        all: bool,
    },
    /// Show the decoded state (buttons, sticks, triggers, gyro) live
    Watch {
        #[arg(long, default_value_t = 30)]
        secs: u64,
    },
    /// Read the device settings and the controller's 4 profiles (goes back to the active one at the end)
    #[command(name = "profiles")]
    Profiles(profiles::ProfilesArgs),
    /// Read the active profile's light (read only)
    #[command(name = "light")]
    Light,
    /// Switch the controller's active profile (lights and buttons change with it)
    #[command(name = "activate")]
    Activate {
        /// Profile (1-4)
        #[arg(long = "profile")]
        slot: u8,
    },
    /// Rename the active profile (makes a backup first; --save stores it in the controller)
    #[command(name = "rename")]
    Rename(profile_write::RenameArgs),
    /// Put the active profile back to a block saved before (--save stores it in the controller)
    #[command(name = "restore")]
    Restore(profile_write::RestoreArgs),
    /// Show the feature reports (calibration, firmware...) of each DualSense, real or virtual. Read only
    Ds5Features,
    /// Check a factory image for the controller's screen; with --send, upload it (over the cable)
    #[command(name = "screen")]
    Screen(screen::ScreenArgs),
    /// Dock commands
    Dock {
        #[command(subcommand)]
        cmd: dock::DockCmd,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let api = HidApi::new()?;
    let v = cli.verbose;
    match cli.cmd {
        Cmd::List => device::list(&api),
        Cmd::Info => device::info(&api, v),
        Cmd::Reset => device::reset(&api, v),
        Cmd::Trigger(a) => trigger::run(&api, v, a),
        Cmd::Compare(a) => compare::run(&api, v, a),
        Cmd::Rumble(a) => rumble::run(&api, v, a),
        Cmd::Raw { secs, all } => input::raw(&api, v, secs, all),
        Cmd::Watch { secs } => input::watch(&api, v, secs),
        Cmd::Profiles(a) => profiles::run(&api, v, a),
        Cmd::Light => light::run(&api, v),
        Cmd::Activate { slot } => profile_write::activate(&api, v, slot),
        Cmd::Rename(a) => profile_write::rename(&api, v, a),
        Cmd::Restore(a) => profile_write::restore(&api, v, a),
        Cmd::Ds5Features => ds5::run(&api),
        Cmd::Screen(a) => screen::run(&api, v, a),
        Cmd::Dock { cmd } => dock::run(&api, v, cmd),
    }
}
