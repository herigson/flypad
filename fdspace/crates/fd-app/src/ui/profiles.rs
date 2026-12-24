//! The 4 profiles, at the top of the pages that change a profile. Choosing one activates it on the controller,
//! which only lets the active profile be saved. Beside them, the active profile's menu: rename and restore.

use crate::app::{AppView, EditTarget, Select};
use crate::device::{shown_name, DeviceSnapshot};
use crate::editor;
use crate::i18n::tr;
use crate::restore::{Origin, Restorable};
use crate::theme::{size, Theme, Typography};
use crate::ui::components::{heading, icon_button, note, tooltip};
use crate::ui::icon::Icon;
use crate::ui::select;
use fd_proto::profile::SLOTS;
use gpui::{deferred, div, prelude::*, px, AnyElement, ClickEvent, Context, Div, FontWeight};

const MENU_W: f32 = 360.;
/// A long name is cut: all 4 have to fit next to the title in the smallest window.
const NAME_MAX_W: f32 = 116.;

/// `None` without a reading of the controller: there is no profile to show.
pub fn switcher(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Option<Div> {
    let snapshot = view.snapshot.as_ref()?;
    let block = view.shown_block()?;
    let slots = (0..SLOTS as u8).map(|slot| profile(view, snapshot, block, slot, t, cx)).collect::<Vec<_>>();
    let renaming = view.editing.as_ref().is_some_and(|e| e.target == EditTarget::ProfileName);
    let bar = div().flex().h(px(size::CONTROL_H + 4.)).p(px(4.)).gap(px(2.)).rounded(px(10.)).bg(t.panel).children(slots);
    Some(
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .child(bar)
            .child(menu(view, t, cx))
            .when(renaming, |d| {
                let hint = div().px(px(10.)).py(px(6.)).rounded(px(6.)).bg(t.control).shadow_md().child(note(tr().rename_note, t).whitespace_nowrap());
                // `deferred`: on top of the panel that comes after.
                d.child(deferred(div().absolute().top(px(size::CONTROL_H + 8.)).right_0().child(hint)).priority(1))
            }),
    )
}

fn profile(view: &AppView, snapshot: &DeviceSnapshot, block: &[u8], slot: u8, t: &Theme, cx: &mut Context<AppView>) -> AnyElement {
    let active = slot == snapshot.slots.active;
    if let Some(edit) = view.editing.as_ref().filter(|e| active && e.target == EditTarget::ProfileName) {
        return div().flex().items_center().w(px(140.)).px(px(2.)).child(edit.field.clone()).into_any_element();
    }
    let switching = view.switching == Some(slot);
    let clickable = view.can_switch_to(slot);
    let name = if switching {
        tr().activating.to_string()
    } else if active {
        // The active one shows the draft's name.
        shown_name(slot, &editor::name(block))
    } else {
        shown_name(slot, view.names.get(slot, &snapshot.slots).unwrap_or_default())
    };
    let hover = t.control;
    // What the click does, or why it does nothing now.
    let about = view.switch_blocker().unwrap_or_else(|| tr().choose_profile_note.into());
    div()
        .id(("profile", slot as u32))
        .flex()
        .items_center()
        .h_full()
        .px(px(12.))
        .rounded(px(7.))
        .ts_body()
        .map(|d| match (active, clickable) {
            (true, _) => d.bg(t.accent).text_color(t.on_accent).font_weight(FontWeight::SEMIBOLD),
            (_, true) => d.text_color(t.text_muted),
            (_, false) => d.text_color(t.text_faint),
        })
        .when(!active, |d| d.tooltip(tooltip(about, t)))
        .when(clickable, |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.switch_profile(slot, cx)))
        })
        .child(div().max_w(px(NAME_MAX_W)).truncate().child(name))
        .into_any_element()
}

/// Rename and restore the active profile.
fn menu(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let enabled = view.can_edit();
    let open = enabled && view.open_select == Some(Select::Profile);
    div()
        .relative()
        .child(
            icon_button("profile-menu", Icon::More, (!open).then_some(tr().profile_menu), enabled, t)
                .when(enabled, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_profile_menu(cx)))),
        )
        .when(open, |d| d.child(select::list(MENU_W, menu_items(view, t, cx), t, cx)))
}

fn menu_items(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Vec<AnyElement> {
    let slot = view.active_slot().unwrap_or(0);
    let copies = view.restorable.iter().filter(|r| r.origin != Origin::Factory).count();
    let about = if copies == 0 { tr().restore_none } else { tr().restore_note };
    let rename = select::row("rename", t).child(tr().rename).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
        this.close_select(cx);
        this.start_editing(EditTarget::ProfileName, window, cx)
    }));
    let restore = div()
        .flex()
        .flex_col()
        .mt(px(6.))
        .px(px(10.))
        .pt(px(12.))
        .pb(px(6.))
        .border_t_1()
        .border_color(t.rail)
        .child(heading(tr().restore, t))
        .child(note(about, t));
    let mut items = vec![rename.into_any_element(), restore.into_any_element()];
    items.extend(view.restorable.iter().enumerate().map(|(i, r)| copy_row(i, slot, r, t, cx)));
    items
}

/// "35 min ago   FPS   3 changes".
fn copy_row(index: usize, slot: u8, r: &Restorable, t: &Theme, cx: &mut Context<AppView>) -> AnyElement {
    let (when, name) = match r.origin {
        Origin::Factory => (tr().restore_factory.to_string(), String::new()),
        Origin::FirstCopy => (tr().restore_first_copy.to_string(), shown_name(slot, &editor::name(&r.block))),
        Origin::Copy { minutes_ago } => ((tr().minutes_ago)(minutes_ago), shown_name(slot, &editor::name(&r.block))),
    };
    select::row(format!("restore-{index}"), t)
        .child(div().flex_none().w(px(120.)).child(when))
        .child(div().flex_1().min_w_0().truncate().text_color(t.text_muted).child(name))
        .child(div().flex_none().ts_note().text_color(t.text_faint).child((tr().differences)(r.differences)))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.restore(index, cx)))
        .into_any_element()
}
