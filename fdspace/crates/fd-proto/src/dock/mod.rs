//! Commands of the CD2 dock / charger (docs/08-dock.md).
//! They all use the framing with `len` + checksum. The output report ID is 0.

pub mod frames;
pub mod light;

use crate::frame::{version, Ack, Packet};

pub mod cmd {
    pub const HEARTBEAT: u8 = 0x01;
    pub const READ_NICKNAME: u8 = 0x02;
    pub const READ_UID: u8 = 0x04;
    pub const SLEEP_WHEN_CHARGING: u8 = 0x11;
    pub const LED_SYNC: u8 = 0x12;
    pub const CLOSE_WITH_SYSTEM: u8 = 0x13;
    pub const READ_LED_CONFIG: u8 = 0x14;
    pub const RGB_FRAME_START: u8 = 0x16;
    pub const RGB_FRAME_PACK: u8 = 0x17;
    pub const UPDATE_NICKNAME: u8 = 0x18;
    pub const ANIMATION_WHEN_CHARGING: u8 = 0x19;
    pub const LED_CONFIG_START: u8 = 0x61;
    pub const LED_CONFIG_PACK: u8 = 0x62;
    // Left out on purpose: 0xAF configuration reset, 0xE0 firmware update
    // mode and 0xFE write DeviceType (a factory command).
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    SleepWhenCharging,
    LedSync,
    CloseWithSystem,
    AnimationWhenCharging,
}

impl Setting {
    fn cmd(self) -> u8 {
        match self {
            Setting::SleepWhenCharging => cmd::SLEEP_WHEN_CHARGING,
            Setting::LedSync => cmd::LED_SYNC,
            Setting::CloseWithSystem => cmd::CLOSE_WITH_SYSTEM,
            Setting::AnimationWhenCharging => cmd::ANIMATION_WHEN_CHARGING,
        }
    }
}

pub fn heartbeat() -> Packet {
    Packet::framed(cmd::HEARTBEAT, &[])
}
pub fn read_uid() -> Packet {
    Packet::framed(cmd::READ_UID, &[])
}
pub fn read_nickname() -> Packet {
    Packet::framed(cmd::READ_NICKNAME, &[])
}
pub fn read_led_config() -> Packet {
    Packet::framed(cmd::READ_LED_CONFIG, &[])
}
pub fn set(setting: Setting, enable: bool) -> Packet {
    Packet::framed(setting.cmd(), &[enable as u8])
}

/// Changes the dock's name. The checksum goes after the name (Space Station writes it in byte 6,
/// over the name's 2nd character).
pub fn update_nickname(name: &str) -> Packet {
    let bytes = name.as_bytes();
    let n = bytes.len().min(24);
    Packet::framed(cmd::UPDATE_NICKNAME, &bytes[..n])
}

#[derive(Debug, Clone, Default)]
pub struct DockInfo {
    pub device_type: u8,
    pub chip_type: u8,
    pub firmware: Option<String>,
    pub sleep_when_charging: bool,
    pub led_sync: bool,
    pub close_with_system: bool,
    pub animation_when_charging: bool,
}

impl DockInfo {
    pub fn is_on(&self, setting: Setting) -> bool {
        match setting {
            Setting::SleepWhenCharging => self.sleep_when_charging,
            Setting::LedSync => self.led_sync,
            Setting::CloseWithSystem => self.close_with_system,
            Setting::AnimationWhenCharging => self.animation_when_charging,
        }
    }
}

/// Reply to the dock's heartbeat.
pub fn parse_heartbeat(ack: &Ack) -> Option<DockInfo> {
    let d = ack.data;
    if d.len() < 22 {
        return None;
    }
    Some(DockInfo {
        device_type: d[6],
        chip_type: d[15] & 0xF,
        firmware: version(d[16], d[17]),
        sleep_when_charging: d[18] == 1,
        led_sync: d[19] == 1,
        close_with_system: d[20] == 1,
        animation_when_charging: d[21] == 1,
    })
}

/// The dock's UID: 13 bytes from `data[6]` on.
pub fn parse_uid(ack: &Ack) -> Option<String> {
    ack.data.get(6..19).map(|b| b.iter().map(|x| format!("{x:02x}")).collect())
}

pub fn parse_nickname(ack: &Ack) -> Option<String> {
    let d = ack.data;
    let len = *d.get(3)? as usize;
    if len <= 4 {
        return None;
    }
    let bytes = d.get(6..(6 + len - 3).min(d.len()))?;
    if bytes.first().map_or(true, |&b| b == 0 || b == 0xFF) {
        return None;
    }
    let s = String::from_utf8_lossy(bytes);
    Some(s.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string())
}

// ---------------------------------------------------------------- LED

pub use crate::Rgb;

/// LED modes. The index is the value sent.
pub const LED_MODES: [&str; 10] = [
    "close", "solid", "default", "custom", "diagonal-flow", "breath", "gradient", "wave-gradient", "rainbow", "pulse",
];

/// Directions: none, to-right, to-left, to-down, to-up, to-right-down, to-right-up...
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedConfig {
    pub mode: u8,
    pub brightness: u8,
    pub period: u8,
    pub direction: u8,
    pub colors: Vec<Rgb>,
    /// Animation frames (custom mode). Each frame = one color per LED.
    pub frames: Vec<Vec<Rgb>>,
}

impl LedConfig {
    pub fn mode_name(&self) -> &'static str {
        LED_MODES.get(self.mode as usize).copied().unwrap_or("?")
    }

    /// The bytes of the configuration, as the dock receives them.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = vec![
            self.frames.len() as u8,
            self.period,
            self.brightness,
            self.mode,
            self.direction,
            self.colors.len() as u8,
        ];
        for c in &self.colors {
            v.extend([c.0, c.1, c.2]);
        }
        for f in &self.frames {
            for c in f {
                v.extend([c.0, c.1, c.2]);
            }
        }
        v
    }
}

/// Reply to reading the light.
pub fn parse_led_config(ack: &Ack) -> Option<LedConfig> {
    let d = ack.data;
    if d.len() < 9 {
        return None;
    }
    let count = d[8] as usize;
    let mut colors = Vec::new();
    if count > 0 && count < 10 {
        for i in 0..count {
            let o = 9 + i * 3;
            if let Some(c) = d.get(o..o + 3) {
                colors.push(Rgb(c[0], c[1], c[2]));
            }
        }
    }
    Some(LedConfig { mode: d[4], brightness: d[5], period: d[6], direction: d[7], colors, frames: vec![] })
}

/// Writes the light: a first packet (0x61) + packets of 50 bytes (0x62, 64 bytes each).
pub fn write_led_config(cfg: &LedConfig) -> Vec<Packet> {
    let data = cfg.to_bytes();
    let packet_num = data.len() / 50 + 1;
    let mut out = vec![Packet::framed(
        cmd::LED_CONFIG_START,
        &[10, 0, 0, (packet_num >> 8) as u8, packet_num as u8],
    )];
    for (i, chunk) in data.chunks(50).enumerate() {
        let mut payload = vec![(packet_num >> 8) as u8, packet_num as u8, (i >> 8) as u8, i as u8, chunk.len() as u8];
        payload.extend_from_slice(chunk);
        out.push(Packet::framed_sized(cmd::LED_CONFIG_PACK, &payload, 64));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_frame() {
        let p = set(Setting::LedSync, true);
        assert_eq!(&p.bytes[..8], &[0, 0x5A, 0xA5, 0x12, 3, 1, 0x12 + 3 + 1, 0]);
    }

    #[test]
    fn led_pack_layout() {
        let cfg = LedConfig { mode: 1, brightness: 100, period: 10, direction: 0, colors: vec![Rgb(255, 0, 0)], frames: vec![] };
        let p = write_led_config(&cfg);
        assert_eq!(p.len(), 2);
        // start: len 7, payload [10, 0, 0, 0, 1]
        assert_eq!(&p[0].bytes[3..11], &[0x61, 7, 10, 0, 0, 0, 1, 0x61u8.wrapping_add(7 + 10 + 1)]);
        // pack: 64 bytes, len = 9 + 7
        let b = &p[1].bytes;
        assert_eq!(b.len(), 64);
        assert_eq!(b[4], 9 + 7);
        assert_eq!(&b[10..19], &[0, 10, 100, 1, 0, 1, 255, 0, 0]);
    }
}
