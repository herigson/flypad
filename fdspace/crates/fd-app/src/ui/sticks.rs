//! Sticks & triggers: the controller's drawing and, below it, the settings of the chosen stick or trigger. The
//! grip vibration has a panel of its own, because it doesn't belong to any button.
//!
//! With the page open, the sticks and triggers are shown live (`live.rs`), already with the draft's
//! settings: you can feel the curve before saving.

use crate::app::AppView;
use crate::i18n::tr;
use crate::live::{position, travel};
use crate::theme::{Theme, Typography};
use crate::tuning::{self, Part};
use crate::ui::components::{button, no_controller, note, segment, segmented, setting_row, switch_with_word, toggle, ButtonKind};
use crate::ui::curve::curve_editor;
use crate::ui::pad;
use crate::ui::page::{page, panel, Page};
use crate::ui::panel::{self, with_value};
use crate::ui::profiles;
use crate::ui::slider::{bipolar_slider, range_slider, slider};
use fd_proto::input::RawInput;
use fd_proto::profile::feel::{FeelMode, Param, TriggerFeel};
use fd_proto::profile::grip::GripMotor;
use fd_proto::profile::response::{Preset, StickResponse, LIMIT};
use fd_proto::profile::Hand;
use gpui::{div, prelude::*, px, ClickEvent, Context, Div, IntoElement, Stateful};

/// Height of a stick's panel: the drawing leaves this much room.
const BELOW: f32 = 320.;
const CURVE_SIDE: f32 = 216.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let screen = page(tr().sticks, profiles::switcher(view, t, cx), t);
    let Some(block) = view.shown_block() else {
        return screen.child(no_controller(view, t));
    };
    let live = view.live_input();
    let choice = pad::Choice {
        art: view.art(),
        keys: Some(&tuning::PAD_KEYS),
        selected: tuning::pad_key(view.selected_part),
        // Choosing only shows: it works even when editing isn't possible.
        enabled: true,
        on_pick: AppView::select_part,
    };
    screen
        .child(pad::both_views(at, BELOW, choice, block, live.as_ref(), t, cx))
        .children(match view.selected_part {
            Part::Stick(hand) => Some(stick_panel(view, block, hand, live.as_ref(), t, cx)),
            Part::Trigger(hand) => Some(trigger_panel(view, block, hand, live.as_ref(), t, cx)),
            Part::Grip | Part::Gyro | Part::Light => None,
        })
        .child(grip_panel(view, block, t, cx))
}

fn copy_button(view: &AppView, part: Part, t: &Theme, cx: &mut Context<AppView>) -> Option<Stateful<Div>> {
    let enabled = view.can_edit();
    let other = tuning::other_side(part)?;
    let label = (tr().copy_to)(tuning::part_name(other));
    Some(button("copy-side", label, ButtonKind::Normal, enabled, t).when(enabled, |b| {
        b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.copy_to_other_side(part, cx)))
    }))
}

// ---- Stick ----

fn stick_panel(view: &AppView, block: &[u8], hand: Hand, live: Option<&RawInput>, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let r = StickResponse::read(block, hand);
    let enabled = view.can_edit();
    let moved = live.map(|raw| {
        let (x, y) = position(raw, hand);
        x.hypot(y).min(1.)
    });
    let curve = curve_editor(CURVE_SIDE, &r, moved, enabled, t, {
        cx.listener(move |this, &(point, at): &(usize, (f32, f32)), _, cx| this.edit_stick(hand, cx, |r| r.move_point(point, at)))
    });
    let now = match moved {
        Some(x) => (tr().stick_now)(tuning::part_name(Part::Stick(hand)), percent(x), percent(r.output(x))),
        None => tr().curve_note.into(),
    };
    let presets = Preset::ALL.into_iter().zip(tr().curve_names).map(|(preset, label)| {
        segment(label, r.preset() == Some(preset), t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_stick(hand, cx, |r| r.set_preset(preset))))
        })
    });
    let presets = segmented(presets.collect::<Vec<_>>(), t);
    let limits = -LIMIT as i32..=LIMIT as i32;
    let center = bipolar_slider("center", r.center as i32, limits.clone(), enabled, t, {
        cx.listener(move |this, v: &i32, _, cx| this.edit_stick(hand, cx, |r| r.set_center(*v as i16)))
    });
    let edge = bipolar_slider("edge", r.edge as i32, limits, enabled, t, {
        cx.listener(move |this, v: &i32, _, cx| this.edit_stick(hand, cx, |r| r.set_edge(*v as i16)))
    });
    let shapes = [(false, tr().shape_square), (true, tr().shape_circle)].map(|(circular, label)| {
        segment(label, r.circular == circular, t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_stick(hand, cx, |r| r.circular = circular)))
        })
    });
    let settings = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(presets)
                // Outside the presets: a word, so that the empty selector doesn't look broken.
                .when(r.preset().is_none(), |d| d.child(note(tr().curve_custom, t))),
        )
        .child(both_ways(tr().center_zone, center, r.center, tr().center_sides, t))
        .child(both_ways(tr().edge_zone, edge, r.edge, tr().edge_sides, t))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().ts_body().text_color(t.text).child(tr().stick_shape))
                .child(segmented(shapes, t)),
        );
    let copy = copy_button(view, Part::Stick(hand), t, cx);
    panel(t)
        .gap(px(12.))
        .child(panel::header(view, block, Part::Stick(hand), div().children(copy), t))
        .child(div().flex().items_start().gap(px(28.)).child(curve).child(settings))
        .child(note(now, t))
}

/// `BipolarSliderField`: name and value above; below, what each side does (the one in use is
/// lit). The arrows say which way to drag.
fn both_ways(name: &'static str, control: impl IntoElement, value: i16, sides: [&'static str; 2], t: &Theme) -> Div {
    let side = |text: String, used: bool| div().ts_note().text_color(if used { t.text } else { t.text_faint }).child(text);
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .justify_between()
                .ts_body()
                .text_color(t.text)
                .child(name)
                .child(format!("{}%", value.unsigned_abs())),
        )
        .child(control)
        .child(div().flex().justify_between().child(side(format!("← {}", sides[0]), value < 0)).child(side(format!("{} →", sides[1]), value > 0)))
}

fn percent(v: f32) -> u32 {
    (v * 100.).round() as u32
}

// ---- Trigger ----

fn trigger_panel(view: &AppView, block: &[u8], hand: Hand, live: Option<&RawInput>, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let feel = TriggerFeel::read(block, hand);
    let enabled = view.can_edit();
    let modes = FeelMode::ALL.into_iter().zip(tr().trigger_modes).map(|(mode, label)| {
        segment(label, feel.mode == mode, t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_trigger_mode(hand, mode, cx)))
        })
    });
    let modes = segmented(modes.collect::<Vec<_>>(), t);
    let mut rows: Vec<Div> = Vec::new();
    if feel.mode == FeelMode::Normal {
        let (from, to) = (feel.get(Param::From), feel.get(Param::To));
        let change = cx.listener(move |this, &(from, to): &(i32, i32), _, cx| {
            this.edit_trigger(hand, cx, |f| {
                f.set(Param::From, from as u8);
                f.set(Param::To, to as u8);
            })
        });
        let control = range_slider("trigger-range", (from as i32, to as i32), 0..=255, enabled, t, change);
        rows.push(setting_row(tr().trigger_range, Some(tr().trigger_range_note.into()), with_value(control, range_text(from, to), t), t));
    } else {
        for &param in feel.params() {
            let (value, range) = (feel.get(param), param.range(feel.mode));
            let change = cx.listener(move |this, v: &i32, _, cx| this.edit_trigger(hand, cx, |f| f.set(param, *v as u8)));
            let control = slider(param_id(param), value as i32, *range.start() as i32..=*range.end() as i32, enabled, t, change);
            rows.push(setting_row(param_name(param), None, with_value(control, param_value(param, value), t), t));
        }
    }
    if feel.has_from_start() {
        let on = feel.from_start;
        let switch = toggle("from-start", on, enabled, t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_trigger(hand, cx, |f| f.from_start = !on)))
        });
        rows.push(setting_row(tr().from_start, Some(tr().from_start_note.into()), switch_with_word(on, switch, t), t));
    }
    let copy = copy_button(view, Part::Trigger(hand), t, cx);
    panel(t)
        .child(panel::header(view, block, Part::Trigger(hand), div().children(copy), t))
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .py(px(12.))
                .child(modes)
                .child(note(tr().trigger_mode_notes[feel.mode as usize], t).w_full())
                .when_some(live, |d, raw| d.child(note((tr().trigger_now)(tuning::part_name(Part::Trigger(hand)), percent(travel(raw, hand))), t))),
        )
        .children(rows)
        .child(div().pt(px(8.)).child(note(tr().trigger_ds_note, t)))
}

fn param_id(param: Param) -> &'static str {
    match param {
        Param::From | Param::To => "trigger-range",
        Param::Start => "trigger-start",
        Param::Resistance => "trigger-resistance",
        Param::Pressure => "trigger-pressure",
        Param::Strength => "trigger-strength",
        Param::Frequency => "trigger-frequency",
        Param::Travel => "trigger-travel",
        Param::Intensity => "trigger-intensity",
        Param::Ignore => "trigger-ignore",
        Param::Stroke => "trigger-stroke",
    }
}

fn param_name(param: Param) -> &'static str {
    match param {
        Param::From | Param::To => tr().trigger_range,
        Param::Start => tr().feel_start,
        Param::Resistance => tr().feel_resistance,
        Param::Pressure => tr().feel_pressure,
        Param::Strength => tr().feel_strength,
        Param::Frequency => tr().feel_frequency,
        Param::Travel => tr().feel_travel,
        Param::Intensity => tr().feel_intensity,
        Param::Ignore => tr().feel_ignore,
        Param::Stroke => tr().feel_stroke,
    }
}

/// The frequency is a firmware number, with no known unit, and the intensity is already in %; the
/// rest goes from 0 to 255 and is shown in %.
fn param_value(param: Param, value: u8) -> String {
    match param {
        Param::Frequency => value.to_string(),
        Param::Intensity => format!("{value}%"),
        _ => format!("{}%", percent(value as f32 / 255.)),
    }
}

fn range_text(from: u8, to: u8) -> String {
    format!("{}–{}%", percent(from as f32 / 255.), percent(to as f32 / 255.))
}

// ---- Grips ----

fn grip_panel(view: &AppView, block: &[u8], t: &Theme, cx: &mut Context<AppView>) -> Div {
    let grip = tuning::grip(block);
    let editable = view.can_edit();
    let on = grip.enabled;
    let switch = toggle("grip", on, editable, t).when(editable, |s| {
        s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_grip(cx, |g| g.enabled = !on)))
    });
    let enabled = editable && on;
    let strength = |id: &'static str, name: &'static str, motor: &GripMotor, hand: Hand| {
        let change = cx.listener(move |this, v: &i32, _, cx| {
            this.edit_grip(cx, |g| if hand == Hand::Left { g.left.scale = *v as u8 } else { g.right.scale = *v as u8 })
        });
        let control = slider(id, motor.scale as i32, 0..=100, enabled, t, change);
        setting_row(name, None, with_value(control, format!("{}%", motor.scale), t), t)
    };
    let strengths = [
        strength("grip-left", tr().grip_left, &grip.left, Hand::Left),
        strength("grip-right", tr().grip_right, &grip.right, Hand::Right),
    ];
    let limits = |id: &'static str, name: &'static str, motor: &GripMotor, hand: Hand| {
        let change = cx.listener(move |this, &(min, max): &(i32, i32), _, cx| {
            this.edit_grip(cx, |g| {
                let m = if hand == Hand::Left { &mut g.left } else { &mut g.right };
                (m.min, m.max) = (min as u8, max as u8);
            })
        });
        let control = range_slider(id, (motor.min as i32, motor.max as i32), 0..=255, enabled, t, change);
        setting_row(name, None, with_value(control, range_text(motor.min, motor.max), t), t)
    };
    let ranges = [
        limits("grip-left-range", tr().grip_left_range, &grip.left, Hand::Left),
        limits("grip-right-range", tr().grip_right_range, &grip.right, Hand::Right),
    ];
    panel(t)
        .child(panel::header(view, block, Part::Grip, switch_with_word(on, switch, t), t).pb(px(10.)))
        .children(strengths)
        .children(ranges)
        .child(div().pt(px(8.)).child(note(tr().grip_note, t)))
}
