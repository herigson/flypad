//! The controller's light on the drawing: the row of LEDs under the body and, on the Super Saiyan edition, the
//! letters in the left window.
//!
//! The places were seen on the controller and match photos of the model. Which LED is where is a deduction
//! (docs/12-profile-format.md): the first 3 always have the same color in the flow (the window), and the 7th, the
//! only different one in the factory light, would be the middle of the other 9 (the row).

use crate::theme::Theme;
use crate::ui::pad::{self, Art, Side, VIEW};
use fd_proto::profile::light::{Light, BRIGHTNESS, LEDS};
use fd_proto::Rgb;
use gpui::{canvas, point, prelude::*, px, svg, Bounds, Div, PathBuilder, Pixels, Rgba, Window};

/// The window's LED.
const WINDOW_LED: usize = 0;
/// First LED of the row, from left to right; it goes up to the last one.
const STRIP_START: usize = 3;
/// Pieces of the row: enough for the color to go from one LED to the next without a step.
const STEPS: usize = 72;
/// Width of the glow around it and of the row, in the drawing's units.
const STROKES: [(f32, f32); 2] = [(16., 0.22), (5., 1.)];

type Dot = (f32, f32);

/// The front of the controller with the light at position `at` of the cycle.
pub fn light_preview(light: &Light, at: f32, art: &'static Art, with_window: bool, width: f32, t: &Theme) -> Div {
    let leds = light.leds_at(at);
    let brightness = if light.effect.has_brightness() { light.brightness } else { 0 };
    let colors: [(Rgba, f32); STEPS] = std::array::from_fn(|i| glow(strip_color(&leds, (i as f32 + 0.5) / STEPS as f32), brightness));
    let layer = |shape: &'static [u8], color: Rgba| svg().data(shape).absolute().top_0().left_0().size_full().text_color(color);
    let (letters, level) = glow(leds[WINDOW_LED], brightness);
    pad::picture(art, Side::Front, width, t)
        .child(canvas(|_, _, _| {}, move |b, _, window, _| paint_strip(b, &colors, window)).absolute().top_0().left_0().size_full())
        .when(with_window, |d| {
            d.child(layer(include_bytes!("../../assets/pad-window.svg"), WINDOW))
                .child(layer(include_bytes!("../../assets/pad-letters.svg"), mix(LETTERS_OFF, letters, level)))
        })
}

/// The window is dark on the device, in any theme.
const WINDOW: Rgba = Rgba { r: 0.06, g: 0.06, b: 0.07, a: 1. };
const LETTERS_OFF: Rgba = Rgba { r: 0.36, g: 0.37, b: 0.4, a: 1. };

/// The color of the lit light and its strength (0 to 1). A dim LED doesn't turn black: it fades away.
fn glow(Rgb(r, g, b): Rgb, brightness: u8) -> (Rgba, f32) {
    let peak = r.max(g).max(b).max(1) as f32;
    let part = |v: u8| v as f32 / peak;
    let lit = r.max(g).max(b) as f32 / 255. * brightness as f32 / *BRIGHTNESS.end() as f32;
    // The eye sees half of the power as a lot more than half of the light.
    (Rgba { r: part(r), g: part(g), b: part(b), a: 1. }, lit.sqrt())
}

fn mix(from: Rgba, to: Rgba, part: f32) -> Rgba {
    let m = |a: f32, b: f32| a + (b - a) * part;
    Rgba { r: m(from.r, to.r), g: m(from.g, to.g), b: m(from.b, to.b), a: 1. }
}

/// The color at the point `along` of the row (0 to 1), between the two neighboring LEDs.
fn strip_color(leds: &[Rgb; LEDS], along: f32) -> Rgb {
    let strip = &leds[STRIP_START..];
    let at = along * (strip.len() - 1) as f32;
    let i = (at as usize).min(strip.len() - 2);
    strip[i].toward(strip[i + 1], at - i as f32)
}

/// The same line as in `assets/pad-front.svg`, in `STEPS` pieces of equal length.
fn strip_line() -> [Dot; STEPS + 1] {
    const CORNER: [Dot; 4] = [(140., 452.), (168., 408.), (206., 386.), (252., 386.)];
    const FINE: usize = 24;
    let corner = (0..=FINE).map(|i| bezier(CORNER, i as f32 / FINE as f32));
    let mirrored = (0..=FINE).rev().map(|i| bezier(CORNER, i as f32 / FINE as f32)).map(|(x, y)| (760. - x, y));
    let line: Vec<Dot> = corner.chain(mirrored).collect();
    let length = |pair: &[Dot]| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
    let total: f32 = line.windows(2).map(length).sum();
    std::array::from_fn(|i| {
        let mut left = total * i as f32 / STEPS as f32;
        for pair in line.windows(2) {
            let long = length(pair);
            if left <= long {
                let part = left / long;
                return (pair[0].0 + (pair[1].0 - pair[0].0) * part, pair[0].1 + (pair[1].1 - pair[0].1) * part);
            }
            left -= long;
        }
        line[line.len() - 1]
    })
}

fn bezier([a, b, c, d]: [Dot; 4], t: f32) -> Dot {
    let u = 1. - t;
    let at = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
    (at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1))
}

fn paint_strip(b: Bounds<Pixels>, colors: &[(Rgba, f32); STEPS], window: &mut Window) {
    let scale = b.size.width / px(VIEW.2);
    let line = strip_line().map(|(x, y)| point(b.left() + px((x - VIEW.0) * scale), b.top() + px((y - VIEW.1) * scale)));
    for (width, strength) in STROKES {
        let mut start = 0;
        // Neighboring pieces of the same color become a single stroke: no seams in the glow.
        for same in colors.chunk_by(|a, b| a == b) {
            let (color, level) = same[0];
            let end = start + same.len();
            let mut path = PathBuilder::stroke(px(width * scale));
            path.move_to(line[start]);
            line[start + 1..=end].iter().for_each(|&p| path.line_to(p));
            if let (true, Ok(path)) = (level > 0., path.build()) {
                window.paint_path(path, Rgba { a: level * strength, ..color });
            }
            start = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_follows_the_drawing() {
        let line = strip_line();
        assert!(include_str!("../../assets/pad-front.svg").contains("M140 452 C168 408 206 386 252 386 H508 C554 386 592 408 620 452"));
        assert_eq!(line[0], (140., 452.));
        let (middle, end) = (line[STEPS / 2], line[STEPS]);
        assert!((middle.0 - 380.).abs() < 0.1 && middle.1 == 386.);
        assert!((end.0 - 620.).abs() < 0.1 && (end.1 - 452.).abs() < 0.1);
    }

    #[test]
    fn leds_spread_along_the_strip() {
        let leds: [Rgb; LEDS] = std::array::from_fn(|i| Rgb(i as u8 * 10, 0, 0));
        assert_eq!([0., 0.5, 1.].map(|at| strip_color(&leds, at)), [30, 70, 110].map(|r| Rgb(r, 0, 0)));
    }

    #[test]
    fn a_dark_led_has_no_glow() {
        assert_eq!(glow(Rgb(0, 0, 0), 100).1, 0.);
        assert_eq!(glow(Rgb(255, 0, 0), 0).1, 0.);
        assert_eq!(glow(Rgb(0, 128, 0), 100).0, Rgba { r: 0., g: 1., b: 0., a: 1. });
    }
}
