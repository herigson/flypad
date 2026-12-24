//! A field that opens a list. The list goes inside the field that opens it, which has to be `relative`: it
//! is placed right below it, and `deferred` only draws it on top of the rest. Close to the end of the
//! window, gpui's `anchored` moves the list up until it fits (it may cover the field).

use crate::app::AppView;
use crate::theme::{size, Theme, Typography};
use crate::ui::icon::{icon, Icon};
use gpui::{anchored, deferred, div, prelude::*, px, AnyElement, Context, Div, ElementId, MouseDownEvent, SharedString, Stateful};

/// Largest height: 10 rows; beyond that, it scrolls.
const MAX_H: f32 = 352.;

pub fn list(width: f32, items: Vec<AnyElement>, t: &Theme, cx: &mut Context<AppView>) -> impl IntoElement {
    deferred(
        div().absolute().top(px(size::CONTROL_H + 4.)).left_0().child(
            anchored().snap_to_window_with_margin(px(8.)).child(
                div()
                    .id("select-list")
                    .w(px(width))
                    .max_h(px(MAX_H))
                    .overflow_y_scroll()
                    .p(px(6.))
                    .rounded(px(10.))
                    .bg(t.control)
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.dismiss_select(cx)))
                    .children(items),
            ),
        ),
    )
    .priority(1)
}

/// The closed field, with the current value; the caller adds the `on_click` and, when open, the [`list`].
pub fn field(id: impl Into<ElementId>, value: impl Into<SharedString>, width: f32, enabled: bool, t: &Theme) -> Stateful<Div> {
    let hover = t.control_hover;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .w(px(width))
        .h(px(size::CONTROL_H))
        .pl(px(14.))
        .pr(px(10.))
        .rounded(px(8.))
        .bg(t.control)
        .ts_body()
        .text_color(if enabled { t.text } else { t.text_faint })
        .child(div().min_w_0().truncate().child(value.into()))
        .child(icon(Icon::Down, 18., if enabled { t.text_muted } else { t.rail }))
        .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
}

/// A row that can be clicked; the caller adds the `on_click`.
pub fn row(id: impl Into<SharedString>, t: &Theme) -> Stateful<Div> {
    let hover = t.control_hover;
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .h(px(34.))
        .px(px(10.))
        .rounded(px(6.))
        .ts_body()
        .text_color(t.text)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
}

/// An option by name, with the mark if it is the current one.
pub fn option(name: impl Into<SharedString>, selected: bool, t: &Theme) -> Stateful<Div> {
    let name = name.into();
    row(format!("option-{name}"), t).child(name).when(selected, |d| d.child(icon(Icon::Check, 18., t.accent)))
}
