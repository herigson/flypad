//! `dock ...`: settings, LED and name of the CD2 dock.

use anyhow::{bail, Result};
use clap::{Subcommand, ValueEnum};
use fd_control::{Dock, DockState};
use fd_proto::dock::light::Light;
use fd_proto::dock::{frames, LedConfig, Rgb, Setting, LED_MODES};
use hidapi::HidApi;

#[derive(Subcommand)]
pub enum DockCmd {
    /// Firmware, settings, UID and LED
    Info,
    /// Turn a setting on or off
    Set { setting: SettingArg, value: OnOff },
    /// Set up the LED: mode + colors (RRGGBB)
    Led {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(LED_MODES))]
        mode: String,
        #[arg(long = "color", value_parser = parse_rgb)]
        colors: Vec<Rgb>,
        #[arg(long)]
        brightness: Option<u8>,
        #[arg(long)]
        period: Option<u8>,
        #[arg(long)]
        direction: Option<u8>,
    },
    /// Rename the dock
    Name { name: String },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum SettingArg {
    SleepWhenCharging,
    LedSync,
    CloseWithSystem,
    Animation,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

fn parse_rgb(s: &str) -> Result<Rgb, String> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return Err("use RRGGBB".into());
    }
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string());
    Ok(Rgb(p(0)?, p(2)?, p(4)?))
}

pub fn run(api: &HidApi, v: bool, cmd: DockCmd) -> Result<()> {
    let dock = Dock::open(api, v)?;
    match cmd {
        DockCmd::Info => info(&dock),
        DockCmd::Set { setting, value } => set(&dock, setting, value),
        DockCmd::Led { mode, colors, brightness, period, direction } => {
            led(&dock, &mode, colors, brightness, period, direction)
        }
        DockCmd::Name { name } => {
            dock.set_nickname(&name)?;
            println!("Name sent: {name}");
            Ok(())
        }
    }
}

fn info(dock: &Dock) -> Result<()> {
    let DockState { info, led } = dock.state()?;
    let b = |x: bool| if x { "on" } else { "off" };
    println!("Dock       : DeviceType {} (0 = std, 1 = eva), chip {}", info.device_type, info.chip_type);
    println!("Firmware   : {}", info.firmware.unwrap_or_else(|| "-".into()));
    println!("sleep-when-charging : {}", b(info.sleep_when_charging));
    println!("led-sync            : {}", b(info.led_sync));
    println!("close-with-system   : {}", b(info.close_with_system));
    println!("animation           : {}", b(info.animation_when_charging));
    println!("UID        : {}", dock.uid()?);
    println!("Name       : {}", dock.nickname()?.unwrap_or_else(|| "-".into()));
    let colors: Vec<String> = led.colors.iter().map(|c| format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)).collect();
    println!(
        "LED        : mode {} ({}), brightness {}, period {}, direction {}, colors [{}]",
        led.mode, led.mode_name(), led.brightness, led.period, led.direction, colors.join(", ")
    );
    Ok(())
}

fn set(dock: &Dock, setting: SettingArg, value: OnOff) -> Result<()> {
    let s = match setting {
        SettingArg::SleepWhenCharging => Setting::SleepWhenCharging,
        SettingArg::LedSync => Setting::LedSync,
        SettingArg::CloseWithSystem => Setting::CloseWithSystem,
        SettingArg::Animation => Setting::AnimationWhenCharging,
    };
    let on = matches!(value, OnOff::On);
    let ok = dock.set(s, on)?.info.is_on(s) == on;
    println!("{s:?} -> {}", if ok { "ok" } else { "refused by the dock" });
    Ok(())
}

fn led(dock: &Dock, mode: &str, colors: Vec<Rgb>, brightness: Option<u8>, period: Option<u8>, direction: Option<u8>) -> Result<()> {
    // Starts from the current configuration, so that what wasn't given isn't cleared.
    let cur = dock.state()?.led;
    let mut cfg = LedConfig {
        mode: LED_MODES.iter().position(|m| *m == mode).unwrap() as u8,
        brightness: brightness.unwrap_or(cur.brightness),
        period: period.unwrap_or(cur.period),
        direction: direction.unwrap_or(cur.direction),
        colors: if colors.is_empty() { cur.colors } else { colors },
        frames: vec![],
    };
    if cfg.colors.len() >= 10 {
        bail!("at most 9 colors");
    }
    cfg.frames = frames::render(&Light::read(&cfg));
    dock.write_led(&cfg)?;
    println!("LED set: {mode} brightness {} period {}", cfg.brightness, cfg.period);
    Ok(())
}
