//! Status bar: only there when there is something to say. What is going on and, on the right, the actions of the
//! moment (save and discard). States of a save: DESIGN.md, section 8.

use crate::app::{AppView, DsState, Link, Section};
use crate::dock::DockTask;
use crate::editor::{self, Draft, SaveState};
use crate::i18n::tr;
use crate::theme::{size, Theme, Typography};
use crate::ui::components::{button, ButtonKind};
use crate::ui::page::{MAX_W, PAD_X};
use gpui::{div, prelude::*, px, ClickEvent, Context, Div, Rgba, SharedString};

pub fn render(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Option<Div> {
    let of_dock = if view.section == Section::Dock { dock_status(view, t, cx) } else { None };
    let (text, color, actions) = of_dock.or_else(|| controller_status(view, t, cx))?;
    let row = div()
        .size_full()
        .max_w(px(MAX_W))
        .mx_auto()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(20.))
        // A failure has to fit whole: up to 2 lines.
        .child(div().ts_body().text_color(color).line_clamp(2).min_w_0().child(text))
        .children(actions);
    Some(div().flex_none().h(px(size::STATUS_BAR_H)).px(px(PAD_X)).border_t_1().border_color(t.line).child(row))
}

/// What to say, in which color, and the actions of the moment.
type Status = (SharedString, Rgba, Option<Div>);

/// On the dock's page, its light; `None` = nothing to say, and the status bar shows the controller.
fn dock_status(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Option<Status> {
    let pending = view.dock.draft.is_some();
    Some(match &view.dock.task {
        DockTask::Saving => (tr().saving_dock.into(), t.text, None),
        DockTask::Saved => (tr().saved_dock.into(), t.text, None),
        DockTask::SaveFailed(why) if pending => ((tr().failed_dock)(&why.text_for_dock()).into(), t.error, Some(dock_actions(view, tr().try_again, t, cx))),
        _ if pending => (tr().pending_dock.into(), t.text_muted, Some(dock_actions(view, tr().save_dock, t, cx))),
        _ => return None,
    })
}

fn dock_actions(view: &AppView, save_label: &'static str, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let enabled = view.dock.is_ready();
    actions(
        button("discard-light", tr().discard, ButtonKind::Quiet, true, t).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.discard_light(cx))),
        button("save-light", save_label, ButtonKind::Primary, enabled, t)
            .when(enabled, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_light(cx)))),
    )
}

fn controller_status(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Option<Status> {
    Some(match (&view.save, &view.draft) {
        // Whoever is recording looks at the controller: the warning and the stop button are always in sight.
        _ if view.capture.is_some() => ((tr().macro_recording)(view.presses().len()).into(), t.text, Some(stop_capture(t, cx))),
        (SaveState::Saving, _) => (tr().saving.into(), t.text, None),
        (SaveState::Done(what), _) => (what.text().into(), t.text, None),
        (SaveState::Failed(kind, why), Some(d)) => (editor::failure_text(*kind, why).into(), t.error, Some(save_actions(view, d, tr().try_again, t, cx))),
        (SaveState::Idle, Some(d)) => match (view.save_blocker(), d.is_uncertain()) {
            // If it can't be saved now, why.
            (Some(why), _) => (why.into(), t.warn, Some(save_actions(view, d, tr().save, t, cx))),
            (None, true) => (tr().uncertain_draft.into(), t.warn, Some(save_actions(view, d, tr().save, t, cx))),
            (None, false) => ((tr().pending)(d.changes()).into(), t.text_muted, Some(save_actions(view, d, tr().save, t, cx))),
        },
        (_, None) => {
            let (text, color) = activity(view, t)?;
            (text.into(), color, None)
        }
    })
}

/// What the app is doing when there is no save pending.
fn activity(view: &AppView, t: &Theme) -> Option<(&'static str, Rgba)> {
    if view.reading_all {
        return Some((tr().doing_read_all, t.text_muted));
    }
    match (&view.ds, &view.link) {
        (DsState::Starting, _) => Some((tr().doing_ds_start, t.text_muted)),
        (DsState::Stopping, _) => Some((tr().doing_ds_stop, t.text_muted)),
        (_, Link::Offline(_)) => Some((tr().offline_status, t.warn)),
        // Only the first reading takes a while; the others would make the status bar flicker.
        (_, Link::Reading) if view.snapshot.is_none() => Some((tr().doing_read, t.text_muted)),
        _ => None,
    }
}

fn stop_capture(t: &Theme, cx: &mut Context<AppView>) -> Div {
    div().flex_none().child(
        button("stop-capture", tr().macro_stop, ButtonKind::Primary, true, t).on_click(cx.listener(|this, _: &ClickEvent, _, _| this.stop_capture())),
    )
}

/// Discard and save.
fn save_actions(view: &AppView, draft: &Draft, save_label: &'static str, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let can_save = view.save_blocker().is_none();
    // After an uncertain save, discarding means saving back: that needs the controller too.
    let undo = draft.is_uncertain();
    let can_discard = !undo || can_save;
    actions(
        button("discard", if undo { tr().undo } else { tr().discard }, ButtonKind::Quiet, can_discard, t)
            .when(can_discard, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.discard(cx)))),
        button("save", save_label, ButtonKind::Primary, can_save, t)
            .when(can_save, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_to_controller(cx)))),
    )
}

fn actions(discard: impl IntoElement, save: impl IntoElement) -> Div {
    div().flex().flex_none().items_center().gap(px(8.)).child(discard).child(save)
}
