//! FlyPad: a desktop app for the Apex 5 and the CD2 dock. No telemetry, no network.
//!
//! Layers (fdspace/ARCHITECTURE.md): this interface only talks to the controller through `fd-control`
//! (profiles and settings) and `fd-dsmode` (DualSense Mode). Design: design/DESIGN.md.
//!
//! Modules: `theme` (colors and typography), `fonts` (embedded Geist), `device` (blocking reads, called in the
//! background), `app` (state, shortcuts, tasks),
//! `editor`/`editing`/`tuning` (the profile's draft), `live` (live sticks) and `ui` (pages).

// No console window in the final executable.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod color;
mod device;
mod dock;
mod driver;
mod editing;
mod editor;
mod fonts;
mod i18n;
mod licenses;
mod lights;
mod live;
mod names;
mod options;
mod picture;
mod prefs;
mod preview;
mod problem;
mod restore;
mod screen;
mod shell;
mod system;
mod theme;
mod tuning;
mod ui;

use gpui::App;
use system::{instance, startup};

/// The app's name, the same in every language.
const NAME: &str = "FlyPad";

fn main() {
    if std::env::args().any(|arg| arg == system::driver::INSTALL) {
        std::process::exit(match system::driver::install() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e:#}");
                1
            }
        });
    }
    let in_tray = std::env::args().any(|arg| arg == startup::IN_TRAY);
    let Some(_only) = instance::claim() else {
        if !in_tray {
            instance::show_running();
        }
        return;
    };
    gpui_platform::application().run(move |cx: &mut App| {
        fonts::load(cx);
        cx.bind_keys(app::key_bindings());
        cx.bind_keys(ui::text_field::key_bindings());
        let prefs = prefs::Prefs::load();
        i18n::set(prefs.lang);
        shell::start(prefs, in_tray, cx);
    });
}
