//! Parts shared by the panels that edit a piece of the profile (Sticks & triggers, Gyroscope).

use crate::app::AppView;
use crate::i18n::tr;
use crate::theme::{size, Theme, Typography};
use crate::tuning::{self, Part};
use crate::ui::components::note;
use gpui::{div, prelude::*, px, Div, IntoElement};

const SLIDER_W: f32 = 180.;
const VALUE_W: f32 = 76.;

/// What the panel edits, "changed" if it isn't saved, and an action on the right.
pub fn title(name: &'static str, changed: bool, action: impl IntoElement, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(size::CONTROL_H))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().ts_section().text_color(t.text).child(name))
                // Changed and not saved: a word, not only a color.
                .when(changed, |d| d.child(note(tr().changed, t))),
        )
        .child(action)
}

/// The [`title`] of a part of the profile.
pub fn header(view: &AppView, block: &[u8], part: Part, action: impl IntoElement, t: &Theme) -> Div {
    let changed = view.saved_block().is_some_and(|saved| part.changed(saved, block));
    title(tuning::part_name(part), changed, action, t)
}

/// Slider with its value on the right.
pub fn with_value(control: impl IntoElement, value: String, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .gap(px(16.))
        .child(div().w(px(SLIDER_W)).child(control))
        .child(div().flex().justify_end().w(px(VALUE_W)).ts_body().whitespace_nowrap().text_color(t.text).child(value))
}
