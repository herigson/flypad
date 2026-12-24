//! The controller's commands (docs/03-hid-protocol.md).

use crate::frame::{version, Ack, Packet};

pub mod cmd {
    pub const HEARTBEAT: u8 = 0x01;
    pub const READ_UID: u8 = 0x04;
    pub const ENABLE_RAW_DATA: u8 = 0x11;
    pub const FORCE_TRIGGER: u8 = 0x51;
    pub const FORCE_TRIGGER_GRIP: u8 = 0x52;
    pub const ENABLE_DS5_DATA: u8 = 0xE8;
}

pub fn heartbeat() -> Packet {
    Packet::framed(cmd::HEARTBEAT, &[])
}

pub fn read_uid() -> Packet {
    Packet::framed(cmd::READ_UID, &[])
}

/// Command 0x1D: restarts the controller/dongle, which reconnects over USB.
/// Used right after turning the XInput interface off, so that it takes effect without restarting Windows.
pub fn restart() -> Packet {
    Packet::framed(0x1D, &[])
}

/// Turns the controller's data streams on and off: `None` = leave as is (0xFF).
/// DualSense Mode uses `controller_data = Some(false), raw_data = Some(true)`.
pub fn enable_raw_data(
    controller_data: Option<bool>,
    raw_data: Option<bool>,
    keyboard: Option<bool>,
    mouse: Option<bool>,
    third_party: Option<bool>,
) -> Packet {
    let f = |v: Option<bool>| v.map_or(0xFF, |b| b as u8);
    Packet::framed(
        cmd::ENABLE_RAW_DATA,
        &[f(controller_data), f(raw_data), f(keyboard), f(mouse), f(third_party)],
    )
}

#[derive(Debug, Clone, Default)]
pub struct HeartbeatInfo {
    pub device_type: u8,
    pub connect_type: u8,
    pub mac: String,
    pub battery: u8,
    pub chip_type: u8,
    pub motion_chip: u8,
    pub firmware: Option<String>,
    pub dongle: Option<String>,
    pub switch: Option<String>,
    pub trigger: Option<String>,
    pub screen: Option<String>,
    pub adc: Option<String>,
    pub nearlink: Option<String>,
}

impl HeartbeatInfo {
    pub fn connect_name(&self) -> &'static str {
        connect_name(self.connect_type)
    }

    /// High nibble 1 = charging; the low one is the level, also while charging.
    pub fn battery_text(&self) -> String {
        let charging = if self.battery >> 4 == 1 { ", charging" } else { "" };
        format!("{}/5{charging}", self.battery & 0x0F)
    }
}

/// The heartbeat's connection type, in English (for `fdctl` and `fdd`; the app has its own texts).
pub fn connect_name(connect_type: u8) -> &'static str {
    match connect_type {
        1 => "cable",
        2 => "dongle",
        3 => "bluetooth",
        _ => "?",
    }
}

/// Reply to the heartbeat (docs/03-hid-protocol.md).
/// `None` for continuation packets (a reply in several packets, index != 0).
pub fn parse_heartbeat(ack: &Ack) -> Option<HeartbeatInfo> {
    if ack.data.len() < 8 {
        return None;
    }
    // The real reply has 31 bytes (32 - report ID); padded with zeros so that indexing is safe.
    let mut d = [0u8; 64];
    let n_in = ack.data.len().min(64);
    d[..n_in].copy_from_slice(&ack.data[..n_in]);
    let multi = d[4] < d[3];
    if multi && d[4] != 0 {
        return None;
    }
    let mut n = if multi { 5 } else { 4 };
    let mut next = || {
        let v = d[n];
        n += 1;
        v
    };
    let device_type = next();
    let connect_type = next();
    let mut mac = [next(), next(), next(), next()];
    mac.reverse();
    let battery = next();
    let chip_type = next() & 0xF;
    let motion_chip = next() & 0xF;
    next();
    let mut ver = || {
        let a = next();
        let b = next();
        version(a, b)
    };
    Some(HeartbeatInfo {
        device_type,
        connect_type,
        mac: mac.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":"),
        battery,
        chip_type,
        motion_chip,
        firmware: ver(),
        dongle: ver(),
        switch: ver(),
        trigger: ver(),
        screen: ver(),
        adc: ver(),
        nearlink: ver(),
    })
}

/// UID: 13 bytes from `data[5]` on.
pub fn parse_uid(ack: &Ack) -> Option<String> {
    ack.data.get(5..18).map(|b| b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Vibration (cmd 0x12, no checksum):
/// `[RID][5A][A5][12][06][left grip][right grip][left trigger][right trigger]`.
pub fn vibration(grip_left: u8, grip_right: u8, trigger_left: u8, trigger_right: u8) -> Packet {
    Packet::raw(0x12, &[0x06, grip_left, grip_right, trigger_left, trigger_right])
}

// ---------------------------------------------------------------- force trigger

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left = 1,
    Right = 2,
    Both = 3,
}

/// The firmware's own modes (docs/04-adaptive-triggers.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerMode {
    Off,
    Race { stroke: u8, resistance: u8, match_stroke: bool },
    Sniper { stroke: u8, pressure: u8, strength: u8, frequency: u8, match_stroke: bool },
    Recoil { stroke: u8, recoil_stroke: u8, strength: u8, match_stroke: bool },
    Lock { stroke: u8, strength: u8, match_stroke: bool },
    Vibration { stroke: u8, pressure: u8, strength: u8, frequency: u8, match_stroke: bool },
}

impl TriggerMode {
    /// Parameter bytes: `[side, mode, ...]`, with the minimums (`>= 1`) the firmware expects.
    pub fn params(&self, side: Side) -> Vec<u8> {
        let s = side as u8;
        let min1 = |v: u8| v.max(1);
        match *self {
            TriggerMode::Off => vec![s, 0],
            TriggerMode::Race { stroke, resistance, match_stroke } => {
                vec![s, 1, stroke, min1(resistance), match_stroke as u8]
            }
            TriggerMode::Sniper { stroke, pressure, strength, frequency, match_stroke } => {
                vec![s, 2, stroke, min1(pressure), min1(strength), min1(frequency), match_stroke as u8]
            }
            TriggerMode::Recoil { stroke, recoil_stroke, strength, match_stroke } => {
                vec![s, 3, stroke, recoil_stroke, min1(strength), 0, match_stroke as u8]
            }
            TriggerMode::Lock { stroke, strength, match_stroke } => {
                vec![s, 4, stroke, strength, match_stroke as u8]
            }
            TriggerMode::Vibration { stroke, pressure, strength, frequency, match_stroke } => {
                vec![s, 5, stroke, min1(pressure), min1(strength), min1(frequency), match_stroke as u8]
            }
        }
    }
}

/// Puts a mode on the trigger: `[RID][5A][A5][0x51][0x0A][apply][params...]`.
/// `apply = false` only tries it, without storing it in the controller;
/// that is the right one for effects that change all the time.
pub fn force_trigger(mode: TriggerMode, side: Side, apply: bool) -> Packet {
    let mut body = vec![0x0A, apply as u8];
    body.extend(mode.params(side));
    Packet::raw(cmd::FORCE_TRIGGER, &body)
}

/// Command 0x52: the trigger vibrates along with the grip on the same side
/// when the game's vibration goes above `filter`. Pressure and strength are always 1.
pub fn trigger_with_grip(side: Side, filter: u8, scale: u8, stroke: u8, frequency: u8) -> Packet {
    const FOLLOW_GRIP: u8 = 2;
    Packet::raw(cmd::FORCE_TRIGGER_GRIP, &[0x0B, side as u8, FOLLOW_GRIP, filter, scale, stroke, 1, 1, frequency])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_right() {
        let p = force_trigger(
            TriggerMode::Race { stroke: 40, resistance: 100, match_stroke: false },
            Side::Right,
            false,
        );
        assert_eq!(&p.bytes[..11], &[0, 0x5A, 0xA5, 0x51, 0x0A, 0, 2, 1, 40, 100, 0]);
    }

    /// Real capture: Apex 5 (DeviceType 0x88) on the dock, through the dongle, charging.
    #[test]
    fn heartbeat_real_apex5() {
        let d = [
            0x5A, 0xA5, 0x01, 0x01, 0x00, 0x88, 0x02, 0x00, 0x00, 0x00, 0x00, 0x14, 0x45, 0x01, 0x00, 0x70, 0x45,
            0x21, 0x31, 0x45, 0x25, 0x00, 0x00, 0x01, 0x28, 0x00, 0x00, 0x11, 0x31, 0x1F, 0x00,
        ];
        let i = parse_heartbeat(&Ack::parse(&d).unwrap()).unwrap();
        assert_eq!(i.device_type, 0x88);
        assert_eq!(i.connect_name(), "dongle");
        assert_eq!(i.battery_text(), "4/5, charging");
        assert_eq!(i.firmware.as_deref(), Some("7.0.4.5"));
        assert_eq!(i.dongle.as_deref(), Some("2.1.3.1"));
        assert_eq!(i.trigger, None);
    }

    #[test]
    fn heartbeat_parse_single() {
        // synthetic packet: d[3]=len(=30), d[4]=device_type(128 >= 30, so it isn't multi-packet)
        let mut d = [0u8; 32];
        d[0] = 0x5A;
        d[1] = 0xA5;
        d[2] = 1;
        d[3] = 30;
        d[4] = 128; // K5
        d[5] = 1; // cable
        d[6..10].copy_from_slice(&[0x44, 0x33, 0x22, 0x11]);
        d[10] = 0x04;
        d[14] = 0x70;
        d[15] = 0x30;
        let info = parse_heartbeat(&Ack::parse(&d).unwrap()).unwrap();
        assert_eq!(info.device_type, 128);
        assert_eq!(info.mac, "11:22:33:44");
        assert_eq!(info.firmware.as_deref(), Some("7.0.3.0"));
    }
}
