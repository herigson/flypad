//! The colors of a light's effect and the picker for the chosen one: ready-made colors, hue, saturation,
//! value and the code as text. The same for the controller and the dock.

use crate::app::{AppView, EditTarget};
use crate::color::{to_hex, Hsv, Lamp, SWATCHES};
use crate::i18n::tr;
use crate::theme::{Theme, Typography};
use crate::ui::components::{button, ButtonKind};
use crate::ui::drag::draggable;
use crate::ui::slider::cursor;
use fd_proto::Rgb;
use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, App, ClickEvent, Context, Div, Rgba, Stateful, Window};

const NAME_W: f32 = 92.;

fn paint(Rgb(r, g, b): Rgb) -> Rgba {
    gpui::rgb(u32::from_be_bytes([0, r, g, b]))
}

/// Square of a color. Chosen = outline in `text`; the caller adds the `on_click`.
fn swatch(id: (&'static str, usize), color: Rgb, side: f32, selected: bool, t: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(side))
        .p(px(2.))
        .rounded(px(8.))
        .border_2()
        .border_color(if selected { t.text } else { gpui::transparent_black().into() })
        .child(div().size_full().rounded(px(5.)).border_1().border_color(t.line).bg(paint(color)))
}

/// Row with the effect's colors and, below it, the picker for the chosen one. `actions` stays to their
/// right, in the same place however many colors there are. `None` = the effect has no color.
pub fn colors(view: &AppView, lamp: Lamp, actions: Vec<Stateful<Div>>, t: &Theme, cx: &mut Context<AppView>) -> Option<Div> {
    let enabled = view.can_edit_lamp(lamp);
    let colors = view.lamp_colors(lamp);
    let (chosen, current) = (view.color_index(lamp), view.picked_color(lamp)?);
    let choosing = enabled && colors.len() > 1;
    let of_effect = colors.iter().enumerate().map(|(i, &color)| {
        swatch(("effect-color", i), color, 32., colors.len() > 1 && i == chosen, t)
            .when(choosing, |s| s.cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select_color(lamp, i, cx))))
    });
    let of_effect: Vec<_> = of_effect.collect();
    let ready = SWATCHES.into_iter().enumerate().map(|(i, color)| {
        swatch(("ready-color", i), color, 26., color == current, t)
            .when(enabled, |s| s.cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_color(lamp, color, cx))))
    });
    let ready: Vec<_> = ready.collect();
    let target = EditTarget::Color(lamp);
    let field = view.editing.as_ref().filter(|e| e.target == target).map(|e| e.field.clone());
    let code = match field {
        Some(field) => div().w(px(92.)).child(field).into_any_element(),
        None => button("color-code", code(current), ButtonKind::Normal, enabled, t)
            .when(enabled, |b| b.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.start_editing(target, window, cx))))
            .into_any_element(),
    };
    let sliders = view.picked_hsv(lamp).map(|now| {
        let entity = cx.entity();
        sliders(now, enabled, t, move |new, _, cx| entity.update(cx, |this, cx| this.move_color(lamp, *new, cx)))
    });
    let name = if colors.len() > 1 || !actions.is_empty() { tr().colors } else { tr().color };
    let block = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .py(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().ts_body().text_color(t.text).child(name))
                .child(div().flex().items_center().gap(px(4.)).children(of_effect).children(actions)),
        )
        .child(div().flex().items_center().justify_between().child(div().flex().gap(px(4.)).ml(px(-4.)).children(ready)).child(code))
        .children(sliders);
    Some(block)
}

/// The color's three settings. `on_change` gets the whole color with the new setting already in it.
fn sliders(now: Hsv, enabled: bool, t: &Theme, on_change: impl Fn(&Hsv, &mut Window, &mut App) + Clone + 'static) -> Div {
    let hue = |hue: f32| Hsv { hue, saturation: 1., value: 1. };
    let stops: Vec<(Hsv, Hsv)> = (0..6).map(|i| (hue(i as f32 / 6.), hue((i + 1) as f32 / 6.))).collect();
    let saturation = |saturation: f32| Hsv { saturation, value: now.value.max(0.4), ..now };
    let value = |value: f32| Hsv { value, ..now };
    let row = |id: &'static str, name: &'static str, at: f32, stops: &[(Hsv, Hsv)], with: fn(Hsv, f32) -> Hsv| {
        let on_change = on_change.clone();
        let rail = rail(id, at, stops, enabled, t);
        let rail = match enabled {
            false => rail,
            true => draggable(rail, id, |_| 0, move |_, (x, _), window, cx| {
                let new = with(now, x);
                if new != now {
                    on_change(&new, window, cx);
                }
            }),
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().w(px(NAME_W)).flex_none().ts_note().text_color(t.text_muted).child(name))
            .child(div().flex_1().child(rail))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(row("hue", tr().hue, now.hue, &stops, |c, hue| Hsv { hue, ..c }))
        .child(row("saturation", tr().saturation, now.saturation, &[(saturation(0.), saturation(1.))], |c, saturation| Hsv { saturation, ..c }))
        .child(row("value", tr().lightness, now.value, &[(value(0.), value(1.))], |c, value| Hsv { value, ..c }))
}

/// Track painted with the colors the setting goes through. gpui's gradient has only two ends: the
/// hue uses six, side by side.
fn rail(id: &'static str, at: f32, stops: &[(Hsv, Hsv)], enabled: bool, t: &Theme) -> Stateful<Div> {
    let last = stops.len() - 1;
    let parts = stops.iter().enumerate().map(|(i, (from, to))| {
        let stop = |c: &Hsv, at: f32| linear_color_stop(paint(c.to_rgb()), at);
        div()
            .flex_1()
            .h_full()
            .when(i == 0, |d| d.rounded_l(px(4.)))
            .when(i == last, |d| d.rounded_r(px(4.)))
            .bg(linear_gradient(90., stop(from, 0.), stop(to, 1.)))
    });
    div()
        .id(id)
        .relative()
        .h(px(20.))
        .w_full()
        .child(div().absolute().top(px(6.)).w_full().h(px(8.)).flex().children(parts))
        .child(cursor(at, enabled, t))
}

fn code(color: Rgb) -> String {
    format!("#{}", to_hex(color))
}
