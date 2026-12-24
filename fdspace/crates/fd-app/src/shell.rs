//! The app outside its window: it lives in the tray, and the window opens and closes on top. Closing the window
//! really destroys it (nothing is drawn while in the tray); the [`AppView`] goes on, with DualSense Mode and the
//! unsaved changes, and the next window shows it as it was.

use crate::app::{AppView, DsState, Link, Section};
use crate::device::shown_name;
use crate::driver::DriverState;
use crate::i18n::tr;
use crate::prefs::Prefs;
use crate::system::tray::{self, Request};
use crate::theme::size as dims;
use gpui::{prelude::*, px, size, App, Bounds, Entity, QuitMode, TitlebarOptions, WindowBounds, WindowOptions};

/// Starts the app; with `in_tray`, without a window.
pub fn start(prefs: Prefs, in_tray: bool, cx: &mut App) {
    cx.set_quit_mode(QuitMode::Explicit);
    let view = cx.new(|cx| AppView::new(prefs, cx));
    let (requests, target) = (cx.to_async(), view.clone());
    tray::install(move |request| {
        // The request comes from the message loop, maybe in the middle of something else: handle it later.
        let view = target.clone();
        requests.spawn(async move |cx| cx.update(|cx| answer(request, &view, cx))).detach();
    });
    tray::update(status(view.read(cx)));
    let mut starting = false;
    cx.observe(&view, move |view, cx| {
        let now = view.read(cx);
        tray::update(status(now));
        let failed = std::mem::replace(&mut starting, matches!(now.ds, DsState::Starting)) && matches!(now.ds, DsState::Failed(_));
        // It didn't turn on, and the reason only shows on its page. (If it stops by itself later, in the middle of a game,
        // the window doesn't jump to the front.)
        if failed && !now.has_window {
            view.update(cx, |view, cx| view.go(Section::DsMode, cx));
            open(&view, cx);
        }
    })
    .detach();
    if !in_tray {
        open(&view, cx);
    }
}

fn answer(request: Request, view: &Entity<AppView>, cx: &mut App) {
    match request {
        Request::Open => open(view, cx),
        Request::ToggleDualSense => {
            view.update(cx, |view, cx| view.toggle_ds(cx));
            if view.read(cx).driver != DriverState::Ready {
                open(view, cx);
            }
        }
        // `AppView`'s `on_app_quit` turns DualSense Mode off.
        Request::Quit => {
            tray::remove();
            cx.quit();
        }
    }
}

/// Brings the window to the front, or opens one where the last one was.
fn open(view: &Entity<AppView>, cx: &mut App) {
    if let Some(window) = cx.windows().first() {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    // It opens a moment later: a double click on the icon would open two.
    if view.update(cx, |view, _| std::mem::replace(&mut view.has_window, true)) {
        return;
    }
    let (w, h) = dims::WINDOW_DEFAULT;
    let (min_w, min_h) = dims::WINDOW_MIN;
    let last = view.read(cx).last_bounds;
    let options = WindowOptions {
        window_bounds: Some(last.unwrap_or_else(|| WindowBounds::Windowed(Bounds::centered(None, size(px(w), px(h)), cx)))),
        window_min_size: Some(size(px(min_w), px(min_h))),
        titlebar: Some(TitlebarOptions { title: Some(crate::NAME.into()), appears_transparent: true, ..Default::default() }),
        ..Default::default()
    };
    let shown = view.clone();
    let opening = cx.open_window(options, move |window, cx| {
        shown.update(cx, |view, cx| view.attach(window, cx));
        shown
    });
    let view = view.clone();
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| match opened {
            Ok(_) => cx.activate(true),
            Err(e) => {
                eprintln!("[window] could not open: {e:#}");
                view.update(cx, |view, _| view.has_window = false);
            }
        })
    })
    .detach();
}

fn status(view: &AppView) -> tray::Status {
    let online = view.snapshot.as_ref().filter(|_| !view.is_offline());
    let controller = online.map(|s| {
        let slot = s.slots.active;
        let name = view.names.get(slot, &s.slots).unwrap_or_default();
        format!("{} · {}", s.model.name, shown_name(slot, name))
    });
    let untested = match &view.link {
        Link::Untested(found) => Some(found.model.name.to_string()),
        _ => None,
    };
    tray::Status {
        controller: controller.or(untested).unwrap_or_else(|| tr().tray_offline.into()),
        dualsense: view.ds.is_on(),
        can_toggle: view.ds.is_on() || view.can_start_ds() || view.driver != DriverState::Ready,
    }
}
