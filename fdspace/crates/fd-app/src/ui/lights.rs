//! Lights (Ctrl+6): the controller's light, which is part of the profile. Nothing changes on it until saved.

use crate::app::{AppView, Select};
use crate::color::Lamp;
use crate::i18n::tr;
use crate::theme::Theme;
use crate::tuning::Part;
use crate::ui::color;
use crate::ui::components::{empty_state, icon_button, no_controller, note, setting_row, switch_with_word, toggle};
use crate::ui::icon::Icon;
use crate::ui::light_preview::light_preview;
use crate::ui::page::{page, panel, stack, Page};
use crate::ui::panel::{self, with_value};
use crate::ui::profiles;
use crate::ui::select;
use crate::ui::slider::slider;
use fd_proto::dock::Setting;
use fd_proto::profile::light::{Effect, Light, BRIGHTNESS, PERIOD};
use gpui::{div, prelude::*, px, ClickEvent, Context, Div, Stateful};

const SELECT_W: f32 = 230.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let screen = page(tr().lights, profiles::switcher(view, t, cx), t);
    let Some(block) = view.shown_block() else {
        return screen.child(no_controller(view, t));
    };
    match view.light() {
        Some(light) => {
            let controls = stack().child(settings(view, block, &light, t, cx)).child(options(view, &light, t, cx));
            screen.child(at.columns(preview(view, &light, t, at), controls))
        }
        None => screen.child(empty_state(tr().light_unknown, tr().light_unknown_help, None, t)),
    }
}

fn preview(view: &AppView, light: &Light, t: &Theme, at: &Page) -> Div {
    let with_window = view.snapshot.as_ref().is_some_and(|s| s.card.lit_window.contains(&s.device_type));
    let picture = light_preview(light, view.lights.preview_at, view.art(), with_window, at.picture_width(), t);
    panel(t)
        .child(panel::title(tr().preview, false, div(), t).pb(px(10.)))
        .child(div().flex().justify_center().py(px(12.)).child(picture))
}

fn settings(view: &AppView, block: &[u8], light: &Light, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let enabled = view.can_edit();
    let mut rows = vec![setting_row(tr().effect, None, effect_field(view, light, t, cx), t)];
    let actions = color_actions(light, enabled, t, cx);
    rows.extend(color::colors(view, Lamp::Controller, actions, t, cx));
    if light.effect.has_brightness() {
        let change = cx.listener(|this, v: &i32, _, cx| this.edit_light(cx, |l| l.brightness = *v as u8));
        let control = slider("light-brightness", light.brightness as i32, *BRIGHTNESS.start() as i32..=*BRIGHTNESS.end() as i32, enabled, t, change);
        rows.push(setting_row(tr().brightness, None, with_value(control, format!("{}%", light.brightness), t), t));
    }
    if light.effect.has_period() {
        let change = cx.listener(|this, v: &i32, _, cx| this.edit_light(cx, |l| l.period = *v as u8));
        let control = slider("light-period", light.period as i32, *PERIOD.start() as i32..=*PERIOD.end() as i32, enabled, t, change);
        rows.push(setting_row(tr().cycle_time, Some(tr().cycle_time_note.into()), with_value(control, light.period.to_string(), t), t));
    }
    panel(t).child(panel::header(view, block, Part::Light, div(), t).pb(px(10.))).children(rows)
}

fn effect_name(effect: Effect) -> &'static str {
    match Effect::CHOICES.iter().position(|&e| e == effect) {
        Some(i) => tr().light_effects[i],
        None => tr().light_effect_other,
    }
}

fn effect_field(view: &AppView, light: &Light, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    let enabled = view.can_edit();
    let current = light.effect;
    let list = (enabled && view.open_select == Some(Select::LightEffect)).then(|| {
        let items = Effect::CHOICES.map(|effect| {
            select::option(effect_name(effect), effect == current, t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_light_effect(effect, cx)))
                .into_any_element()
        });
        select::list(SELECT_W, items.into(), t, cx)
    });
    select::field("light-effect", effect_name(current), SELECT_W, enabled, t)
        .when(enabled, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_select(Select::LightEffect, cx))))
        .children(list)
}

/// Adding and removing, in the effects with more than one color.
fn color_actions(light: &Light, enabled: bool, t: &Theme, cx: &mut Context<AppView>) -> Vec<Stateful<Div>> {
    if *light.effect.colors().end() < 2 {
        return Vec::new();
    }
    let (can_remove, can_add) = (enabled && light.can_remove_color(), enabled && light.can_add_color());
    vec![
        icon_button("add-color", Icon::Add, Some(tr().add_color), can_add, t)
            .when(can_add, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_light_color(cx)))),
        icon_button("remove-color", Icon::Remove, Some(tr().remove_color), can_remove, t)
            .when(can_remove, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove_light_color(cx)))),
    ]
}

fn options(view: &AppView, light: &Light, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let enabled = view.can_edit();
    let on = light.with_vibration;
    let switch = toggle("light-vibration", on, enabled, t)
        .when(enabled, |s| s.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.edit_light(cx, |l| l.with_vibration = !l.with_vibration))));
    panel(t)
        .child(panel::title(tr().options_title, false, div(), t).pb(px(10.)))
        .child(setting_row(tr().light_with_vibration, Some(tr().light_with_vibration_note.into()), switch_with_word(on, switch, t), t))
        .when(view.dock.is_on(Setting::LedSync), |d| d.child(div().pt(px(8.)).child(note(tr().light_from_dock, t))))
}
