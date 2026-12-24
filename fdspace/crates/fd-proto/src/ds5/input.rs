//! Apex 5 input -> report of the virtual DualSense.
//!
//! Each button goes to the one in the same position on the DualSense. The extra
//! buttons (back and top) can be mapped too; Space Station's own mode
//! drops them.

use crate::input::{btn, RawInput};

/// The state of the DualSense that both virtual drivers take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ds5Input {
    pub lx: u8,
    pub ly: u8,
    pub rx: u8,
    pub ry: u8,
    pub lt: u8,
    pub rt: u8,
    /// bits 0-3: hat (0 = N … 7 = NW, 8 = released); 4 square, 5 cross, 6 circle, 7 triangle
    pub buttons1: u8,
    /// 0 L1, 1 R1, 2 L2, 3 R2, 4 Create, 5 Options, 6 L3, 7 R3
    pub buttons2: u8,
    /// 0 PS, 1 touchpad click, 2 mute
    pub special: u8,
    /// gyro (3 × i16 LE) + accel (3 × i16 LE)
    pub motion: [u8; 12],
}

/// Where the Apex 5's extra buttons go (Space Station passes on none of them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtraTarget {
    #[default]
    None,
    Touchpad,
    Mute,
    L3,
    R3,
    Ps,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ExtraMapping {
    pub rear_left: ExtraTarget,
    pub rear_right: ExtraTarget,
    pub top_left: ExtraTarget,
    pub top_right: ExtraTarget,
}

fn hat(b: u32) -> u8 {
    let (u, r, d, l) = (b & btn::UP != 0, b & btn::RIGHT != 0, b & btn::DOWN != 0, b & btn::LEFT != 0);
    match (u, r, d, l) {
        (true, false, false, false) => 0,
        (true, true, false, false) => 1,
        (false, true, false, false) => 2,
        (false, true, true, false) => 3,
        (false, false, true, false) => 4,
        (false, false, true, true) => 5,
        (false, false, false, true) => 6,
        (true, false, false, true) => 7,
        _ => 8,
    }
}

/// The Apex's i16 (center 0) -> the DS5's u8 (center 128). `invert` for the Y axis (DS5: 0 = up).
fn axis(v: i16, invert: bool) -> u8 {
    let hi = (v >> 8) as i8; // -128..127
    if invert {
        (127i16 - hi as i16) as u8
    } else {
        (hi as i16 + 128) as u8
    }
}

pub fn to_ds5(r: &RawInput, extra: &ExtraMapping) -> Ds5Input {
    let b = r.buttons;
    let on = |m: u32| b & m != 0;
    let mut b1 = hat(b);
    if on(btn::X) { b1 |= 1 << 4 }
    if on(btn::A) { b1 |= 1 << 5 }
    if on(btn::B) { b1 |= 1 << 6 }
    if on(btn::Y) { b1 |= 1 << 7 }
    let mut b2 = 0u8;
    if on(btn::LB) { b2 |= 1 << 0 }
    if on(btn::RB) { b2 |= 1 << 1 }
    if on(btn::LT_DIGITAL) { b2 |= 1 << 2 }
    if on(btn::RT_DIGITAL) { b2 |= 1 << 3 }
    if on(btn::SELECT) { b2 |= 1 << 4 }
    if on(btn::START) { b2 |= 1 << 5 }
    if on(btn::L3) || on(btn::EXTRA_20) { b2 |= 1 << 6 }
    if on(btn::R3) || on(btn::EXTRA_10) { b2 |= 1 << 7 }
    let mut sp = 0u8;
    if on(btn::HOME) { sp |= 1 << 0 }
    if on(btn::TOUCHPAD) { sp |= 1 << 1 }
    for (mask, target) in [
        (btn::REAR_LEFT, extra.rear_left),
        (btn::REAR_RIGHT, extra.rear_right),
        (btn::TOP_LEFT, extra.top_left),
        (btn::TOP_RIGHT, extra.top_right),
    ] {
        if on(mask) {
            match target {
                ExtraTarget::None => {}
                ExtraTarget::Touchpad => sp |= 1 << 1,
                ExtraTarget::Mute => sp |= 1 << 2,
                ExtraTarget::Ps => sp |= 1 << 0,
                ExtraTarget::L3 => b2 |= 1 << 6,
                ExtraTarget::R3 => b2 |= 1 << 7,
            }
        }
    }
    // Motion order: gyro[0], gyro[2], gyro[1], accel[0], accel[2], accel[1]
    let m = [r.gyro[0], r.gyro[2], r.gyro[1], r.accel[0], r.accel[2], r.accel[1]];
    let mut motion = [0u8; 12];
    for (i, v) in m.iter().enumerate() {
        motion[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    Ds5Input {
        lx: axis(r.lx, false),
        ly: axis(r.ly, true),
        rx: axis(r.rx, false),
        ry: axis(r.ry, true),
        lt: r.lt,
        rt: r.rt,
        buttons1: b1,
        buttons2: b2,
        special: sp,
        motion,
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks() {
        assert_eq!(axis(0, false), 128);
        assert_eq!(axis(i16::MIN, false), 0);
        assert_eq!(axis(i16::MAX, false), 255);
        assert_eq!(axis(i16::MAX, true), 0); // up on the Apex = 0 on the DS5
        assert_eq!(axis(i16::MIN, true), 255);
    }

    #[test]
    fn buttons_and_hat() {
        let r = RawInput { buttons: btn::A | btn::Y | btn::UP | btn::RIGHT | btn::HOME, ..Default::default() };
        let d = to_ds5(&r, &ExtraMapping::default());
        assert_eq!(d.buttons1, 1 | (1 << 5) | (1 << 7));
        assert_eq!(d.special, 1);
        let r = RawInput { buttons: btn::REAR_LEFT, ..Default::default() };
        let m = ExtraMapping { rear_left: ExtraTarget::Touchpad, ..Default::default() };
        assert_eq!(to_ds5(&r, &m).special, 2);
        assert_eq!(to_ds5(&r, &m).buttons1 & 0x0F, 8);
    }

}
