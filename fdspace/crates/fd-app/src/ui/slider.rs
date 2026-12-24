//! `SliderField`, `BipolarSliderField` and `RangeField` (DESIGN.md, section 6): track of 4, round knob
//! of 14, click area 20 high. Clicking or dragging anywhere takes the value there.

use crate::theme::Theme;
use crate::ui::drag::draggable;
use gpui::{div, prelude::*, px, relative, App, Div, Rgba, Stateful, Window};
use std::ops::RangeInclusive;

/// Smallest distance between the two knobs of the [`range_slider`].
const MIN_GAP: i32 = 5;

/// `on_change` gets the whole value already inside `range`, only when it changes.
pub fn slider(
    id: &'static str,
    value: i32,
    range: RangeInclusive<i32>,
    enabled: bool,
    t: &Theme,
    on_change: impl Fn(&i32, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let from = *range.start();
    single(id, value, range, from, enabled, t, on_change)
}

/// A value on both sides of zero: the filled part starts at the center.
pub fn bipolar_slider(
    id: &'static str,
    value: i32,
    range: RangeInclusive<i32>,
    enabled: bool,
    t: &Theme,
    on_change: impl Fn(&i32, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    single(id, value, range, 0, enabled, t, on_change)
}

fn single(
    id: &'static str,
    value: i32,
    range: RangeInclusive<i32>,
    origin: i32,
    enabled: bool,
    t: &Theme,
    on_change: impl Fn(&i32, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (min, max) = (*range.start(), *range.end());
    let color = if enabled { t.accent } else { t.rail };
    let (from, at) = (fraction(origin, min, max), fraction(value, min, max));
    let el = track(id, from.min(at), from.max(at), color, t)
        // Mark at zero, when it isn't at the end.
        .when(origin != min, |d| d.child(div().absolute().top(px(4.)).left(relative(from)).ml(px(-1.)).w(px(2.)).h(px(12.)).rounded(px(1.)).bg(t.rail)))
        .child(cursor(at, enabled, t));
    if !enabled {
        return el;
    }
    draggable(el, id, |_| 0, move |_, (x, _), window, cx| {
        let new = value_at(x, min, max);
        if new != value {
            on_change(&new, window, cx);
        }
    })
}

/// Two knobs on the same track, which don't cross.
pub fn range_slider(
    id: &'static str,
    (low, high): (i32, i32),
    range: RangeInclusive<i32>,
    enabled: bool,
    t: &Theme,
    on_change: impl Fn(&(i32, i32), &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (min, max) = (*range.start(), *range.end());
    let color = if enabled { t.accent } else { t.rail };
    let (from, to) = (fraction(low, min, max), fraction(high, min, max));
    let el = track(id, from, to, color, t).child(cursor(from, enabled, t)).child(cursor(to, enabled, t));
    if !enabled {
        return el;
    }
    let nearest = move |(x, _): (f32, f32)| (x > (from + to) / 2.) as usize;
    draggable(el, id, nearest, move |handle, (x, _), window, cx| {
        let new = move_one((low, high), handle, value_at(x, min, max), min, max);
        if new != (low, high) {
            on_change(&new, window, cx);
        }
    })
}

fn track(id: &'static str, from: f32, to: f32, color: Rgba, t: &Theme) -> Stateful<Div> {
    rail(from, to, color, t).id(id)
}

/// A read-only bar, from −1 to 1, with zero in the middle.
pub fn meter(value: f32, t: &Theme) -> Div {
    let at = (value.clamp(-1., 1.) + 1.) / 2.;
    rail(at.min(0.5), at.max(0.5), t.accent, t)
        .child(div().absolute().top(px(4.)).left(relative(0.5)).ml(px(-1.)).w(px(2.)).h(px(12.)).rounded(px(1.)).bg(t.rail))
}

fn rail(from: f32, to: f32, color: Rgba, t: &Theme) -> Div {
    div()
        .relative()
        .h(px(20.))
        .w_full()
        .child(div().absolute().top(px(8.)).w_full().h(px(4.)).rounded(px(2.)).bg(t.rail))
        .child(div().absolute().top(px(8.)).left(relative(from)).w(relative(to - from)).h(px(4.)).rounded(px(2.)).bg(color))
}

/// The knob on top of a track, as a fraction of its width.
pub fn cursor(at: f32, enabled: bool, t: &Theme) -> Div {
    // The outline in the panel's color sets it apart from the track, whatever color that is.
    let color = if enabled { t.text } else { t.rail };
    div().absolute().top(px(1.)).left(relative(at)).ml(px(-9.)).size(px(18.)).rounded(px(9.)).border_2().border_color(t.panel).bg(color)
}

fn fraction(value: i32, min: i32, max: i32) -> f32 {
    ((value - min) as f32 / (max - min) as f32).clamp(0., 1.)
}

fn value_at(x: f32, min: i32, max: i32) -> i32 {
    min + (x * (max - min) as f32).round() as i32
}

fn move_one((low, high): (i32, i32), handle: usize, to: i32, min: i32, max: i32) -> (i32, i32) {
    match handle {
        0 => (to.min(high - MIN_GAP).max(min), high),
        _ => (low, to.max(low + MIN_GAP).min(max)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_becomes_value() {
        assert_eq!(value_at(0., 1, 30), 1);
        assert_eq!(value_at(1., 1, 30), 30);
        assert_eq!(value_at(0.5, -100, 100), 0);
        assert_eq!(fraction(-200, -100, 100), 0.);
    }

    #[test]
    fn range_ends_do_not_cross() {
        assert_eq!(move_one((60, 255), 0, 254, 0, 255), (250, 255));
        assert_eq!(move_one((60, 255), 1, 10, 0, 255), (60, 65));
        assert_eq!(move_one((0, 255), 0, 40, 0, 255), (40, 255));
    }
}
