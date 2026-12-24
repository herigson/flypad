//! Home: the device, DualSense Mode and what the active profile does.
//!
//! What is shown is what was read: without a reading, the values are "–".

use crate::app::{AppView, DsState, Link, Section};
use crate::device::{shown_name, Battery, DeviceSnapshot, Untested};
use crate::editor;
use crate::i18n::tr;
use crate::theme::{Theme, Typography};
use crate::ui::capitalized;
use crate::ui::components::{battery_icon, button, data_row, empty_state, no_controller, note, notice, ButtonKind};
use crate::ui::pad::{self, Side};
use crate::ui::page::{page, panel, stack, Page};
use crate::ui::profiles;
use fd_proto::profile::gyro::Target;
use fd_proto::profile::{Hand, SLOTS};
use gpui::{div, prelude::*, px, ClickEvent, Context, Div};

/// Opacity of a whole block that is unavailable.
const UNAVAILABLE: f32 = 0.45;
const PICTURE_MAX_W: f32 = 400.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let screen = page(tr().home, profiles::switcher(view, t, cx), t);
    match (&view.snapshot, &view.link) {
        // Disconnected with an earlier reading: shows the data dimmed.
        (Some(s), Link::Offline(reason)) => screen
            .child(notice((tr().offline_notice)(&reason.text()), t))
            .child(blocks(view, s, at, t, cx).opacity(UNAVAILABLE)),
        (Some(s), _) => screen.child(blocks(view, s, at, t, cx)),
        (None, Link::Untested(found)) => screen.child(at.columns(untested(found, t), no_controller(view, t))),
        (None, Link::Offline(reason)) => {
            let retry = button("rescan", tr().search_again, ButtonKind::Primary, true, t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.rescan(cx)));
            screen.child(empty_state(tr().not_found_title, tr().not_found_help, Some(retry), t)).child(note(reason.text(), t))
        }
        (None, _) => screen.child(panel(t).child(div().ts_section().text_color(t.text).child(tr().controller)).child(data_row(tr().battery, "–", t))),
    }
}

fn blocks(view: &AppView, s: &DeviceSnapshot, at: &Page, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let picture = pad::picture(view.art(), Side::Front, at.column_inner().min(PICTURE_MAX_W), t);
    at.columns(device(s.model.name, s.battery, s.connect_type, s.firmware.clone(), Some(picture), t), stack().child(ds_mode(view, t, cx)).child(active_profile(view, s, t, cx)))
}

/// A controller the app doesn't know well enough to change: only what it says about itself.
fn untested(found: &Untested, t: &Theme) -> Div {
    device(found.model.name, found.battery, found.connect_type, found.firmware.clone(), None, t)
}

fn device(name: &'static str, battery: Battery, connect_type: u8, firmware: Option<String>, picture: Option<Div>, t: &Theme) -> Div {
    let battery_color = if battery.is_low() { t.warn } else { t.text_muted };
    panel(t)
        .gap(px(20.))
        .py(px(20.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().ts_section().text_color(t.text).child(name))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .when_some(battery.label(), |d, label| d.child(div().ts_body().text_color(battery_color).child(label)))
                        .child(battery_icon(battery, t)),
                ),
        )
        .children(picture.map(|p| div().flex().justify_center().child(p)))
        .child(
            div()
                .flex()
                .flex_col()
                .child(data_row(tr().connection, connection_name(connect_type), t))
                .child(data_row("Firmware", firmware.unwrap_or("–".into()), t)),
        )
}

/// "Dongle", "Cable"... (the heartbeat's connection type).
fn connection_name(connect_type: u8) -> &'static str {
    match connect_type {
        1 => tr().cable,
        2 => "Dongle",
        3 => "Bluetooth",
        _ => "?",
    }
}

fn gyro_target(target: Target) -> &'static str {
    match target {
        Target::Off => tr().off,
        Target::Stick(Hand::Left) => tr().left_stick,
        Target::Stick(Hand::Right) => tr().right_stick,
        Target::Mouse => tr().mouse,
        Target::Unknown(_) => "?",
    }
}

fn ds_mode(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let color = match &view.ds {
        DsState::On(_) => t.accent,
        DsState::Failed(_) => t.error,
        _ => t.text_muted,
    };
    let open = button("open-ds", tr().open, ButtonKind::Normal, true, t).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go(Section::DsMode, cx)));
    panel(t).flex_row().items_center().justify_between().gap(px(16.)).child(
        div()
            .flex()
            .flex_col()
            .child(div().ts_section().text_color(t.text).child(tr().ds_mode))
            .child(div().ts_body().text_color(color).child(capitalized(view.ds.label()))),
    ).child(open)
}

fn active_profile(view: &AppView, s: &DeviceSnapshot, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let block = panel(t).gap(px(8.));
    let Some(p) = s.active_profile() else {
        return block.child(div().ts_section().text_color(t.text).child(tr().active_profile)).child(data_row(tr().remapped_buttons, "–", t));
    };
    let remapped = editor::remapped(&p.keys, s.card);
    // Only with the controller connected and free (no reading in progress and no DualSense Mode).
    // Reading a profile activates it: only worth offering when some profile was saved outside this app.
    let missing_names = (0..SLOTS as u8).any(|slot| view.names.get(slot, &s.slots).is_none());
    let can_read = missing_names && view.can_talk();
    let read = button("read-all", tr().read_all, ButtonKind::Normal, can_read, t)
        .when(can_read, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.read_all_profiles(cx))));
    block
        .child(div().ts_section().text_color(t.text).truncate().child(shown_name(p.slot, &p.name)))
        .child(
            div()
                .flex()
                .flex_col()
                .child(data_row(tr().remapped_buttons, if remapped.is_empty() { tr().none.into() } else { remapped.join(", ") }, t))
                .child(data_row(tr().macros, p.macros.len().to_string(), t))
                .child(data_row(tr().gyro, gyro_target(p.gyro.target), t)),
        )
        .child(note(tr().quick_switch_note, t))
        .when(missing_names, |d| {
            d.child(div().flex().items_center().gap(px(16.)).pt(px(8.)).child(read).child(note(tr().read_all_note, t).flex_1().min_w_0()))
        })
}
