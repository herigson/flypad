//! Pages and components. Each page is a function `render(&AppView, &Theme, &Page, cx)`: it reads the state and
//! returns elements; changes go through `AppView`'s methods.

pub mod buttons;
pub mod color;
pub mod components;
pub mod curve;
pub mod dock;
pub mod drag;
pub mod ds_mode;
pub mod gyro;
pub mod home;
pub mod icon;
pub mod light_preview;
pub mod lights;
pub mod macro_editor;
pub mod pad;
pub mod page;
pub mod panel;
pub mod profiles;
pub mod screen;
pub mod select;
pub mod settings;
pub mod sidebar;
pub mod slider;
pub mod status_bar;
pub mod sticks;
pub mod text_field;
pub mod title_bar;

use crate::i18n::tr;

/// A number with the language's decimal separator: `decimal(1.0, 1)` = "1.0" or "1,0".
pub fn decimal(value: f32, places: usize) -> String {
    format!("{value:.places$}").replace('.', tr().decimal)
}

/// First letter in upper case: "on" → "On".
pub fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}
