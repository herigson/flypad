//! Basic components (DESIGN.md, section 6).
//!
//! Functions that return styled elements; the caller adds the `on_click`.
//! No loose colors: everything comes from the [`Theme`].

use crate::app::{AppView, Link};
use crate::device::Battery;
use crate::i18n::tr;
use crate::theme::{size, Theme, Typography};
use crate::ui::icon::{icon, Icon};
use gpui::{div, prelude::*, px, AnyView, App, Context, Div, ElementId, FontWeight, SharedString, Stateful, Window};

const RADIUS: f32 = 8.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// `control` background.
    Normal,
    /// `accent` background. At most one per page.
    Primary,
    /// Only the text: the way out next to the main action.
    Quiet,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: ButtonKind, enabled: bool, t: &Theme) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(size::CONTROL_H))
        .px(px(14.))
        .rounded(px(RADIUS))
        .ts_body()
        .whitespace_nowrap()
        .child(label.into());
    if !enabled {
        return base.text_color(t.text_faint).when(kind != ButtonKind::Quiet, |d| d.bg(t.control).opacity(0.6));
    }
    let hover = t.control_hover;
    let base = base.cursor_pointer();
    match kind {
        ButtonKind::Normal => base.bg(t.control).text_color(t.text).hover(move |s| s.bg(hover)),
        ButtonKind::Primary => base.bg(t.accent).text_color(t.on_accent).font_weight(FontWeight::SEMIBOLD).hover(|s| s.opacity(0.9)),
        ButtonKind::Quiet => base.text_color(t.text_muted).hover(move |s| s.bg(hover)),
    }
}

/// Square button with only an icon; `about` shows with the pointer over it.
pub fn icon_button(id: impl Into<ElementId>, shape: Icon, about: Option<&'static str>, enabled: bool, t: &Theme) -> Stateful<Div> {
    let hover = t.control_hover;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size::CONTROL_H))
        .rounded(px(RADIUS))
        .child(icon(shape, 18., if enabled { t.text_muted } else { t.rail }))
        .when_some(about, |d, about| d.tooltip(tooltip(about, t)))
        .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
}

/// An on/off switch. The state also goes in a word beside it (color is never the only sign): see
/// [`switch_with_word`].
pub fn toggle(id: impl Into<ElementId>, on: bool, enabled: bool, t: &Theme) -> Stateful<Div> {
    let (track, knob) = if on { (t.accent, t.on_accent) } else { (t.rail, t.knob) };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .w(px(40.))
        .h(px(24.))
        .p(px(4.))
        .rounded(px(12.))
        .bg(track)
        .when(on, |d| d.justify_end())
        .child(div().size(px(16.)).rounded(px(8.)).bg(knob))
        .map(|d| if enabled { d.cursor_pointer() } else { d.opacity(0.45) })
}

/// A shortcut's key, in the list of shortcuts in Settings.
pub fn kbd(keys: impl Into<SharedString>, t: &Theme) -> Div {
    div().flex_none().px(px(8.)).py(px(2.)).rounded(px(6.)).bg(t.control).ts_note().text_color(t.text_muted).whitespace_nowrap().child(keys.into())
}

/// A row of data: label on the left, value on the right. A long value is cut, it doesn't wrap.
pub fn data_row(label: impl Into<SharedString>, value: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .h(px(size::ROW_H))
        .ts_body()
        .child(div().flex_none().text_color(t.text_muted).child(label.into()))
        .child(div().min_w_0().truncate().text_color(t.text).child(value.into()))
}

/// A setting: name and explanation on the left, control on the right, thin line above.
pub fn setting_row(name: impl Into<SharedString>, note: Option<SharedString>, control: impl IntoElement, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(24.))
        .min_h(px(size::SETTING_ROW_H))
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .flex()
                .flex_col()
                // The text gives way (it wraps), never the control.
                .flex_1()
                .py(px(8.))
                .min_w_0()
                .child(div().ts_body().text_color(t.text).child(name.into()))
                .when_some(note, |d, n| d.child(div().ts_note().text_color(t.text_faint).child(n))),
        )
        .child(div().flex_none().child(control))
}

/// Battery in 5 bars (the Apex 5 reports 5 levels). Low (1 of 5 or less) in `warn`;
/// charging, with a bolt.
pub fn battery_icon(battery: Battery, t: &Theme) -> Div {
    let color = if battery.is_low() { t.warn } else { t.accent };
    let bars = (0..5u8).map(|i| div().w(px(5.)).h(px(11.)).rounded(px(1.)).bg(if i < battery.level { color } else { t.rail }));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .when(battery.charging, |d| d.child(icon(Icon::Bolt, 14., color)))
        .children(bars)
}

/// Warning in `warn` at the top of the page (e.g. controller disconnected).
pub fn notice(text: impl Into<SharedString>, t: &Theme) -> Div {
    div().px(px(16.)).py(px(10.)).rounded(px(RADIUS)).bg(t.panel).ts_body().text_color(t.warn).child(text.into())
}

/// Choice between a few short options, inside a panel.
pub fn segmented(segments: impl IntoIterator<Item = Stateful<Div>>, t: &Theme) -> Div {
    div().flex().flex_none().h(px(size::CONTROL_H)).p(px(3.)).gap(px(2.)).rounded(px(RADIUS)).bg(t.bg).children(segments)
}

/// An option of the [`segmented`]; the caller adds the `on_click`.
pub fn segment(label: &'static str, active: bool, t: &Theme) -> Stateful<Div> {
    let hover = t.text;
    div()
        .id(label)
        .flex()
        .items_center()
        .h_full()
        .px(px(12.))
        .rounded(px(6.))
        .cursor_pointer()
        .ts_body()
        .whitespace_nowrap()
        .map(|d| match active {
            true => d.bg(t.active).text_color(t.text).font_weight(FontWeight::SEMIBOLD),
            false => d.text_color(t.text_muted).hover(move |s| s.text_color(hover)),
        })
        .child(label)
}

/// The switch with "on" or "off" beside it.
pub fn switch_with_word(on: bool, switch: impl IntoElement, t: &Theme) -> Div {
    let word = if on { crate::i18n::tr().on } else { crate::i18n::tr().off };
    div().flex().items_center().flex_none().gap(px(10.)).child(div().ts_body().text_color(t.text_muted).child(word)).child(switch)
}

/// Title of a block (`heading`).
pub fn heading(text: impl Into<SharedString>, t: &Theme) -> Div {
    div().ts_heading().text_color(t.text).child(text.into())
}

/// Note (`note`), in `text-faint`.
pub fn note(text: impl Into<SharedString>, t: &Theme) -> Div {
    div().ts_note().text_color(t.text_faint).child(text.into())
}

/// What is missing, what to do and (optionally) an action. No illustration.
pub fn empty_state(what: impl Into<SharedString>, todo: impl Into<SharedString>, action: Option<Stateful<Div>>, t: &Theme) -> Div {
    super::page::panel(t)
        .gap(px(8.))
        .py(px(24.))
        .child(div().ts_section().text_color(t.text).child(what.into()))
        .child(div().max_w(px(560.)).ts_body().text_color(t.text_muted).child(todo.into()))
        .when_some(action, |d, a| d.child(div().pt(px(8.)).flex().child(a)))
}

/// In place of the settings, when there is no controller to change: why, and what to do.
pub fn no_controller(view: &AppView, t: &Theme) -> Div {
    match &view.link {
        Link::Untested(found) => empty_state((tr().untested_title)(found.model.name), tr().untested_help, None, t),
        _ => empty_state(tr().not_found_title, tr().not_found_help, None, t),
    }
}

/// Text that shows with the pointer resting on top, for `.tooltip(...)`.
pub fn tooltip(text: impl Into<SharedString>, t: &Theme) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (text, theme) = (text.into(), *t);
    move |_, cx| cx.new(|_| Tooltip { text: text.clone(), theme }).into()
}

struct Tooltip {
    text: SharedString,
    theme: Theme,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = &self.theme;
        div().max_w(px(320.)).px(px(10.)).py(px(6.)).rounded(px(6.)).bg(t.control).shadow_md().ts_note().font_family(crate::theme::FONT).text_color(t.text).child(self.text.clone())
    }
}
