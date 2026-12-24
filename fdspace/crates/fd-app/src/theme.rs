//! Theme and typography (design/DESIGN.md, sections 2 and 3).
//!
//! A rule of the design: no loose colors in the components. Everything comes from the [`Theme`], replaced
//! as a whole when the theme changes; typography comes from the [`Typography`] trait.

use gpui::{px, rgb, FontWeight, Rgba, Styled};

/// The design's colors. From back to front: `side`, `bg`, `panel`, `control`.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Side menu and title bar.
    pub side: Rgba,
    /// Background of the content; also of the tracks inside a panel.
    pub bg: Rgba,
    pub panel: Rgba,
    /// Button, field and list, on top of a panel.
    pub control: Rgba,
    pub control_hover: Rgba,
    /// The option in use in a segmented control.
    pub active: Rgba,
    /// Thin line between the settings of a list.
    pub line: Rgba,
    /// Track of a slider and of a switch that is off, time bar.
    pub rail: Rgba,
    /// Knob of a switch that is off.
    pub knob: Rgba,
    pub text: Rgba,
    /// Labels, inactive menu item.
    pub text_muted: Rgba,
    /// Notes, unavailable item.
    pub text_faint: Rgba,
    /// What is chosen, on or in use, and the main action.
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// Warning, provisional item, low battery.
    pub warn: Rgba,
    pub error: Rgba,
    pub pad: PadColors,
}

/// The controller's drawing.
#[derive(Debug, Clone, Copy)]
pub struct PadColors {
    pub body: Rgba,
    pub plate: Rgba,
    /// Buttons, sticks and triggers.
    pub part: Rgba,
    pub line: Rgba,
}

impl Theme {
    pub fn dark() -> Theme {
        Theme {
            side: rgb(0x0F1012),
            bg: rgb(0x141518),
            panel: rgb(0x1D1F24),
            control: rgb(0x2B2E36),
            control_hover: rgb(0x353942),
            active: rgb(0x353942),
            line: rgb(0x2C2F36),
            rail: rgb(0x40454F),
            knob: rgb(0xF2F3F5),
            text: rgb(0xF2F3F5),
            text_muted: rgb(0xA6ABB6),
            text_faint: rgb(0x8A909C),
            accent: rgb(0x8AD8E8),
            on_accent: rgb(0x062028),
            warn: rgb(0xF2B65A),
            error: rgb(0xFF7F73),
            pad: PadColors { body: rgb(0x24272E), plate: rgb(0x2E323A), part: rgb(0x3A3F49), line: rgb(0xC9CDD6) },
        }
    }

    pub fn light() -> Theme {
        Theme {
            side: rgb(0xE0E3E8),
            bg: rgb(0xEBEDF0),
            panel: rgb(0xFFFFFF),
            control: rgb(0xE8EAEE),
            control_hover: rgb(0xDBDEE4),
            active: rgb(0xFFFFFF),
            line: rgb(0xD9DCE2),
            rail: rgb(0xBEC3CC),
            knob: rgb(0xFFFFFF),
            text: rgb(0x15171A),
            text_muted: rgb(0x4E545E),
            text_faint: rgb(0x5F6570),
            accent: rgb(0x0B6E85),
            on_accent: rgb(0xFFFFFF),
            warn: rgb(0x855000),
            error: rgb(0xB3261E),
            pad: PadColors { body: rgb(0xDDE1E6), plate: rgb(0xCBD0D8), part: rgb(0xF4F5F7), line: rgb(0x2E3238) },
        }
    }
}

/// Dark, Light or Follow Windows (default: dark, as in the design).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn resolve(self, window_is_dark: bool) -> Theme {
        match self {
            ThemeMode::Dark => Theme::dark(),
            ThemeMode::Light => Theme::light(),
            ThemeMode::System if window_is_dark => Theme::dark(),
            ThemeMode::System => Theme::light(),
        }
    }
}

/// Embedded in the executable (`fonts.rs`).
pub const FONT: &str = "Geist";

/// The design's text styles.
pub trait Typography: Styled + Sized {
    /// Name of the page, one per page.
    fn ts_title(self) -> Self {
        self.text_size(px(24.)).line_height(px(32.)).font_weight(FontWeight::SEMIBOLD)
    }
    /// What the panel shows or edits: "M1", "Left stick".
    fn ts_section(self) -> Self {
        self.text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD)
    }
    fn ts_heading(self) -> Self {
        self.text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD)
    }
    fn ts_body(self) -> Self {
        self.text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::NORMAL)
    }
    fn ts_note(self) -> Self {
        self.text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::NORMAL)
    }
}

impl<T: Styled> Typography for T {}

/// Fixed measures (DESIGN.md, section 4).
pub mod size {
    pub const TITLE_BAR_H: f32 = 36.;
    pub const SIDEBAR_W: f32 = 212.;
    pub const STATUS_BAR_H: f32 = 62.;
    /// Button, field and segmented control.
    pub const CONTROL_H: f32 = 36.;
    pub const ROW_H: f32 = 30.;
    pub const SETTING_ROW_H: f32 = 52.;
    pub const WINDOW_MIN: (f32, f32) = (960., 640.);
    pub const WINDOW_DEFAULT: (f32, f32) = (1200., 760.);
}
