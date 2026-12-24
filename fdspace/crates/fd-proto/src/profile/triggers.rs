//! Triggers in the profile: three areas.
//!
//! - travel, 7 bytes per trigger: `[kind, zero, p1x, p1y, p2x, p2y, end]`;
//! - trigger vibration, 29 bytes: `[on (0 = yes), left linear(7), left micro(7),
//!   right linear(7), right micro(7)]`, each one `[kind, min, max, filter, start min, scale, time min]`;
//! - adaptive, 20 bytes per trigger: `[kind, link: kind, filter, scale, 5 parameters,
//!   mixed border, 10 parameters]`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerTravel {
    /// 0 normal, 1 adaptive, 2 with vibration.
    pub kind: u8,
    pub zero: u8,
    pub point1: (u8, u8),
    pub point2: (u8, u8),
    pub end: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VibrationLevel {
    pub kind: u8,
    pub min: u8,
    pub max: u8,
    pub filter: u8,
    pub min_start: u8,
    pub scale: u8,
    pub min_time: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerVibration {
    pub linear: VibrationLevel,
    pub micro: VibrationLevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adaptive {
    /// One of the firmware's modes (0 off … 5 vibration, as in `controller::TriggerMode`).
    pub mode: u8,
    pub bind_kind: u8,
    pub bind_filter: u8,
    pub bind_scale: u8,
    pub bind_params: [u8; 5],
    pub mixed_border: u8,
    pub params: [u8; 10],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub travel: TriggerTravel,
    pub vibration: TriggerVibration,
    pub adaptive: Adaptive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Triggers {
    /// Trigger vibration on (for both).
    pub vibration_enabled: bool,
    pub left: Trigger,
    pub right: Trigger,
}

fn level(b: &[u8]) -> VibrationLevel {
    VibrationLevel { kind: b[0], min: b[1], max: b[2], filter: b[3], min_start: b[4], scale: b[5], min_time: b[6] }
}

fn trigger(travel: &[u8], motor: &[u8], adaptive: &[u8]) -> Trigger {
    let mut bind_params = [0u8; 5];
    bind_params.copy_from_slice(&adaptive[4..9]);
    let mut params = [0u8; 10];
    params.copy_from_slice(&adaptive[10..20]);
    Trigger {
        travel: TriggerTravel {
            kind: travel[0],
            zero: travel[1],
            point1: (travel[2], travel[3]),
            point2: (travel[4], travel[5]),
            end: travel[6],
        },
        vibration: TriggerVibration { linear: level(&motor[0..7]), micro: level(&motor[7..14]) },
        adaptive: Adaptive {
            mode: adaptive[0],
            bind_kind: adaptive[1],
            bind_filter: adaptive[2],
            bind_scale: adaptive[3],
            bind_params,
            mixed_border: adaptive[9],
            params,
        },
    }
}

/// `travel` 14 bytes, `motor` 29 bytes, `adaptive` 40 bytes.
pub fn parse_triggers(travel: &[u8], motor: &[u8], adaptive: &[u8]) -> Triggers {
    Triggers {
        vibration_enabled: motor[0] == 0,
        left: trigger(&travel[0..7], &motor[1..15], &adaptive[0..20]),
        right: trigger(&travel[7..14], &motor[15..29], &adaptive[20..40]),
    }
}

pub fn kind_name(kind: u8) -> &'static str {
    match kind {
        0 => "normal",
        1 => "adaptive",
        2 => "with vibration",
        _ => "?",
    }
}
