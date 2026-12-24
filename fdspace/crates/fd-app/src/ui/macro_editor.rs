//! Macro editor of the chosen button: one time track per button or stick. Clicking a press
//! chooses it; below are its button, start and duration.

use crate::app::{AppView, EditTarget, Select};
use crate::editor;
use crate::i18n::tr;
use crate::theme::{size, Theme, Typography};
use crate::ui::components::{button, icon_button, note, segment, segmented, setting_row, ButtonKind};
use crate::ui::decimal;
use crate::ui::icon::{icon, Icon};
use crate::ui::page::Page;
use crate::ui::panel::with_value;
use crate::ui::select;
use crate::ui::slider::slider;
use fd_proto::profile::directions;
use fd_proto::profile::macros::{activation, event, Macro, Press, MAX_INTERVAL_MS};
use gpui::{div, prelude::*, px, relative, AnyElement, ClickEvent, Context, Div, FontWeight, Stateful};

const LANE_H: f32 = 28.;
/// Name of the track.
const NAME_W: f32 = 136.;
const NAME_GAP: f32 = 12.;
/// A short press still has to be visible; and it only carries its name if that fits.
const BAR_MIN_W: f32 = 4.;
const LETTER_W: f32 = 9.;
/// Marks on the ruler, in ms: the smallest that gives at most [`MAX_TICKS`].
const TICKS: [u32; 12] = [10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10_000, 20_000, 50_000];
const MAX_TICKS: u32 = 6;

/// How it fires and the recording, next to the button's function.
pub fn controls(view: &AppView, m: &Macro, t: &Theme, cx: &mut Context<AppView>) -> [AnyElement; 2] {
    let options = [(activation::ONCE, tr().macro_once), (activation::HOLD, tr().macro_hold), (activation::TOGGLE, tr().macro_toggle)];
    let enabled = view.can_edit();
    let segments = options.map(|(mode, label)| {
        segment(label, m.activation == mode, t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_macro(cx, |m| m.activation = mode)))
        })
    });
    [segmented(segments, t).into_any_element(), record_button(view, t, cx).into_any_element()]
}

/// The stop button shows up where the record one was.
fn record_button(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Stateful<Div> {
    let capturing = view.capture.is_some();
    let enabled = capturing || view.can_capture();
    let (label, shape) = if capturing { (tr().macro_stop, Icon::Stop) } else { (tr().macro_record, Icon::Record) };
    let hover = t.control_hover;
    div()
        .id("capture")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(size::CONTROL_H))
        .pl(px(10.))
        .pr(px(14.))
        .rounded(px(8.))
        .bg(t.control)
        .ts_body()
        .whitespace_nowrap()
        .text_color(if enabled { t.text } else { t.text_faint })
        .child(icon(shape, 18., if enabled { t.error } else { t.rail }))
        .child(label)
        .when(enabled, |d| {
            d.cursor_pointer().hover(move |s| s.bg(hover)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_capture(cx)))
        })
}

pub fn render(view: &AppView, m: &Macro, at: &Page, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let presses = view.presses();
    let capturing = view.capture.is_some();
    let chosen = view.selected_press.min(presses.len().saturating_sub(1));
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(match presses.is_empty() {
            true => note(if capturing { (tr().macro_recording)(0) } else { tr().macro_empty.into() }, t),
            false => timeline(&presses, (!capturing).then_some(chosen), at.panel_inner() - NAME_W - NAME_GAP, t, cx),
        })
        .when(!capturing, |d| d.child(press_editor(view, &presses, chosen, t, cx)))
        .when(m.activation != activation::ONCE, |d| d.child(interval_row(view, m, t, cx)))
}

fn interval_row(view: &AppView, m: &Macro, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let ms = m.interval_ms.unwrap_or(0);
    // The controller stores steps of 10 ms.
    let change = cx.listener(|this, value: &i32, _, cx| this.edit_macro(cx, |m| m.interval_ms = Some(*value as u32 * 10)));
    let control = slider("macro-pause", ms as i32 / 10, 0..=MAX_INTERVAL_MS as i32 / 10, view.can_edit(), t, change);
    setting_row(tr().macro_pause, None, with_value(control, format!("{ms} ms"), t), t)
}

// ---- Tracks ----

/// The presses of one button or stick, by their position in the list.
struct Lane {
    name: &'static str,
    presses: Vec<usize>,
}

/// One track per button or stick, in the order they appear.
fn lanes(presses: &[Press]) -> Vec<Lane> {
    let mut lanes: Vec<Lane> = Vec::new();
    for (i, p) in presses.iter().enumerate() {
        let name = input_name(p.key, p.stick);
        match lanes.iter_mut().find(|l| l.name == name) {
            Some(lane) => lane.presses.push(i),
            None => lanes.push(Lane { name, presses: vec![i] }),
        }
    }
    lanes
}

fn timeline(presses: &[Press], chosen: Option<usize>, width: f32, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let end = presses.iter().map(Press::end_ms).max().unwrap_or(0).max(1);
    let row = |name: &'static str, track: Div| {
        div()
            .flex()
            .items_center()
            .gap(px(NAME_GAP))
            .child(div().w(px(NAME_W)).flex_none().ts_body().truncate().text_color(t.text_muted).child(name))
            .child(track.relative().flex_1().min_w_0())
    };
    let lanes = lanes(presses).into_iter().map(|lane| {
        let bars = lane.presses.iter().map(|&i| bar(i, &presses[i], end, width, chosen == Some(i), t, cx)).collect::<Vec<_>>();
        row(lane.name, div().h(px(LANE_H)).rounded(px(5.)).bg(t.bg).children(bars))
    });
    let lanes = lanes.collect::<Vec<_>>();
    let step = TICKS.into_iter().find(|step| end / step < MAX_TICKS).unwrap_or(TICKS[TICKS.len() - 1]);
    let marks = (0..=end / step).map(|i| {
        let ms = i * step;
        let label = if end < 1000 { format!("{ms} ms") } else { format!("{} s", decimal(ms as f32 / 1000., (step < 1000) as usize)) };
        let at = ms as f32 / end as f32;
        // Close to the end, the text would leave the panel.
        let fits = (1. - at) * width > 40.;
        div().absolute().left(relative(at)).ts_note().text_color(t.text_faint).whitespace_nowrap().when(fits, |d| d.child(label))
    });
    div().flex().flex_col().gap(px(6.)).children(lanes).child(row("", div().h(px(18.)).children(marks)))
}

fn bar(index: usize, p: &Press, end: u32, width: f32, chosen: bool, t: &Theme, cx: &mut Context<AppView>) -> Stateful<Div> {
    let part = |ms: u32| ms as f32 / end as f32;
    let name = short_name(p.key, p.stick);
    let fits = part(p.hold_ms) * width > name.chars().count() as f32 * LETTER_W + 6.;
    let (color, ink) = if chosen { (t.accent, t.on_accent) } else { (t.rail, t.text) };
    let hover = if chosen { t.accent } else { t.text_faint };
    div()
        .id(("press", index as u32))
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(part(p.start_ms)))
        .w(relative(part(p.hold_ms)))
        .min_w(px(BAR_MIN_W))
        // The outline in the track's color separates two presses in a row.
        .border_r_2()
        .border_color(t.bg)
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .bg(color)
        .text_color(ink)
        .ts_body()
        // The arrows stay at normal weight: in bold, Windows takes the diagonals from another font.
        .when(p.stick == 0, |d| d.font_weight(FontWeight::SEMIBOLD))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select_press(index, cx)))
        .when(fits, |d| d.child(name))
}

// ---- The chosen press ----

fn press_editor(view: &AppView, presses: &[Press], chosen: usize, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let can_add = view.can_add_press();
    let add = button("add-press", tr().macro_add, ButtonKind::Normal, can_add, t)
        .when(can_add, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_press(cx))));
    let row = div().flex().flex_wrap().items_center().gap(px(12.));
    let Some(p) = presses.get(chosen) else { return row.child(add) };
    let enabled = view.can_edit();
    let step = |id: &'static str, shape: Icon, about: &'static str, to: Option<usize>, cx: &mut Context<AppView>| {
        icon_button(id, shape, Some(about), to.is_some(), t)
            .when_some(to, |b, to| b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select_press(to, cx))))
    };
    let next = Some(chosen + 1).filter(|&n| n < presses.len());
    let remove = icon_button("remove-press", Icon::Remove, Some(tr().macro_remove), enabled, t)
        .when(enabled, |b| b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.remove_press(chosen, cx))));
    let time = |label: &'static str, cell: AnyElement| {
        div().flex().items_center().gap(px(8.)).child(div().ts_body().text_color(t.text_muted).child(label)).child(cell)
    };
    row.child(
        div()
            .flex()
            .items_center()
            .child(step("previous-press", Icon::Left, tr().macro_previous, chosen.checked_sub(1), cx))
            .child(div().px(px(2.)).ts_body().text_color(t.text).child((tr().out_of)(chosen as u8 + 1, presses.len() as u8)))
            .child(step("next-press", Icon::Right, tr().macro_next, next, cx)),
    )
    .child(input_field(view, chosen, p, t, cx))
    .child(time(tr().macro_start, time_cell(view, EditTarget::PressStart(chosen), p.start_ms, t, cx)))
    .child(time(tr().macro_hold_time, time_cell(view, EditTarget::PressHold(chosen), p.hold_ms, t, cx)))
    .child(remove)
    .child(div().flex_1())
    .child(add)
}

/// A time in ms; clicking opens the field in its place.
fn time_cell(view: &AppView, target: EditTarget, ms: u32, t: &Theme, cx: &mut Context<AppView>) -> AnyElement {
    let cell = div().w(px(72.));
    if let Some(edit) = view.editing.as_ref().filter(|e| e.target == target) {
        return cell.child(edit.field.clone()).into_any_element();
    }
    let id = if matches!(target, EditTarget::PressStart(_)) { "start" } else { "hold" };
    // The macro starts at its first press: that one's start is always 0.
    let enabled = view.can_edit() && target != EditTarget::PressStart(0);
    cell.child(
        button(id, format!("{ms} ms"), ButtonKind::Normal, enabled, t)
            .w_full()
            .px(px(8.))
            .when(enabled, |b| b.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.start_editing(target, window, cx)))),
    )
    .into_any_element()
}

/// What the press does; clicking opens the list of buttons and stick directions.
fn input_field(view: &AppView, index: usize, p: &Press, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    const W: f32 = 168.;
    let enabled = view.can_edit();
    let open = enabled && view.open_select == Some(Select::Press(index));
    select::field("press-input", input_label(p.key, p.stick), W, enabled, t)
        .when(enabled, |d| d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_select(Select::Press(index), cx))))
        .when(open, |d| d.child(select::list(W, input_options(index, p, t, cx), t, cx)))
}

fn input_options(index: usize, current: &Press, t: &Theme, cx: &mut Context<AppView>) -> Vec<AnyElement> {
    let buttons = editor::TARGETS.iter().map(|&key| (key, 0));
    let sticks = [event::LEFT_STICK, event::RIGHT_STICK].into_iter().flat_map(|stick| directions::ALL.map(move |d| (d, stick)));
    buttons
        .chain(sticks)
        .map(|(key, stick)| {
            select::option(input_label(key, stick), (key, stick) == (current.key, current.stick), t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_press_input(index, key, stick, cx)))
                .into_any_element()
        })
        .collect()
}

// ---- Names ----

/// "A", "D-pad up" or "Left stick".
fn input_name(key: u8, stick: u8) -> &'static str {
    match stick {
        event::LEFT_STICK => tr().stick_left,
        event::RIGHT_STICK => tr().stick_right,
        _ => editor::key_label(key),
    }
}

fn arrow(direction: u8) -> &'static str {
    ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"].get(direction.wrapping_sub(*directions::ALL.start()) as usize).copied().unwrap_or("?")
}

/// "A" or "Left stick ↑".
fn input_label(key: u8, stick: u8) -> String {
    let name = input_name(key, stick);
    if stick == 0 { name.into() } else { format!("{name} {}", arrow(key)) }
}

/// Inside the bar, the track already says which stick it is.
fn short_name(key: u8, stick: u8) -> &'static str {
    if stick == 0 { input_name(key, stick) } else { arrow(key) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_lane_per_button_or_stick() {
        let press = |key, stick, start_ms| Press { key, stick, start_ms, hold_ms: 50 };
        let first = *directions::ALL.start();
        let all = [press(first, event::LEFT_STICK, 0), press(4, 0, 50), press(first + 2, event::LEFT_STICK, 60), press(4, 0, 120), press(first, event::RIGHT_STICK, 130)];
        let seen: Vec<_> = lanes(&all).into_iter().map(|l| l.presses).collect();
        assert_eq!(seen, [vec![0, 2], vec![1, 3], vec![4]]);
    }
}
