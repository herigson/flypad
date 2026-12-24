//! Buttons & macros: the controller's drawing (front and back) and, below it, the function of the chosen
//! button. Clicking a button in the drawing chooses it.
//!
//! Edits go to the draft; the status bar shows "N unsaved changes" with Save and
//! Discard. The button's macro is in `macro_editor`.

use crate::app::{AppView, Select};
use crate::editor::{self, Turbo};
use crate::i18n::tr;
use crate::theme::{Theme, Typography};
use crate::ui::components::{no_controller, note, segment, segmented, setting_row};
use crate::ui::macro_editor;
use crate::ui::pad;
use crate::ui::page::{page, panel, Page};
use crate::ui::panel::with_value;
use crate::ui::profiles;
use crate::ui::select;
use crate::ui::slider::slider;
use fd_proto::profile::keys;
use fd_proto::profile::write::{TurboActivation, TURBO_MAX};
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, Div};

const SELECT_W: f32 = 210.;
/// Height the button's panel usually takes: the drawing leaves this much room.
const BELOW: f32 = 250.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let screen = page(tr().buttons, profiles::switcher(view, t, cx), t);
    let Some(block) = view.shown_block() else {
        return screen.child(no_controller(view, t));
    };
    let choice = pad::Choice { art: view.art(), keys: None, selected: Some(view.selected_key), enabled: view.can_edit(), on_pick: AppView::select_key };
    screen.child(pad::both_views(at, BELOW, choice, block, view.live_input().as_ref(), t, cx)).child(key_panel(view, block, at, t, cx))
}

/// The button chosen in the drawing and its function.
fn key_panel(view: &AppView, block: &[u8], at: &Page, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let key = view.selected_key;
    let current = editor::mapping(block, key);
    let changed = view.saved_block().is_some_and(|saved| editor::key_changed(saved, block, key));
    let editable = view.can_edit();
    let open = editable && view.open_select == Some(Select::Function);
    let field = select::field(("select", key as u32), editor::target_label(key, current), SELECT_W, editable, t)
        .when(editable, |d| d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_select(Select::Function, cx))))
        .when(open, |d| d.child(options_list(key, current, editor::can_add_macro(block), t, cx)));
    let the_macro = view.selected_macro();
    // The extra ones have their name printed on the controller (M1 to M6) and the place where they are.
    let (name, place) = if editor::is_extra(key) { (keys::key_name(key), Some(editor::key_label(key))) } else { (editor::key_label(key), None) };
    let title = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(div().ts_section().text_color(t.text).child(name))
        .when_some(place, |d, place| d.child(div().ts_body().text_color(t.text_muted).child(place)))
        // Changed and not saved: a word, not only a color.
        .when(changed, |d| d.child(note(tr().changed, t)));
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(px(12.))
        .child(field)
        .when_some(the_macro.as_ref(), |d, m| d.children(macro_editor::controls(view, m, t, cx)));
    panel(t)
        .gap(px(14.))
        .child(div().flex().flex_wrap().items_center().justify_between().gap(px(12.)).child(title).child(controls))
        .child(match &the_macro {
            Some(m) => macro_editor::render(view, m, at, t, cx),
            None => turbo_row(key, current, editable, t, cx),
        })
        .when(editor::is_provisional(key), |d| d.child(div().ts_note().text_color(t.warn).child(tr().paddles_note)))
}

/// The button's turbo: off, while held or toggled by each press; and its frequency.
fn turbo_row(key: u8, current: keys::KeyMapping, editable: bool, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let turbo = Turbo::of(current);
    if !editor::can_turbo(key, current) {
        return setting_row("Turbo", None, note(tr().turbo_needs_function, t), t);
    }
    let modes = [(None, tr().turbo_off), (Some(TurboActivation::Hold), tr().turbo_hold), (Some(TurboActivation::Toggle), tr().turbo_toggle)];
    let segments = modes.map(|(mode, label)| {
        segment(label, turbo.map(|t| t.activation) == mode, t).when(editable, |s| {
            s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // Changing the mode keeps the chosen frequency.
                let next = mode.map(|activation| turbo.map_or(Turbo::new(activation), |now| Turbo { activation, ..now }));
                this.set_key_turbo(key, next, cx);
            }))
        })
    });
    let rate = turbo.map(|now| {
        let change = cx.listener(move |this, value: &i32, _, cx| this.set_key_turbo(key, Some(Turbo { frequency: *value as u8, ..now }), cx));
        let control = slider("turbo-rate", now.frequency as i32, 1..=TURBO_MAX as i32, editable, t, change);
        setting_row(tr().turbo_speed, None, with_value(control, (tr().turbo_rate)(now.frequency), t), t)
    });
    div().flex().flex_col().child(setting_row("Turbo", None, segmented(segments, t), t)).children(rate)
}

/// The possible functions of `key`: "not remapped", macro and the other buttons.
fn options_list(key: u8, current: keys::KeyMapping, can_add_macro: bool, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    let current_name = editor::target_label(key, current);
    let is_macro = current == keys::KeyMapping::Macro;
    let mut items: Vec<AnyElement> = editor::options_for(key)
        .into_iter()
        .map(|(to, name)| {
            let selected = !is_macro && name == current_name;
            select::option(name, selected, t).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_key_function(key, to, cx))).into_any_element()
        })
        .collect();
    // Right after "not remapped", so that it isn't hidden at the end of the list.
    if is_macro || can_add_macro {
        let choice = select::option(tr().macro_option, is_macro, t).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.use_macro(cx)));
        items.insert(1, choice.into_any_element());
    }
    select::list(SELECT_W, items, t, cx)
}
