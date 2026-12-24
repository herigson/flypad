//! An LED color the way the page edits it: hue, saturation and value. On the devices it is an [`Rgb`].

use fd_proto::Rgb;

/// `hue` from 0 to 1 (a full turn); `saturation` and `value` from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Hsv {
    pub fn from_rgb(Rgb(r, g, b): Rgb) -> Hsv {
        let [r, g, b] = [r, g, b].map(|c| c as f32 / 255.);
        let value = r.max(g).max(b);
        let spread = value - r.min(g).min(b);
        let sixth = if spread == 0. {
            0.
        } else if value == r {
            ((g - b) / spread).rem_euclid(6.)
        } else if value == g {
            (b - r) / spread + 2.
        } else {
            (r - g) / spread + 4.
        };
        Hsv { hue: sixth / 6., saturation: if value == 0. { 0. } else { spread / value }, value }
    }

    pub fn to_rgb(self) -> Rgb {
        let channel = |offset: f32| {
            let k = (offset + self.hue * 6.).rem_euclid(6.);
            let c = self.value * (1. - self.saturation * k.min(4. - k).clamp(0., 1.));
            (c * 255.).round() as u8
        };
        Rgb(channel(5.), channel(3.), channel(1.))
    }
}

/// Which device's light the color belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    Controller,
    Dock,
}

/// The color being edited in a light.
#[derive(Debug, Default)]
pub struct Picking {
    /// Which of the effect's colors.
    pub index: usize,
    /// What the picker last showed. A gray has no hue: without this, taking the saturation away
    /// would send the hue to red.
    last: Option<Hsv>,
}

impl Picking {
    /// The color `rgb` as the picker shows it.
    pub fn shown(&self, rgb: Rgb) -> Hsv {
        self.last.filter(|last| last.to_rgb() == rgb).unwrap_or_else(|| Hsv::from_rgb(rgb))
    }

    pub fn moved_to(&mut self, now: Hsv) {
        self.last = Some(now);
    }
}

/// "5F83FF".
pub fn to_hex(Rgb(r, g, b): Rgb) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Takes "#5f83ff" and "5F83FF".
pub fn from_hex(text: &str) -> Option<Rgb> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// The picker's ready-made colors.
pub const SWATCHES: [Rgb; 9] = [
    Rgb(255, 0, 0),
    Rgb(255, 90, 0),
    Rgb(255, 200, 0),
    Rgb(0, 255, 60),
    Rgb(0, 255, 220),
    Rgb(0, 116, 255),
    Rgb(130, 0, 255),
    Rgb(255, 0, 160),
    Rgb(255, 255, 255),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_round_trip() {
        for rgb in SWATCHES.into_iter().chain([Rgb(0, 0, 0), Rgb(0x5F, 0x83, 0xFF), Rgb(0x16, 0xC7, 0x84), Rgb(7, 200, 9), Rgb(80, 80, 80)]) {
            assert_eq!(Hsv::from_rgb(rgb).to_rgb(), rgb);
        }
        assert_eq!(Hsv { hue: 1., saturation: 1., value: 1. }.to_rgb(), Rgb(255, 0, 0));
    }

    #[test]
    fn hex_text() {
        assert_eq!(from_hex(" #5f83ff"), Some(Rgb(0x5F, 0x83, 0xFF)));
        assert_eq!(to_hex(Rgb(0x5F, 0x83, 0xFF)), "5F83FF");
        assert_eq!((from_hex("5f83f"), from_hex("+5f83f"), from_hex("cores!")), (None, None, None));
    }
}
