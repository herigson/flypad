//! Side menu: the sections, with Settings at the bottom, and the device with its battery.

use crate::app::{AppView, Link, Section};
use crate::i18n::tr;
use crate::theme::{size, Theme, Typography};
use crate::ui::components::{battery_icon, note};
use crate::ui::icon::{icon, Icon};
use gpui::{div, prelude::*, px, ClickEvent, Context, Div};

pub fn render(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let (last, others) = Section::ALL.split_last().expect("there are sections");
    let items = others.iter().map(|&section| nav_item(view, section, t, cx)).collect::<Vec<_>>();
    div()
        .w(px(size::SIDEBAR_W))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(12.))
        .bg(t.side)
        .children(items)
        .child(div().flex_1())
        .child(nav_item(view, *last, t, cx))
        .child(device(view, t))
}

fn section_icon(section: Section) -> Icon {
    match section {
        Section::Home => Icon::Home,
        Section::DsMode => Icon::DualSense,
        Section::Sticks => Icon::Sticks,
        Section::Buttons => Icon::Buttons,
        Section::Gyro => Icon::Gyro,
        Section::Lights => Icon::Lights,
        Section::Screen => Icon::Screen,
        Section::Dock => Icon::Dock,
        Section::Settings => Icon::Settings,
    }
}

fn nav_item(view: &AppView, section: Section, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    let selected = view.section == section;
    let ds_on = section == Section::DsMode && view.ds.is_on();
    let (hover, hover_text) = (t.panel, t.text);
    let color = if selected { t.text } else { t.text_muted };
    // "DualSense Mode" wouldn't fit with "on" beside it.
    let name = if section == Section::DsMode { "DualSense" } else { section.title() };
    div()
        .id(section.title())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .h(px(38.))
        .px(px(12.))
        .rounded(px(8.))
        .cursor_pointer()
        .map(|d| if selected { d.ts_heading().bg(t.panel) } else { d.ts_body() })
        .text_color(color)
        .hover(move |s| s.bg(hover).text_color(hover_text))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go(section, cx)))
        .child(icon(section_icon(section), 18., color))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .when(ds_on, |d| d.child(div().ts_note().text_color(t.accent).child(tr().on)))
}

fn device(view: &AppView, t: &Theme) -> Div {
    let name = match (&view.link, &view.snapshot) {
        (Link::Untested(found), _) => found.model.name,
        (_, Some(s)) => s.model.name,
        _ => tr().controller,
    };
    // Battery only with the controller connected; once disconnected, the last reading no longer holds.
    let status = match (&view.link, &view.snapshot) {
        (Link::Offline(_), _) => div().ts_note().text_color(t.warn).child(tr().disconnected),
        (Link::Untested(found), _) => battery_icon(found.battery, t),
        (_, Some(s)) => battery_icon(s.battery, t),
        _ => note(tr().reading, t),
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .mt(px(8.))
        .pt(px(12.))
        .pb(px(4.))
        .px(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(div().ts_heading().text_color(t.text).child(name))
        .child(status)
}
