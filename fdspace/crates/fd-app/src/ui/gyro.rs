//! Gyroscope: the controller's drawing and, below it, the settings. Clicking a button in the drawing chooses it
//! to turn the gyro on.
//!
//! The motion is shown live as the sensor measures it. What the stick gets from it is computed by the
//! firmware in a way we don't know: the page doesn't simulate it.

use crate::app::{AppView, Select};
use crate::editor;
use crate::i18n::tr;
use crate::theme::{Theme, Typography};
use crate::tuning::{self, GyroKey, Part};
use crate::ui::components::{no_controller, heading, note, segment, segmented, setting_row};
use crate::ui::pad;
use crate::ui::page::{page, panel, Page};
use crate::ui::panel::{self, with_value};
use crate::ui::profiles;
use crate::ui::select;
use crate::ui::slider::{meter, slider};
use fd_proto::input::RawInput;
use fd_proto::profile::gyro::{Activation, Gyro, Target, MAX};
use fd_proto::profile::Hand;
use gpui::{div, prelude::*, px, ClickEvent, Context, Div};

/// Height the settings usually take: the drawing leaves this much room.
const BELOW: f32 = 320.;
const SELECT_W: f32 = 200.;
/// Sensor reading that fills the bar (a quick move of the hands).
const FULL_MOTION: f32 = 8192.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let screen = page(tr().gyro, profiles::switcher(view, t, cx), t);
    let Some(block) = view.shown_block() else {
        return screen.child(no_controller(view, t));
    };
    let live = view.live_input();
    let gyro = Gyro::read(block);
    let in_use = matches!(gyro.target, Target::Stick(_));
    let choice = pad::Choice {
        art: view.art(),
        keys: None,
        selected: gyro.key.filter(|_| in_use),
        enabled: in_use && view.can_edit(),
        on_pick: AppView::pick_gyro_key,
    };
    screen
        .child(pad::both_views(at, BELOW, choice, block, live.as_ref(), t, cx))
        .child(settings(view, block, &gyro, t, cx))
        .child(motion_now(live.as_ref(), t))
}

fn settings(view: &AppView, block: &[u8], gyro: &Gyro, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let enabled = view.can_edit();
    let targets = [Target::Off, Target::Stick(Hand::Left), Target::Stick(Hand::Right)];
    let targets = targets.into_iter().zip(tr().gyro_targets).map(|(target, label)| {
        segment(label, gyro.target == target, t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_gyro(cx, |g| g.target = target)))
        })
    });
    let targets = segmented(targets.collect::<Vec<_>>(), t);
    let about = match gyro.target {
        Target::Off => tr().gyro_off_note,
        Target::Stick(Hand::Left) => tr().gyro_left_note,
        Target::Stick(Hand::Right) => tr().gyro_right_note,
        Target::Mouse | Target::Unknown(_) => tr().gyro_mouse_note,
    };
    let settings = panel(t)
        .child(panel::header(view, block, Part::Gyro, div(), t).pb(px(10.)))
        .child(setting_row(tr().gyro_use, Some(about.into()), targets, t));
    match gyro.target {
        Target::Stick(_) => settings
            .children(stick_rows(view, gyro, t, cx))
            .child(note(tr().gyro_ds_note, t).pt(px(8.)))
            .child(note(tr().gyro_rate_note, t)),
        _ => settings,
    }
}

/// The settings that only matter with the gyro in use.
fn stick_rows(view: &AppView, gyro: &Gyro, t: &Theme, cx: &mut Context<AppView>) -> Vec<Div> {
    let enabled = view.can_edit();
    let ways = [Activation::Toggle, Activation::Hold].into_iter().zip(tr().gyro_ways).map(|(way, label)| {
        segment(label, gyro.activation == way, t).when(enabled, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_gyro(cx, |g| g.activation = way)))
        })
    });
    let ways = segmented(ways.collect::<Vec<_>>(), t);
    let hold = gyro.activation == Activation::Hold;
    let way_note = if hold { tr().gyro_hold_note } else { tr().gyro_toggle_note };

    let mut rows = vec![
        setting_row(tr().gyro_way, Some(way_note.into()), ways, t),
        setting_row(tr().gyro_key, Some(tr().gyro_key_note.into()), key_field(view, gyro, GyroKey::First, t, cx), t),
    ];
    if hold {
        rows.push(setting_row(tr().gyro_second_key, Some(tr().gyro_second_note.into()), key_field(view, gyro, GyroKey::Second, t, cx), t));
    }
    let sensitivity = slider("gyro-sensitivity", gyro.sensitivity as i32, 0..=MAX as i32, enabled, t, {
        cx.listener(|this, v: &i32, _, cx| this.edit_gyro(cx, |g| g.sensitivity = *v as u8))
    });
    let compensation = slider("gyro-compensation", gyro.compensation as i32, 0..=MAX as i32, enabled, t, {
        cx.listener(|this, v: &i32, _, cx| this.edit_gyro(cx, |g| g.compensation = *v as u8))
    });
    rows.push(setting_row(tr().gyro_sensitivity, None, with_value(sensitivity, format!("{}%", gyro.sensitivity), t), t));
    rows.push(setting_row(
        tr().gyro_compensation,
        Some(tr().gyro_compensation_note.into()),
        with_value(compensation, format!("{}%", gyro.compensation), t),
        t,
    ));
    rows
}

/// Field that opens the list of buttons. Only the second one can be left without any.
fn key_field(view: &AppView, gyro: &Gyro, which: GyroKey, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    let enabled = view.can_edit();
    let select = Select::GyroKey(which);
    let open = enabled && view.open_select == Some(select);
    let (id, current) = match which {
        GyroKey::First => ("gyro-key", gyro.key),
        GyroKey::Second => ("gyro-second-key", gyro.second_key),
    };
    let name = |key: Option<u8>| key.map_or(tr().gyro_no_key, editor::key_label);
    let none = (which == GyroKey::Second).then_some(None);
    let list = open.then(|| {
        let items = none.into_iter().chain(tuning::gyro_keys().map(Some)).map(|key| {
            select::option(name(key), key == current, t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_gyro_key(which, key, cx)))
                .into_any_element()
        });
        let items = items.collect();
        select::list(SELECT_W, items, t, cx)
    });
    select::field(id, name(current), SELECT_W, enabled, t)
        .when(enabled, |d| d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_select(select, cx))))
        .children(list)
}

/// The three motions measured now, each in a bar with zero in the middle.
fn motion_now(live: Option<&RawInput>, t: &Theme) -> Div {
    let axes = tr().gyro_axes.into_iter().enumerate().map(|(axis, name)| {
        let moved = live.map_or(0., |raw| raw.gyro[axis] as f32 / FULL_MOTION);
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(div().w(px(150.)).flex_none().ts_note().text_color(t.text_muted).child(name))
            .child(div().flex_1().child(meter(moved, t)))
    });
    panel(t)
        .gap(px(4.))
        .child(heading(tr().gyro_now, t))
        .children(axes)
        .child(note(tr().gyro_now_note, t))
}
