//! Line icons, from `assets/icons`. The color comes from whoever uses them: only the shape in the file counts.

use gpui::{prelude::*, px, svg, Rgba, Svg};

macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon { $($name),* }

        impl Icon {
            fn shape(self) -> &'static [u8] {
                match self { $(Icon::$name => include_bytes!(concat!("../../assets/icons/", $file, ".svg"))),* }
            }
        }
    };
}

icons! {
    Home = "home",
    DualSense = "dualsense",
    Sticks = "sticks",
    Buttons = "buttons",
    Gyro = "gyro",
    Lights = "lights",
    Screen = "screen",
    Dock = "dock",
    Settings = "settings",
    Down = "down",
    Left = "left",
    Right = "right",
    Check = "check",
    Add = "add",
    Remove = "remove",
    Record = "record",
    Stop = "stop",
    More = "more",
    Bolt = "bolt",
    Minimize = "minimize",
    Maximize = "maximize",
    Restore = "restore",
    Close = "close",
}

pub fn icon(which: Icon, side: f32, color: Rgba) -> Svg {
    svg().data(which.shape()).flex_none().size(px(side)).text_color(color)
}
