//! DualSense Mode: state, switch (click or Ctrl+D) and what is going on.
//!
//! A principle of the product: it only turns on when the person says so, to play a game that supports the
//! DualSense; it isn't remembered between runs; quitting the app turns it off (closing the window doesn't: it stays in the tray).
//! The live settings (haptics, kick) will get sliders later; their values are already
//! shown here.

use crate::app::{AppView, DsState, Link};
use crate::driver::DriverState;
use crate::editor;
use crate::i18n::tr;
use crate::problem::Problem;
use crate::system::driver::is_included;
use crate::theme::{Theme, Typography};
use crate::ui::components::{button, data_row, heading, note, toggle, ButtonKind};
use crate::ui::page::{page, panel, stack, Page};
use crate::ui::{capitalized, decimal};
use fd_dsmode::{DsMode, PadKind};
use gpui::{div, prelude::*, px, ClickEvent, Context, Div};

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let steam = panel(t).gap(px(8.)).child(heading("Steam", t)).child(note(tr().ds_steam, t));
    let ready = view.driver == DriverState::Ready || view.ds.is_busy() || matches!(view.link, Link::Untested(_));
    let screen = page(tr().ds_mode, None, t).child(if ready { state(view, t, cx) } else { driver(view, t, cx) });
    match &view.ds {
        DsState::On(mode) => screen.child(at.columns(now(mode, t), stack().child(tuning(mode, t)).child(steam))),
        _ => screen.child(at.columns(defaults(t), steam)),
    }
}

/// In place of the switch, which wouldn't work: installing the driver, and then restarting Windows.
fn driver(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let install = |label| {
        let enabled = view.can_install_driver();
        button("install-driver", label, ButtonKind::Primary, enabled, t)
            .when(enabled, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.install_driver(cx))))
    };
    let missing = (tr().driver_missing, tr().driver_missing_help, Some(tr().driver_missing_note));
    let ((title, help, about), action, problem) = match &view.driver {
        _ if !is_included() && !matches!(view.driver, DriverState::NeedsRestart(_)) => {
            ((tr().driver_missing, tr().driver_not_included, None), None, None)
        }
        DriverState::Installing => ((tr().driver_installing, tr().driver_installing_help, None), None, None),
        DriverState::Failed(why) => (missing, Some(install(tr().try_again)), Some(why.text())),
        DriverState::NeedsRestart(problem) => {
            let enabled = !view.has_unsaved();
            let restart = button("restart", tr().driver_restart_now, ButtonKind::Normal, enabled, t)
                .when(enabled, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.restart_windows(cx))));
            let about = (!enabled).then_some(tr().driver_restart_unsaved);
            ((tr().driver_restart, tr().driver_restart_help, about), Some(restart), problem.as_ref().map(Problem::text))
        }
        DriverState::Missing | DriverState::Ready => (missing, Some(install(tr().driver_install)), None),
    };
    panel(t)
        .py(px(20.))
        .gap(px(8.))
        .child(div().flex().items_center().justify_between().child(div().ts_section().text_color(t.text).child(title)).children(action))
        .child(div().max_w(px(680.)).ts_body().text_color(t.text_muted).child(help))
        .when_some(problem, |d, why| d.child(div().ts_body().text_color(t.error).child(why)))
        .when_some(about, |d, about| d.child(note(about, t).max_w(px(680.))))
}

/// The switch, with the state in a word.
fn state(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let color = match &view.ds {
        DsState::On(_) => t.accent,
        DsState::Failed(_) => t.error,
        _ => t.text,
    };
    let on = matches!(view.ds, DsState::On(_) | DsState::Starting);
    // Turning it on needs the controller connected and free; turning it off is always possible.
    let enabled = view.ds.is_on() || view.can_start_ds();
    let blocked = match &view.link {
        Link::Untested(found) => Some((tr().problem_ds_unsupported)(found.model.name)),
        Link::Offline(_) if !enabled => Some(tr().ds_offline.into()),
        _ => None,
    };
    let failure = match &view.ds {
        DsState::Failed(reason) => Some(reason.text()),
        _ => None,
    };
    let switch = toggle("ds-toggle", on, enabled, t)
        .when(enabled, |el| el.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_ds(cx))));
    panel(t)
        .py(px(20.))
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().ts_section().text_color(color).child(capitalized(view.ds.label())))
                .child(switch),
        )
        .child(div().max_w(px(680.)).ts_body().text_color(t.text_muted).child(tr().ds_intro))
        .when_some(blocked, |d, why| d.child(div().ts_body().text_color(t.warn).child(why)))
        .when_some(failure, |d, why| d.child(div().ts_body().text_color(t.error).child(why)))
}

fn pad_name(kind: PadKind) -> &'static str {
    match kind {
        PadKind::UsbipFull => tr().ds_pad_full,
        PadKind::UsbipNoAudio => tr().ds_pad_no_audio,
        PadKind::Flydigi => tr().ds_pad_flydigi,
    }
}

/// Before turning it on: the values that will be used.
fn defaults(t: &Theme) -> Div {
    panel(t)
        .child(heading(tr().ds_live, t).pb(px(6.)))
        .child(data_row(tr().ds_haptics, decimal(1.0, 1), t))
        .child(data_row(tr().ds_kick, (tr().ds_kick_value)(60, 80), t))
        .child(note(tr().ds_defaults_note, t).pt(px(6.)))
}

fn now(mode: &DsMode, t: &Theme) -> Div {
    let stats = mode.stats();
    let remapped = editor::remapped(&mode.session().keys(), mode.controller().card);
    panel(t)
        .child(heading(tr().ds_now, t).pb(px(6.)))
        .child(data_row(tr().controller, mode.controller().name, t))
        .child(data_row(tr().ds_virtual, pad_name(mode.pad_kind()), t))
        .child(data_row(tr().ds_reads, stats.packets.to_string(), t))
        .child(data_row(tr().ds_sent, stats.sent.to_string(), t))
        .child(data_row(tr().remapped_buttons, if remapped.is_empty() { tr().none.into() } else { remapped.join(", ") }, t))
        .when(!remapped.is_empty(), |d| d.child(note(tr().ds_profile_note, t).pt(px(6.))))
}

fn tuning(mode: &DsMode, t: &Theme) -> Div {
    let tuning = mode.tuning();
    let kick = match tuning.kick_level() {
        0 => tr().off.to_string(),
        level => (tr().ds_kick_value)(level, tuning.kick_ms()),
    };
    panel(t)
        .child(heading(tr().ds_live, t).pb(px(6.)))
        .child(data_row(tr().ds_haptics, decimal(tuning.haptics_gain(), 1), t))
        .child(data_row(tr().ds_kick, kick, t))
        .child(note(tr().ds_live_note, t).pt(px(6.)))
}
