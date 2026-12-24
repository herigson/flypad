//! Dock (Ctrl+8): its light and options. The light goes through the draft, with "Save to dock" on the
//! status bar; the options take effect right away.

use crate::app::{AppView, Select};
use crate::color::Lamp;
use crate::dock::{DockLink, DockTask};
use crate::i18n::tr;
use crate::theme::{Theme, Typography};
use crate::ui::color;
use crate::ui::components::{button, empty_state, note, segment, segmented, setting_row, switch_with_word, toggle, ButtonKind};
use crate::ui::page::{page, panel, Page};
use crate::ui::panel::{self, with_value};
use crate::ui::select;
use crate::ui::slider::slider;
use fd_proto::dock::light::{Direction, Effect, Light, BRIGHTNESS};
use fd_proto::dock::Setting;
use gpui::{div, prelude::*, px, ClickEvent, Context, Div};

const SELECT_W: f32 = 230.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let screen = page(tr().dock, None, t);
    match (&view.dock.link, view.dock.light()) {
        (DockLink::Absent, _) => screen.child(empty_state(tr().dock_absent, tr().dock_absent_help, None, t)),
        (DockLink::Failed(why), _) => {
            let retry = button("dock-retry", tr().try_again, ButtonKind::Normal, true, t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.read_dock(cx)));
            screen.child(empty_state(tr().dock_failed, why.text_for_dock(), Some(retry), t))
        }
        (_, None) => screen.child(note(tr().doing_dock_read, t)),
        (_, Some(light)) => screen.child(at.columns(light_block(view, &light, t, cx), options(view, t, cx))),
    }
}

// ---- Light ----

fn light_block(view: &AppView, light: &Light, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let controls = light.effect.controls();
    let enabled = view.dock.is_ready();
    let mut rows = vec![setting_row(tr().effect, None, effect_field(view, light, t, cx), t)];
    rows.extend(color::colors(view, Lamp::Dock, vec![], t, cx));
    if controls.brightness {
        let change = cx.listener(|this, v: &i32, _, cx| this.edit_dock_light(cx, |l| l.brightness = *v as u8));
        let control = slider("dock-brightness", light.brightness as i32, *BRIGHTNESS.start() as i32..=*BRIGHTNESS.end() as i32, enabled, t, change);
        rows.push(setting_row(tr().brightness, None, with_value(control, format!("{}%", light.brightness), t), t));
    }
    if let Some((speed, range)) = light.speed() {
        let (min, max) = (*range.start(), *range.end());
        let change = cx.listener(|this, v: &i32, _, cx| this.edit_dock_light(cx, |l| l.set_speed(*v as u8)));
        let control = slider("dock-speed", speed as i32, min as i32..=max as i32, enabled, t, change);
        rows.push(setting_row(tr().speed, None, with_value(control, (tr().out_of)(speed, max), t), t));
    }
    if controls.direction {
        let segments = Direction::ALL.into_iter().zip(tr().directions).map(|(direction, label)| {
            segment(label, light.direction == direction, t).when(enabled, |s| {
                s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_dock_light(cx, |l| l.direction = direction)))
            })
        });
        let segments = segmented(segments.collect::<Vec<_>>(), t);
        rows.push(setting_row(tr().direction, None, segments, t));
    }
    panel(t)
        .child(panel::title(tr().light_title, view.dock.draft.is_some(), div(), t).pb(px(10.)))
        .child(option_row(view, Setting::LedSync, tr().dock_sync, tr().dock_sync_note, t, cx))
        .children(rows)
}

fn effect_name(effect: Effect) -> &'static str {
    match Effect::CHOICES.iter().position(|&e| e == effect) {
        Some(i) => tr().dock_effects[i],
        None => tr().dock_effect_custom,
    }
}

fn effect_field(view: &AppView, light: &Light, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    let enabled = view.dock.is_ready();
    let current = light.effect;
    let list = (enabled && view.open_select == Some(Select::DockEffect)).then(|| {
        let items = Effect::CHOICES.map(|effect| {
            select::option(effect_name(effect), effect == current, t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_effect(effect, cx)))
                .into_any_element()
        });
        select::list(SELECT_W, items.into(), t, cx)
    });
    select::field("dock-effect", effect_name(current), SELECT_W, enabled, t)
        .when(enabled, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_select(Select::DockEffect, cx))))
        .children(list)
}

// ---- Options ----

fn options(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let failed = match &view.dock.task {
        DockTask::OptionFailed(why) => Some((tr().option_failed)(&why.text_for_dock())),
        _ => None,
    };
    let firmware = view.dock.state.as_ref().and_then(|s| s.info.firmware.as_deref());
    panel(t)
        .child(panel::title(tr().options_title, false, note(format!("Firmware {}", firmware.unwrap_or("–")), t), t).pb(px(10.)))
        .child(option_row(view, Setting::AnimationWhenCharging, tr().dock_battery, tr().dock_battery_note, t, cx))
        .child(option_row(view, Setting::SleepWhenCharging, tr().dock_sleep, tr().dock_sleep_note, t, cx))
        .child(option_row(view, Setting::CloseWithSystem, tr().dock_with_pc, tr().dock_with_pc_note, t, cx))
        .when_some(failed, |d, why| d.child(div().pt(px(8.)).ts_note().text_color(t.error).child(why)))
        .child(div().pt(px(8.)).child(note(tr().dock_options_note, t)))
}

fn option_row(view: &AppView, setting: Setting, name: &'static str, about: &'static str, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let on = view.dock.is_on(setting);
    let enabled = view.dock.is_ready();
    let switch = toggle(name, on, enabled, t)
        .when(enabled, |s| s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_dock_option(setting, cx))));
    setting_row(name, Some(about.into()), switch_with_word(on, switch, t), t)
}
