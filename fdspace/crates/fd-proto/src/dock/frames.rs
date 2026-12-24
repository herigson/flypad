//! The frames of each dock effect: one color per LED, for each step of the animation.
//!
//! The PC draws the effects. The dock only stores the frames and repeats them; without them it ignores the
//! configuration and plays its factory animation (the blue wave that becomes the logo). The math gives the
//! same animations Space Station sends, so that the light looks the same.

use super::light::{Direction, Effect, Light};
use super::Rgb;
use std::f64::consts::{PI, TAU};

/// LEDs in each row, from top to bottom. In the frames they go row by row, from left
/// to right.
pub const ROWS: [usize; 16] = [14, 15, 16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3];
pub const LEDS: usize = 162;

/// Steps in a cycle, for the effects that repeat evenly.
const STEPS: usize = 50;
/// Row used as the center by the effects that turn or open up.
const MIDDLE_ROW: f64 = 8.0;

type Frame = Vec<Rgb>;

/// An LED in the dock's triangular layout.
struct Led {
    row: usize,
    column: usize,
    /// How many there are in its row.
    in_row: usize,
}

impl Led {
    fn all() -> impl Iterator<Item = Led> {
        ROWS.iter().enumerate().flat_map(|(row, &in_row)| (0..in_row).map(move |column| Led { row, column, in_row }))
    }

    /// Horizontal and vertical distance to the center, in spaces between LEDs.
    fn from_center(&self) -> (f64, f64) {
        let x = self.column as f64 - (self.in_row - 1) as f64 / 2.0;
        let y = (self.row as f64 - MIDDLE_ROW) * 3f64.sqrt() / 2.0;
        (x, y)
    }
}

/// Empty = the dock plays its factory animation.
pub fn render(light: &Light) -> Vec<Frame> {
    let [first, second] = light.colors;
    match light.effect {
        Effect::Off => vec![uniform(Rgb(0, 0, 0))],
        Effect::Solid => vec![uniform(first)],
        Effect::Breath => breath(first),
        Effect::Gradient => cycle(|turn, _| hue(turn)),
        Effect::Rainbow => cycle(|turn, led| rainbow(turn, led, light.direction)),
        Effect::Pulse => pulse(first),
        Effect::WaveGradient => cycle(|turn, led| wave(turn, led, light.direction, first, second)),
        Effect::DiagonalFlow => cycle(|turn, led| diagonal_flow(turn, led, first, second)),
        Effect::Factory | Effect::Custom | Effect::Unknown(_) => Vec::new(),
    }
}

fn uniform(color: Rgb) -> Frame {
    vec![color; LEDS]
}

/// One whole cycle; `turn` goes from 0 to 1.
fn cycle(color: impl Fn(f64, &Led) -> Rgb) -> Vec<Frame> {
    (0..STEPS).map(|step| Led::all().map(|led| color(step as f64 / STEPS as f64, &led)).collect()).collect()
}

/// Fades faster and faster and comes back the same way.
fn breath(color: Rgb) -> Vec<Frame> {
    let mut fading = vec![color];
    let mut now = color;
    for step in 1.. {
        if now == Rgb(0, 0, 0) {
            break;
        }
        let fade = |c: u8| (c as f64 - c as f64 * step as f64 / 50.0).floor().max(0.0) as u8;
        now = Rgb(fade(now.0), fade(now.1), fade(now.2));
        fading.push(now);
    }
    // On the way back, without repeating the two ends.
    let back: Vec<Rgb> = fading.iter().skip(1).rev().skip(1).copied().collect();
    fading.into_iter().chain(back).map(uniform).collect()
}

/// Waves that leave the center.
fn pulse(color: Rgb) -> Vec<Frame> {
    let distance = |led: &Led| {
        let (x, y) = led.from_center();
        x.hypot(y)
    };
    let farthest = Led::all().map(|led| distance(&led)).fold(0.0, f64::max);
    cycle(|turn, led| scale(color, swing(turn * TAU - distance(led) / farthest * 10.0)))
}

/// The two colors turn around the center.
fn diagonal_flow(turn: f64, led: &Led, first: Rgb, second: Rgb) -> Rgb {
    let (x, y) = led.from_center();
    let around = ((y.atan2(x) + turn * TAU + PI) / TAU) % 1.0;
    let part = if around < 0.5 { around * 2.0 } else { 2.0 - around * 2.0 };
    mix(first, second, part)
}

/// From one color to the other along the dock, with the brightness rippling in the chosen direction.
fn wave(turn: f64, led: &Led, direction: Direction, first: Rgb, second: Rgb) -> Rgb {
    let (at, last) = match direction {
        Direction::Up | Direction::Down => (led.row, ROWS.len() - 1),
        Direction::Left | Direction::Right => (led.column, led.in_row - 1),
    };
    let across = at as f64 / last as f64;
    let (delay, part) = match direction {
        Direction::Up | Direction::Left => (at, 1.0 - across),
        Direction::Down | Direction::Right => (last - at, across),
    };
    scale(mix(first, second, part), swing(turn * TAU + delay as f64 * 0.3))
}

fn rainbow(turn: f64, led: &Led, direction: Direction) -> Rgb {
    let row = led.row as f64 / ROWS.len() as f64;
    let column = led.column as f64 / led.in_row as f64;
    let offset = match direction {
        Direction::Down => 1.0 - row,
        Direction::Up => row,
        Direction::Right => 1.0 - column,
        Direction::Left => column,
    };
    hue((turn + offset) % 1.0)
}

/// A sine from 0 to 1.
fn swing(angle: f64) -> f64 {
    (angle.sin() + 1.0) / 2.0
}

fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let one = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

fn scale(color: Rgb, by: f64) -> Rgb {
    mix(Rgb(0, 0, 0), color, by)
}

/// Pure color of a hue, from 0 (red) to 1.
fn hue(turn: f64) -> Rgb {
    let channel = |shift: f64| {
        let t = (turn + shift).rem_euclid(1.0) * 6.0;
        let level = if t < 1.0 {
            t
        } else if t < 3.0 {
            1.0
        } else if t < 4.0 {
            4.0 - t
        } else {
            0.0
        };
        (level * 255.0).round() as u8
    };
    Rgb(channel(1.0 / 3.0), channel(0.0), channel(-1.0 / 3.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::{write_led_config, LedConfig};

    fn light(effect: Effect) -> Light {
        let base = LedConfig { mode: 0, brightness: 50, period: 2, direction: 0, colors: vec![], frames: vec![] };
        let mut light = Light::read(&base);
        light.set_effect(effect);
        light.colors = [Rgb(200, 100, 0), Rgb(0, 0, 255)];
        light
    }

    /// The number of frames goes in a single byte.
    #[test]
    fn every_effect_fills_all_the_leds() {
        assert_eq!(ROWS.iter().sum::<usize>(), LEDS);
        for effect in Effect::CHOICES.into_iter().filter(|&e| e != Effect::Factory) {
            for direction in Direction::ALL {
                let frames = render(&Light { direction, ..light(effect) });
                assert!((1..=255).contains(&frames.len()), "{effect:?}");
                assert!(frames.iter().all(|f| f.len() == LEDS), "{effect:?}");
            }
        }
        assert!(render(&light(Effect::Factory)).is_empty());
    }

    #[test]
    fn a_solid_color_is_one_frame() {
        let solid = light(Effect::Solid);
        assert_eq!(render(&solid), [vec![Rgb(200, 100, 0); LEDS]]);
        // 6 of header + 3 of the color + 486 of the frame, in blocks of 50, and the first packet.
        assert_eq!(write_led_config(&solid.to_config()).len(), 1 + 10);
    }

    #[test]
    fn breathing_fades_out_and_back() {
        let level: Vec<u8> = render(&light(Effect::Breath)).iter().map(|f| f[0].0).collect();
        let dark = level.iter().position(|&l| l == 0).unwrap();
        assert!(level[..=dark].windows(2).all(|w| w[0] >= w[1]));
        assert!(level[dark..].windows(2).all(|w| w[0] <= w[1]));
        assert_eq!((level[0], level.len()), (200, dark * 2));
        // Already dark, there is nothing to breathe.
        let black = Light { colors: [Rgb(0, 0, 0); 2], ..light(Effect::Breath) };
        assert_eq!(render(&black).len(), 1);
    }

    #[test]
    fn hues_go_around_the_wheel() {
        assert_eq!([0.0, 1.0 / 3.0, 2.0 / 3.0, 0.5].map(hue), [Rgb(255, 0, 0), Rgb(0, 255, 0), Rgb(0, 0, 255), Rgb(0, 255, 255)]);
    }

    /// The brightest point of the first row moves in the chosen direction.
    #[test]
    fn the_wave_moves_the_chosen_way() {
        let brightest = |direction, step: usize| {
            let white = Light { direction, colors: [Rgb(255, 255, 255); 2], ..light(Effect::WaveGradient) };
            let row = &render(&white)[step][..ROWS[0]];
            row.iter().enumerate().max_by_key(|(_, c)| c.0).unwrap().0
        };
        let steps = [0, 6];
        let [right, left] = [Direction::Right, Direction::Left].map(|d| steps.map(|s| brightest(d, s)));
        assert!(right[1] > right[0], "{right:?}");
        assert!(left[1] < left[0], "{left:?}");
    }
}
