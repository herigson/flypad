//! The controller's light. Each profile has a separate light block, with its own commands
//! (docs/12-profile-format.md). In the rest of the code it travels **attached to the end of the profile's
//! block** ([`AREA`]): editing, saving, copying and restoring a profile includes the light, with no special case.
//!
//! The block has 10 frames of 12 LEDs. The PC draws the frames of each effect; the controller only
//! goes through them. The format, the factory light and the
//! "off" effect were checked on an Apex 5.

use super::PACKET_DATA;
use crate::frame::Packet;
use crate::Rgb;
use std::ops::{Range, RangeInclusive};

pub mod cmd {
    /// A profile's light block, in several packets.
    pub const READ: u8 = 0xA7;
    /// Start of a stretch being written, like the profile's 0xA4.
    pub const WRITE_START: u8 = 0xA8;
    /// One packet of the stretch, like 0xA5. The same 0xA6 stores it in permanent memory.
    pub const WRITE_PACKET: u8 = 0xA9;
}

/// Where the light is in the profile's block, after its 840 bytes.
pub const AREA: Range<usize> = 840..840 + SIZE;
pub const SIZE: usize = HEADER + FRAMES * LEDS * 3;

const HEADER: usize = 20;
const FRAMES: usize = 10;
pub const LEDS: usize = 12;
/// The format version we can read, u16 LE.
const VERSION: [u8; 2] = [0x00, 0x03];

// Positions in the header.
const TOUCH: usize = 2;
const LOOP_START: usize = 3;
const LOOP_END: usize = 4;
const PERIOD_AT: usize = 5;
const BRIGHTNESS_AT: usize = 6;
const LEDS_AT: usize = 7;
const EFFECT: usize = 8;
const WITH_VIBRATION: usize = 9;

/// `slot` from 0 to 3.
pub fn read(slot: u8) -> Packet {
    Packet::framed(cmd::READ, &[slot, PACKET_DATA as u8])
}

/// A backup made before the app knew about the light doesn't have it: `now`'s stays.
pub fn complete(mut copy: Vec<u8>, now: &[u8]) -> Vec<u8> {
    if copy.len() == AREA.start {
        copy.extend(now.get(AREA).unwrap_or_default());
    }
    copy
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Off,
    Solid,
    Breath,
    /// One color at a time, changing slowly.
    Gradient,
    /// The rainbow that runs along the LEDs.
    Flow,
    Factory,
    /// One the app doesn't offer (4 = reaction to touch, only for another model).
    Unknown(u8),
}

pub const MAX_COLORS: usize = 5;
/// The value as stored; smaller = faster. Each unit is 0.1 s per frame (measured with breathing).
pub const PERIOD: RangeInclusive<u8> = 1..=100;
pub const BRIGHTNESS: RangeInclusive<u8> = 1..=100;
const START_PERIOD: u8 = 15;
/// Period stored for the effects that don't move.
const NO_PERIOD: u8 = 1;

/// Colors that complete an effect that needs more than there are.
const START_COLORS: [Rgb; MAX_COLORS] = [Rgb(0, 116, 255), Rgb(255, 0, 160), Rgb(0, 255, 60), Rgb(255, 90, 0), Rgb(130, 0, 255)];

impl Effect {
    /// The ones that can be chosen, in the order of the list.
    pub const CHOICES: [Effect; 6] = [Effect::Off, Effect::Solid, Effect::Breath, Effect::Gradient, Effect::Flow, Effect::Factory];

    fn from_byte(mode: u8) -> Effect {
        match mode {
            1 => Effect::Flow,
            2 => Effect::Breath,
            3 => Effect::Gradient,
            5 => Effect::Solid,
            6 => Effect::Off,
            7 => Effect::Factory,
            other => Effect::Unknown(other),
        }
    }

    fn byte(self) -> u8 {
        match self {
            Effect::Flow => 1,
            Effect::Breath => 2,
            Effect::Gradient => 3,
            Effect::Solid => 5,
            Effect::Off => 6,
            Effect::Factory => 7,
            Effect::Unknown(other) => other,
        }
    }

    /// How many colors can be chosen.
    pub fn colors(self) -> RangeInclusive<usize> {
        match self {
            Effect::Solid => 1..=1,
            Effect::Breath => 1..=MAX_COLORS,
            Effect::Gradient => 2..=MAX_COLORS,
            _ => 0..=0,
        }
    }

    pub fn has_brightness(self) -> bool {
        !matches!(self, Effect::Off | Effect::Unknown(_))
    }

    pub fn has_period(self) -> bool {
        matches!(self, Effect::Breath | Effect::Gradient | Effect::Flow | Effect::Factory)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Light {
    pub effect: Effect,
    pub brightness: u8,
    pub period: u8,
    pub colors: Vec<Rgb>,
    /// A special light while the grips vibrate.
    pub with_vibration: bool,
}

impl Light {
    /// The light of a profile block; `None` if it has none or uses another format.
    pub fn read(block: &[u8]) -> Option<Light> {
        let b = block.get(AREA)?;
        if b[..2] != VERSION || b[LEDS_AT] as usize != LEDS {
            return None;
        }
        let effect = Effect::from_byte(b[EFFECT]);
        let last = b[LOOP_END] as usize;
        let used = match effect {
            Effect::Breath => (last + 1) / 2,
            Effect::Gradient => last + 1,
            _ => 1,
        };
        let count = used.clamp(*effect.colors().start(), *effect.colors().end());
        let color = |i: usize| {
            let at = HEADER + frame_of(effect, i) * LEDS * 3;
            Rgb(b[at], b[at + 1], b[at + 2])
        };
        Some(Light {
            effect,
            brightness: b[BRIGHTNESS_AT].clamp(*BRIGHTNESS.start(), *BRIGHTNESS.end()),
            period: if effect.has_period() { b[PERIOD_AT].clamp(*PERIOD.start(), *PERIOD.end()) } else { START_PERIOD },
            colors: (0..count).map(color).collect(),
            with_vibration: b[WITH_VIBRATION] == 1,
        })
    }

    /// Does the controller look the same? What the effect doesn't use doesn't count.
    pub fn same(&self, other: &Light) -> bool {
        (self.effect, &self.colors, self.with_vibration) == (other.effect, &other.colors, other.with_vibration)
            && (!self.effect.has_brightness() || self.brightness == other.brightness)
            && (!self.effect.has_period() || self.period == other.period)
    }

    /// Writes the light into the profile's block. What we don't understand in the header stays as it was.
    pub fn write(&self, block: &mut [u8]) {
        let Some(b) = block.get_mut(AREA) else { return };
        b[WITH_VIBRATION] = self.with_vibration as u8;
        // For an effect we don't know, only what all of them have in common.
        if let Effect::Unknown(_) = self.effect {
            return;
        }
        b[TOUCH] = 0;
        b[LOOP_START] = 0;
        b[LOOP_END] = match self.effect {
            // What Space Station stores, even though there are 10 frames.
            Effect::Flow => LEDS as u8,
            _ => self.frames() as u8 - 1,
        };
        b[PERIOD_AT] = if self.effect.has_period() { self.period } else { NO_PERIOD };
        b[BRIGHTNESS_AT] = self.brightness;
        b[EFFECT] = self.effect.byte();
        for (i, led) in b[HEADER..].chunks_exact_mut(3).enumerate() {
            let Rgb(r, g, blue) = self.led(i / LEDS, i % LEDS);
            led.copy_from_slice(&[r, g, blue]);
        }
    }

    /// How many frames the effect goes through; 1 = a still light.
    pub fn frames(&self) -> usize {
        match self.effect {
            Effect::Breath => self.colors.len() * 2,
            Effect::Gradient => self.colors.len(),
            Effect::Flow => FRAMES,
            _ => 1,
        }
    }

    /// The color of each LED at position `at` of the cycle, counted in frames, without the brightness. Between
    /// two frames the color goes from one to the other slowly.
    pub fn leds_at(&self, at: f32) -> [Rgb; LEDS] {
        let frames = self.frames();
        let at = at.rem_euclid(frames as f32);
        let now = at as usize % frames;
        std::array::from_fn(|led| self.led(now, led).toward(self.led((now + 1) % frames, led), at.fract()))
    }

    fn led(&self, frame: usize, led: usize) -> Rgb {
        const DARK: Rgb = Rgb(0, 0, 0);
        match self.effect {
            Effect::Flow => flow(frame, led),
            Effect::Factory if frame == 0 => factory(led),
            _ => (0..self.colors.len()).find(|&i| frame_of(self.effect, i) == frame).map_or(DARK, |i| self.colors[i]),
        }
    }

    /// Changes the effect. The colors stay, up to the number it takes; if there are too few, more are added.
    pub fn set_effect(&mut self, effect: Effect) {
        if !self.effect.has_period() {
            self.period = START_PERIOD;
        }
        self.effect = effect;
        self.colors.truncate(*effect.colors().end());
        while self.colors.len() < *effect.colors().start() {
            self.add_color();
        }
    }

    pub fn can_add_color(&self) -> bool {
        self.colors.len() < *self.effect.colors().end()
    }

    pub fn add_color(&mut self) {
        let new = START_COLORS.into_iter().find(|c| !self.colors.contains(c)).unwrap_or(START_COLORS[0]);
        self.colors.push(new);
    }

    pub fn can_remove_color(&self) -> bool {
        self.colors.len() > *self.effect.colors().start()
    }
}

/// The frame of color `i`. In breathing, each color is followed by a dark frame.
fn frame_of(effect: Effect, i: usize) -> usize {
    if effect == Effect::Breath { i * 2 } else { i }
}

/// The frames of the flow: the LEDs are 10 points in a row (the first 3 light up
/// together) of a 30-color rainbow, which moves 3 per frame.
fn flow(frame: usize, led: usize) -> Rgb {
    /// From the channel going out (255 → 0) to the one coming in, in 10 steps.
    const FADE: [(u8, u8); 10] = [(255, 0), (212, 42), (182, 73), (159, 96), (142, 113), (128, 128), (113, 142), (96, 159), (73, 182), (43, 212)];
    let at = (45 + led.saturating_sub(2) - 3 * frame) % 30;
    let (out, into) = FADE[at % 10];
    match at / 10 {
        0 => Rgb(out, into, 0),
        1 => Rgb(0, out, into),
        _ => Rgb(into, 0, out),
    }
}

/// The light model 136 leaves the factory with: orange, with LED 7 a little lighter.
fn factory(led: usize) -> Rgb {
    if led == 7 { Rgb(255, 90, 0) } else { Rgb(255, 69, 0) }
}

/// The factory light block, the same in the 4 profiles.
pub fn factory_block() -> Vec<u8> {
    let mut block = vec![0u8; AREA.end];
    let light = &mut block[AREA];
    light[..HEADER].fill(0xFF);
    light[..2].copy_from_slice(&VERSION);
    light[LEDS_AT] = LEDS as u8;
    Light { effect: Effect::Factory, brightness: 100, period: 10, colors: vec![], with_vibration: false }.write(&mut block);
    block.split_off(AREA.start)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read from a real Apex 5: light off.
    fn off() -> Vec<u8> {
        let mut block = vec![0u8; AREA.end];
        block[AREA.start..AREA.start + 20].copy_from_slice(&[0, 3, 0, 0, 0, 1, 0x32, 0x0C, 6, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255]);
        block
    }

    fn frame(block: &[u8], n: usize) -> Vec<Rgb> {
        let at = AREA.start + HEADER + n * LEDS * 3;
        block[at..at + LEDS * 3].chunks(3).map(|c| Rgb(c[0], c[1], c[2])).collect()
    }

    #[test]
    fn reads_what_the_controller_sent() {
        let light = Light::read(&off()).unwrap();
        assert_eq!((light.effect, light.brightness, light.with_vibration), (Effect::Off, 50, false));
        let mut same = off();
        light.write(&mut same);
        assert_eq!(same, off());
        assert_eq!(read(1).bytes[3..7], [0xA7, 4, 1, 20]);
        // Without a light, or in another format.
        assert_eq!(Light::read(&[0; 840]), None);
        assert_eq!(Light::read(&vec![0; AREA.end]), None);
    }

    #[test]
    fn colors_become_frames() {
        let mut block = off();
        let mut light = Light::read(&block).unwrap();
        light.set_effect(Effect::Breath);
        light.colors = vec![Rgb(1, 2, 3), Rgb(4, 5, 6)];
        light.write(&mut block);
        assert_eq!((block[AREA.start + LOOP_END], block[AREA.start + PERIOD_AT]), (3, 15));
        assert_eq!([0, 1, 2, 3].map(|n| frame(&block, n)[11]), [Rgb(1, 2, 3), Rgb(0, 0, 0), Rgb(4, 5, 6), Rgb(0, 0, 0)]);
        assert_eq!(Light::read(&block), Some(light.clone()));

        light.set_effect(Effect::Gradient);
        light.write(&mut block);
        assert_eq!((block[AREA.start + LOOP_END], frame(&block, 1)[0]), (1, Rgb(4, 5, 6)));
        assert_eq!(Light::read(&block), Some(light.clone()));

        light.set_effect(Effect::Solid);
        assert_eq!((light.colors.len(), light.can_add_color(), light.can_remove_color()), (1, false, false));
        light.set_effect(Effect::Gradient);
        assert_eq!((light.colors.len(), light.can_remove_color()), (2, false));
        light.write(&mut block);
        assert_eq!(Light::read(&block), Some(light));
    }

    #[test]
    fn flow_matches_the_original_table() {
        let mut block = off();
        let mut light = Light::read(&block).unwrap();
        light.set_effect(Effect::Flow);
        light.write(&mut block);
        // First, second, sixth and last frames. (Space Station alternates 212 and 213 at the same
        // step of the rainbow; here it is always 212.)
        assert_eq!(frame(&block, 0)[..5], [Rgb(0, 128, 128), Rgb(0, 128, 128), Rgb(0, 128, 128), Rgb(0, 113, 142), Rgb(0, 96, 159)]);
        assert_eq!(frame(&block, 0)[7..], [Rgb(0, 0, 255), Rgb(42, 0, 212), Rgb(73, 0, 182), Rgb(96, 0, 159), Rgb(113, 0, 142)]);
        assert_eq!((frame(&block, 1)[2], frame(&block, 1)[11]), (Rgb(0, 182, 73), Rgb(42, 0, 212)));
        assert_eq!((frame(&block, 5)[2], frame(&block, 5)[11]), (Rgb(255, 0, 0), Rgb(43, 212, 0)));
        assert_eq!((frame(&block, 9)[2], frame(&block, 9)[11]), (Rgb(0, 73, 182), Rgb(159, 0, 96)));
    }

    #[test]
    fn the_preview_goes_through_the_frames() {
        let mut light = Light::read(&off()).unwrap();
        assert_eq!((light.frames(), light.leds_at(3.7)), (1, [Rgb(0, 0, 0); LEDS]));
        light.set_effect(Effect::Breath);
        light.colors = vec![Rgb(200, 100, 0)];
        assert_eq!([0., 0.5, 1., 1.5, 2.].map(|at| light.leds_at(at)[4]), [200, 100, 0, 100, 200].map(|r| Rgb(r, r / 2, 0)));
        light.set_effect(Effect::Flow);
        assert_eq!((light.frames(), light.leds_at(1.)[11]), (10, Rgb(42, 0, 212)));
        light.set_effect(Effect::Factory);
        assert_eq!((light.leds_at(0.5)[7], light.leds_at(0.5)[3]), (Rgb(255, 90, 0), Rgb(255, 69, 0)));
    }

    #[test]
    fn an_effect_from_elsewhere_is_kept() {
        let mut block = off();
        block[AREA.start + EFFECT] = 4;
        block[AREA.start + 60] = 9;
        let before = block.clone();
        let light = Light::read(&block).unwrap();
        light.write(&mut block);
        assert_eq!((light.effect, &block), (Effect::Unknown(4), &before));
    }

    #[test]
    fn old_copies_keep_the_light_of_now() {
        let now = off();
        assert_eq!(complete(vec![7; 840], &now)[AREA], now[AREA]);
        assert_eq!(complete(now.clone(), &[]), now);
    }
}
