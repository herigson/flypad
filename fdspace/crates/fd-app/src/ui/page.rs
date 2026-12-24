//! The frame of a page: title, profiles at the top, panels and columns; and the sizes, which
//! depend on the window.

use crate::theme::{size, Theme, Typography};
use gpui::{div, prelude::*, px, Div, Pixels, Size};

/// Room at the sides of the content.
pub const PAD_X: f32 = 28.;
/// In large windows the content stops growing and stays in the middle.
pub const MAX_W: f32 = 1160.;
const TOP: f32 = 24.;
const HEADER_H: f32 = 40.;
const GAP: f32 = 16.;
/// Room inside a panel.
const PANEL_X: f32 = 20.;
/// Between the front and the back of the controller.
pub const VIEWS_GAP: f32 = 32.;
/// Below this, the columns become a single one.
const TWO_COLUMNS: f32 = 800.;
/// Width of each view of the controller.
const VIEW_W: (f32, f32) = (270., 520.);

/// The room the window gives the page.
#[derive(Debug, Clone, Copy)]
pub struct Page {
    pub width: f32,
    height: f32,
}

impl Page {
    pub fn new(viewport: Size<Pixels>) -> Page {
        let width = f32::from(viewport.width) - size::SIDEBAR_W - 2. * PAD_X;
        Page { width: width.min(MAX_W), height: f32::from(viewport.height) }
    }

    fn is_wide(&self) -> bool {
        self.width >= TWO_COLUMNS
    }

    /// Useful width inside a panel that takes the whole page.
    pub fn panel_inner(&self) -> f32 {
        self.width - 2. * PANEL_X
    }

    /// Useful width inside a panel of [`Page::columns`].
    pub fn column_inner(&self) -> f32 {
        let column = if self.is_wide() { (self.width - GAP) / 2. } else { self.width };
        column - 2. * PANEL_X
    }

    /// Width of each view of the controller, leaving `below` of height for what comes under it.
    pub fn view_width(&self, below: f32, ratio: f32) -> f32 {
        let room = (self.panel_inner() - VIEWS_GAP) / 2.;
        let fixed = size::TITLE_BAR_H + TOP + HEADER_H + GAP + 2. * PANEL_X + GAP + size::STATUS_BAR_H;
        let by_height = (self.height - fixed - below) * ratio;
        by_height.clamp(VIEW_W.0, VIEW_W.1).min(room)
    }

    /// Width of a drawing of the controller alone in a panel of [`Page::columns`]. In a single column, it
    /// stays small so that the settings fit below.
    pub fn picture_width(&self) -> f32 {
        self.column_inner().min(if self.is_wide() { VIEW_W.1 } else { VIEW_W.0 })
    }

    /// Two columns, or one under the other in a narrow window.
    pub fn columns(&self, left: impl IntoElement, right: impl IntoElement) -> Div {
        let column = |content: gpui::AnyElement| div().flex().flex_col().flex_1().min_w_0().gap(px(GAP)).child(content);
        if self.is_wide() {
            div().flex().items_start().gap(px(GAP)).child(column(left.into_any_element())).child(column(right.into_any_element()))
        } else {
            div().flex().flex_col().gap(px(GAP)).child(left).child(right)
        }
    }
}

/// The column of panels, with the title above and, if the page changes the profile, the profiles on the right.
pub fn page(title: &'static str, profiles: Option<Div>, t: &Theme) -> Div {
    div().flex().flex_col().gap(px(GAP)).pt(px(TOP)).pb(px(TOP)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.))
            .h(px(HEADER_H))
            .child(div().ts_title().text_color(t.text).whitespace_nowrap().child(title))
            .children(profiles),
    )
}

/// Several panels in one column of [`Page::columns`].
pub fn stack() -> Div {
    div().flex().flex_col().gap(px(GAP))
}

/// Rounded surface, without a border: the tone sets it apart.
pub fn panel(t: &Theme) -> Div {
    div().flex().flex_col().px(px(PANEL_X)).py(px(16.)).rounded(px(12.)).bg(t.panel)
}
