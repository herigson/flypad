//! Title bar in the menu's color. Dragging, snapping to the edges and the three buttons are Windows' own:
//! here we only say where each one is.

use crate::theme::{size, Theme, Typography};
use crate::ui::icon::{icon, Icon};
use gpui::{div, prelude::*, px, rgb, Div, Window, WindowControlArea};

/// Width of each button, the same as Windows'.
const BUTTON_W: f32 = 46.;

pub fn render(window: &Window, t: &Theme) -> Div {
    let maximize = if window.is_maximized() { Icon::Restore } else { Icon::Maximize };
    div()
        .flex()
        .flex_none()
        .h(px(size::TITLE_BAR_H))
        .bg(t.side)
        .child(
            div()
                .id("title-drag")
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .flex_1()
                .items_center()
                .px(px(16.))
                .ts_note()
                .text_color(t.text_muted)
                .child(crate::NAME),
        )
        .child(control("minimize", Icon::Minimize, WindowControlArea::Min, t))
        .child(control("maximize", maximize, WindowControlArea::Max, t))
        .child(control("close", Icon::Close, WindowControlArea::Close, t))
}

fn control(id: &'static str, shape: Icon, area: WindowControlArea, t: &Theme) -> impl IntoElement {
    // The red for closing is Windows'.
    let hover = if area == WindowControlArea::Close { rgb(0xC42B1C) } else { t.control };
    div()
        .id(id)
        .window_control_area(area)
        .flex()
        .items_center()
        .justify_center()
        .w(px(BUTTON_W))
        .h_full()
        .hover(move |s| s.bg(hover))
        .child(icon(shape, 18., t.text_muted))
}
