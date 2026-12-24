//! The main window: the app's state, shortcuts and background tasks.
//!
//! Product rules that hold here:
//! - DualSense Mode **never turns on by itself** and isn't remembered between runs;
//! - quitting the app turns the mode off (and the engine undoes everything);
//! - no I/O on the window's thread: reads and the mode run on `background_executor`;
//! - with the mode on, the app doesn't talk to the controller outside the engine.

use crate::color::Lamp;
use crate::device::{self, DeviceSnapshot, Found, Untested};
use crate::driver::DriverState;
use crate::editor::{Draft, SaveState};
use crate::i18n::{self, tr};
use crate::dock::{DockLink, DockView};
use crate::lights::LightsView;
use crate::live::LiveInput;
use crate::names::Names;
use crate::tuning::GyroKey;
use crate::options::OptionState;
use crate::prefs::Prefs;
use crate::system::startup;
use crate::problem::Problem;
use crate::restore::Restorable;
use crate::screen::ScreenView;
use crate::theme::{Theme, FONT};
use crate::tuning::Part;
use crate::ui;
use crate::ui::pad::{self, Art};
use crate::ui::page::{Page, MAX_W, PAD_X};
use crate::ui::text_field::TextField;
use fd_dsmode::{DsMode, Session};
use gpui::{actions, div, prelude::*, px, Context, Entity, FocusHandle, KeyBinding, Subscription, Task, Window, WindowAppearance, WindowBounds};
use fd_proto::input::RawInput;
use fd_proto::model::MODELS;
use fd_proto::profile::macros::Press;
use fd_proto::profile::Hand;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

actions!(
    flypad,
    [GoHome, GoDsMode, GoSticks, GoButtons, GoGyro, GoLights, GoScreen, GoDock, GoSettings, ToggleDsMode, Rescan, Save, CloseOverlay, ToggleCapture]
);

/// Shortcuts (DESIGN.md, section 11). Only with the window focused.
pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-1", GoHome, None),
        KeyBinding::new("ctrl-2", GoDsMode, None),
        KeyBinding::new("ctrl-3", GoSticks, None),
        KeyBinding::new("ctrl-4", GoButtons, None),
        KeyBinding::new("ctrl-5", GoGyro, None),
        KeyBinding::new("ctrl-6", GoLights, None),
        KeyBinding::new("ctrl-7", GoScreen, None),
        KeyBinding::new("ctrl-8", GoDock, None),
        KeyBinding::new("ctrl-9", GoSettings, None),
        KeyBinding::new("ctrl-d", ToggleDsMode, None),
        KeyBinding::new("f5", Rescan, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("escape", CloseOverlay, None),
        KeyBinding::new("ctrl-r", ToggleCapture, None),
    ]
}

/// The 9 sections of the menu, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Home,
    DsMode,
    Sticks,
    Buttons,
    Gyro,
    Lights,
    Screen,
    Dock,
    Settings,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Home,
        Section::DsMode,
        Section::Sticks,
        Section::Buttons,
        Section::Gyro,
        Section::Lights,
        Section::Screen,
        Section::Dock,
        Section::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Home => tr().home,
            Section::DsMode => tr().ds_mode,
            Section::Sticks => tr().sticks,
            Section::Buttons => tr().buttons,
            Section::Gyro => tr().gyro,
            Section::Lights => tr().lights,
            Section::Screen => tr().screen,
            Section::Dock => tr().dock,
            Section::Settings => tr().settings,
        }
    }
}

/// State of the link with the controller. The last reading stays in `AppView::snapshot` even
/// when disconnected: the page keeps showing the data (dimmed) and blocks the actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Reading,
    Online,
    /// Not found, turned off or not answering; the text says why.
    Offline(Problem),
    /// It answered, but is a model without a card: the app only says which one it is.
    Untested(Untested),
}

/// How often the app checks whether the controller is on the device list.
const PRESENCE_EVERY: Duration = Duration::from_millis(1500);
/// How often it reads the battery again (heartbeat, changes nothing in the controller).
const BATTERY_EVERY: Duration = Duration::from_secs(30);

/// State of DualSense Mode.
pub enum DsState {
    Off,
    Starting,
    On(Box<DsMode>),
    Stopping,
    /// It failed to turn on or stopped by itself; the text says why.
    Failed(Problem),
}

impl DsState {
    pub fn label(&self) -> &'static str {
        match self {
            DsState::Off => tr().off,
            DsState::Starting => tr().ds_starting,
            DsState::On(_) => tr().on,
            DsState::Stopping => tr().ds_stopping,
            DsState::Failed(_) => tr().ds_failed,
        }
    }

    pub fn is_on(&self) -> bool {
        matches!(self, DsState::On(_))
    }

    pub fn is_changing(&self) -> bool {
        matches!(self, DsState::Starting | DsState::Stopping)
    }

    /// On or changing: the app doesn't read the controller outside the engine.
    pub fn is_busy(&self) -> bool {
        matches!(self, DsState::On(_) | DsState::Starting | DsState::Stopping)
    }
}

/// The open list (one at a time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Select {
    /// Function of the chosen button.
    Function,
    /// What a press of the macro does (position in the list).
    Press(usize),
    /// Rename and restore the active profile.
    Profile,
    /// The button that turns the gyro on.
    GyroKey(GyroKey),
    /// The light's effect.
    LightEffect,
    DockEffect,
}

/// What the open text field is editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTarget {
    ProfileName,
    /// Times of a press in the chosen button's macro (position in the list).
    PressStart(usize),
    PressHold(usize),
    /// Code of the color being edited.
    Color(Lamp),
}

/// The open text field; its subscription goes with it.
pub struct InlineEdit {
    pub target: EditTarget,
    pub field: Entity<TextField>,
    pub _events: Subscription,
}

/// A macro being recorded.
pub struct Capture {
    pub stop: Arc<AtomicBool>,
    /// The last packet read and the presses so far.
    pub live: Arc<Mutex<(Option<RawInput>, Vec<Press>)>>,
    /// Redraws while recording.
    pub _ticker: Task<()>,
}

pub struct AppView {
    pub section: Section,
    pub prefs: Prefs,
    /// Last reading of the controller (stays even if it disconnects).
    pub snapshot: Option<DeviceSnapshot>,
    /// Names of the profiles, remembered between runs.
    pub names: Names,
    pub link: Link,
    pub ds: DsState,
    pub driver: DriverState,
    /// Reading the 4 profiles (the controller's light changes during it).
    pub reading_all: bool,
    /// Asking for the battery and the active profile.
    refreshing: bool,
    /// Edits to the active profile not saved yet (`None` = same as saved).
    pub draft: Option<Draft>,
    pub save: SaveState,
    pub option: OptionState,
    pub dock: DockView,
    pub lights: LightsView,
    pub screen: ScreenView,
    /// Moves the open page's preview; `None` = stopped.
    pub preview: Option<Task<()>>,
    /// Button chosen in the drawing (Buttons & macros). Starts at the right back one (M1).
    pub selected_key: u8,
    /// Stick or trigger chosen in the drawing (Sticks & triggers).
    pub selected_part: Part,
    /// Where the sticks and triggers are now, with their page open.
    pub live: Option<LiveInput>,
    pub window_active: bool,
    /// Where the window was when it closed, so that the next one opens in the same place.
    pub last_bounds: Option<WindowBounds>,
    /// Open or opening.
    pub has_window: bool,
    /// Windows refused the last change to "Start with Windows".
    pub startup_failed: bool,
    pub open_select: Option<Select>,
    /// The list that the current click has just closed, for being outside it: if the click was on
    /// its field, it isn't meant to open it again.
    pub dismissed_select: Option<Select>,
    /// What can be restored in the active profile; read from disk when the list opens.
    pub restorable: Vec<Restorable>,
    pub editing: Option<InlineEdit>,
    /// The press chosen in the button's macro (position in the list).
    pub selected_press: usize,
    pub capture: Option<Capture>,
    /// The app is switching the active profile (the profile's number).
    pub switching: Option<u8>,
    pub focus: FocusHandle,
    /// Redraws every 500 ms with the mode on (counters) and notices if it stopped by itself.
    ticker: Option<Task<()>>,
    /// Watches for the controller and reconnects by itself.
    _monitor: Task<()>,
    _quit: Subscription,
    /// Only with a window open.
    _activation: Option<Subscription>,
}

impl AppView {
    pub fn new(prefs: Prefs, cx: &mut Context<Self>) -> AppView {
        // Quitting the app waits for a save in progress and turns DualSense Mode off.
        let quit = cx.on_app_quit(|this: &mut AppView, _cx| {
            this.stop_capture();
            this.live = None;
            let ds = std::mem::replace(&mut this.ds, DsState::Off);
            async move {
                device::wait_idle();
                if let DsState::On(mode) = ds {
                    let _ = mode.stop();
                }
            }
        });
        let monitor = cx.spawn(async move |this, cx| {
            let mut since_battery = Duration::ZERO;
            loop {
                cx.background_executor().timer(PRESENCE_EVERY).await;
                since_battery += PRESENCE_EVERY;
                let present = cx.background_executor().spawn(async { device::present() }).await;
                let refresh_battery = since_battery >= BATTERY_EVERY;
                if refresh_battery {
                    since_battery = Duration::ZERO;
                }
                let alive = this.update(cx, |this, cx| {
                    this.on_dock_presence(present.dock, cx);
                    this.on_presence(present.controller, refresh_battery, cx)
                });
                if alive.is_err() {
                    break; // the app is over
                }
            }
        });
        let mut view = AppView {
            section: Section::Home,
            prefs,
            snapshot: None,
            names: Names::load(),
            link: Link::Reading,
            ds: DsState::Off,
            driver: DriverState::read(),
            reading_all: false,
            refreshing: false,
            draft: None,
            save: SaveState::Idle,
            option: OptionState::Idle,
            dock: DockView::default(),
            lights: LightsView::default(),
            screen: ScreenView::default(),
            preview: None,
            selected_key: 18,
            selected_part: Part::Stick(Hand::Left),
            live: None,
            window_active: false,
            last_bounds: None,
            has_window: false,
            startup_failed: false,
            open_select: None,
            dismissed_select: None,
            restorable: Vec::new(),
            editing: None,
            selected_press: 0,
            capture: None,
            switching: None,
            focus: cx.focus_handle(),
            ticker: None,
            _monitor: monitor,
            _quit: quit,
            _activation: None,
        };
        // Starts at `Reading`, so it calls the read directly, without going through `rescan`
        // (which refuses to read again while a read is in progress).
        view.read_snapshot(cx);
        view
    }

    /// A new window starts showing the app.
    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self._activation = Some(cx.observe_window_activation(window, |this, window, cx| this.set_window_active(window.is_window_active(), cx)));
        let view = cx.entity();
        window.on_window_should_close(cx, move |window, cx| {
            let bounds = window.window_bounds();
            view.update(cx, |this, cx| this.detach(bounds, cx));
            true
        });
        self.set_window_active(window.is_window_active(), cx);
    }

    /// The window closed and the app goes on in the tray: stops what only exists to be seen.
    fn detach(&mut self, bounds: WindowBounds, cx: &mut Context<Self>) {
        self.last_bounds = Some(bounds);
        self.has_window = false;
        self._activation = None;
        self.editing = None;
        self.open_select = None;
        self.stop_capture();
        self.set_window_active(false, cx);
    }

    fn set_window_active(&mut self, active: bool, cx: &mut Context<Self>) {
        self.window_active = active;
        self.update_live(cx);
        self.update_preview(cx);
    }

    /// Can the app talk to the controller now? (connected, no read or save in progress
    /// and no DualSense Mode, which keeps the controller while it starts, runs and stops)
    pub fn can_talk(&self) -> bool {
        self.link == Link::Online && self.is_free()
    }

    /// Can a profile be saved or switched now? With DualSense Mode on too: the engine
    /// pauses. Just not while it is starting or stopping.
    pub fn can_change(&self) -> bool {
        self.link == Link::Online && self.is_idle() && !self.ds.is_changing()
    }

    /// The DualSense Mode engine, if it is on.
    pub fn ds_session(&self) -> Option<Session> {
        match &self.ds {
            DsState::On(mode) => Some(mode.session().clone()),
            _ => None,
        }
    }

    /// The drawing of the last controller read.
    pub fn art(&self) -> &'static Art {
        pad::art(self.snapshot.as_ref().map_or(&MODELS[0], |s| s.model))
    }

    /// Nothing in progress, nor DualSense Mode.
    pub fn is_free(&self) -> bool {
        self.is_idle() && !self.ds.is_busy()
    }

    /// Changes to the profile or to the dock's light that weren't saved.
    pub fn has_unsaved(&self) -> bool {
        self.draft.is_some() || self.dock.draft.is_some()
    }

    /// No reading of the 4 profiles, switch, save, setting, recording, screen upload or driver installation in progress.
    fn is_idle(&self) -> bool {
        !self.reading_all
            && self.save != SaveState::Saving
            && self.option != OptionState::Changing
            && self.switching.is_none()
            && self.capture.is_none()
            && !self.screen.is_sending()
            && self.driver != DriverState::Installing
    }

    /// What the presence watch found (every 1.5 s).
    fn on_presence(&mut self, present: bool, refresh_status: bool, cx: &mut Context<Self>) {
        // During a picture upload the controller goes away on purpose.
        if self.screen.is_sending() {
            return;
        }
        match (&self.link, present) {
            (Link::Online | Link::Untested(_), false) => {
                self.link = Link::Offline(Problem::OutOfRange);
                cx.notify();
            }
            // It's back: read it again (only the active profile, leaving the light alone). With DualSense Mode
            // busy, wait for it to finish.
            (Link::Offline(_), true) if !self.ds.is_busy() => self.rescan(cx),
            // With the window in use, always ask, to show soon a switch made on the controller. The
            // live reading already asks by itself, and this would interrupt it: only for the battery.
            (Link::Online, true) if (refresh_status || (self.window_active && self.live.is_none())) && self.can_talk() => {
                self.refresh_status(cx)
            }
            _ => {}
        }
    }

    /// Reads the battery again and notices if the profile was switched or saved elsewhere (Fn + letter).
    fn refresh_status(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.refreshing, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { device::read_status() }).await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = false;
                // A failure here doesn't end the link: the presence watch decides that.
                let (Ok(now), Some(snapshot)) = (result, this.snapshot.as_mut()) else { return };
                let shown_changed = (snapshot.battery, snapshot.connect_type) != (now.battery, now.connect_type);
                (snapshot.battery, snapshot.connect_type) = (now.battery, now.connect_type);
                let changed = snapshot.slots != now.slots;
                if changed && this.can_talk() {
                    this.start_reading(cx);
                }
                if shown_changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Changes language or theme: right away, and it is remembered.
    pub fn set_prefs(&mut self, prefs: Prefs, cx: &mut Context<Self>) {
        self.prefs = prefs;
        i18n::set(prefs.lang);
        prefs.save();
        cx.notify();
    }

    pub fn set_start_with_windows(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let result = startup::set(enabled);
        self.startup_failed = result.is_err();
        if let Err(e) = result {
            eprintln!("[start with Windows] {e:#}");
        }
        cx.notify();
    }

    pub fn theme(&self, window: &Window) -> Theme {
        let dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        self.prefs.theme.resolve(dark)
    }

    pub fn is_offline(&self) -> bool {
        matches!(self.link, Link::Offline(_))
    }

    pub fn go(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.editing = None;
        self.open_select = None;
        self.stop_capture();
        self.update_live(cx);
        self.update_preview(cx);
        if section == Section::Screen {
            self.show_factory_image(cx);
        }
        // It may have changed elsewhere since the last time.
        if section == Section::Dock && self.dock.link != DockLink::Absent {
            self.read_dock(cx);
        }
        if section == Section::DsMode {
            self.check_driver();
        }
        cx.notify();
    }

    /// Looks for the controller and reads it again (F5). Reads only the active profile.
    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Dock {
            return self.read_dock(cx);
        }
        if self.is_idle() && !self.ds.is_changing() && self.link != Link::Reading {
            self.start_reading(cx);
        }
    }

    pub fn start_reading(&mut self, cx: &mut Context<Self>) {
        self.link = Link::Reading;
        cx.notify();
        self.read_snapshot(cx);
    }

    /// The read itself; the caller has already set `link = Reading`.
    fn read_snapshot(&mut self, cx: &mut Context<Self>) {
        let ds = self.ds_session();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::read_snapshot(ds.as_ref()) }).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Found::Untested(found)) => {
                        this.snapshot = None;
                        this.draft = None;
                        this.link = Link::Untested(found);
                    }
                    Ok(Found::Ready(snapshot)) => {
                        this.names.remember(&snapshot);
                        this.snapshot = Some(*snapshot);
                        this.rebase_draft();
                        this.link = Link::Online;
                        if this.section == Section::Screen {
                            this.show_factory_image(cx);
                        }
                    }
                    // The previous reading (if any) stays on the page, marked as old.
                    Err(e) => this.link = Link::Offline(Problem::from_error(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the 4 profiles and goes back to the active one. Only with the controller connected and free.
    pub fn read_all_profiles(&mut self, cx: &mut Context<Self>) {
        let Some(active) = self.snapshot.as_ref().map(|s| s.slots.active) else { return };
        if !self.can_talk() {
            return;
        }
        self.reading_all = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::read_all_profiles(active) }).await;
            let _ = this.update(cx, |this, cx| {
                this.reading_all = false;
                match result {
                    Ok(profiles) => {
                        if let Some(snapshot) = this.snapshot.as_mut() {
                            snapshot.profiles = profiles;
                            this.names.remember(snapshot);
                        }
                        this.rebase_draft();
                    }
                    Err(e) => this.link = Link::Offline(Problem::from_error(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Turns DualSense Mode on or off (click or Ctrl+D). Never called on its own. Without its driver, shows how to get it.
    pub fn toggle_ds(&mut self, cx: &mut Context<Self>) {
        match &self.ds {
            DsState::Off | DsState::Failed(_) if self.driver != DriverState::Ready => self.go(Section::DsMode, cx),
            DsState::Off | DsState::Failed(_) => self.start_ds(cx),
            DsState::On(_) => self.stop_ds(None, cx),
            DsState::Starting | DsState::Stopping => {}
        }
    }

    /// Can DualSense Mode be turned on now? (turning it off is always possible)
    pub fn can_start_ds(&self) -> bool {
        self.can_talk() && self.driver == DriverState::Ready && matches!(self.ds, DsState::Off | DsState::Failed(_))
    }

    fn start_ds(&mut self, cx: &mut Context<Self>) {
        if !self.can_start_ds() {
            return;
        }
        self.ds = DsState::Starting;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { device::start_ds_mode() }).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(mode) => {
                        this.ds = DsState::On(Box::new(mode));
                        this.start_ticker(cx);
                    }
                    Err(e) => {
                        this.ds = DsState::Failed(Problem::from_error(&e));
                        this.check_driver();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Turns it off. `reason` = why it stopped, when it wasn't the person.
    fn stop_ds(&mut self, reason: Option<Problem>, cx: &mut Context<Self>) {
        let DsState::On(mode) = std::mem::replace(&mut self.ds, DsState::Stopping) else { return };
        self.ticker = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::stop_ds_mode(*mode) }).await;
            let _ = this.update(cx, |this, cx| {
                this.ds = match (result, reason) {
                    (Err(e), _) => DsState::Failed(Problem::from_error(&e)),
                    (Ok(_), Some(reason)) => DsState::Failed(reason),
                    (Ok(_), None) => DsState::Off,
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        self.ticker = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            let keep = this.update(cx, |this, cx| this.on_tick(cx)).unwrap_or(false);
            if !keep {
                break;
            }
        }));
    }

    fn on_tick(&mut self, cx: &mut Context<Self>) -> bool {
        let running = match &self.ds {
            DsState::On(mode) => mode.is_running(),
            _ => return false,
        };
        if !running {
            self.stop_ds(Some(Problem::DsStopped), cx);
            return false;
        }
        // If the profile was switched on the controller, the engine starts applying the new one.
        self.follow_active_profile(cx);
        cx.notify();
        true
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme(window);
        let at = Page::new(window.viewport_size());
        let content = match self.section {
            Section::Home => ui::home::render(self, &t, &at, cx),
            Section::DsMode => ui::ds_mode::render(self, &t, &at, cx),
            Section::Sticks => ui::sticks::render(self, &t, &at, cx),
            Section::Buttons => ui::buttons::render(self, &t, &at, cx),
            Section::Gyro => ui::gyro::render(self, &t, &at, cx),
            Section::Lights => ui::lights::render(self, &t, &at, cx),
            Section::Screen => ui::screen::render(self, &t, &at, cx),
            Section::Dock => ui::dock::render(self, &t, &at, cx),
            Section::Settings => ui::settings::render(self, &t, &at, cx),
        };
        div()
            .track_focus(&self.focus)
            // Before the open list sees the click.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.dismissed_select = None))
            .on_action(cx.listener(|this, _: &GoHome, _, cx| this.go(Section::Home, cx)))
            .on_action(cx.listener(|this, _: &GoDsMode, _, cx| this.go(Section::DsMode, cx)))
            .on_action(cx.listener(|this, _: &GoSticks, _, cx| this.go(Section::Sticks, cx)))
            .on_action(cx.listener(|this, _: &GoButtons, _, cx| this.go(Section::Buttons, cx)))
            .on_action(cx.listener(|this, _: &GoGyro, _, cx| this.go(Section::Gyro, cx)))
            .on_action(cx.listener(|this, _: &GoLights, _, cx| this.go(Section::Lights, cx)))
            .on_action(cx.listener(|this, _: &GoScreen, _, cx| this.go(Section::Screen, cx)))
            .on_action(cx.listener(|this, _: &GoDock, _, cx| this.go(Section::Dock, cx)))
            .on_action(cx.listener(|this, _: &GoSettings, _, cx| this.go(Section::Settings, cx)))
            .on_action(cx.listener(|this, _: &ToggleDsMode, _, cx| this.toggle_ds(cx)))
            .on_action(cx.listener(|this, _: &Rescan, _, cx| this.rescan(cx)))
            .on_action(cx.listener(|this, _: &Save, _, cx| this.save_here(cx)))
            .on_action(cx.listener(|this, _: &ToggleCapture, _, cx| this.toggle_capture(cx)))
            .on_action(cx.listener(|this, _: &CloseOverlay, _, cx| {
                this.stop_capture();
                this.close_select(cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.text)
            .font_family(FONT)
            .child(ui::title_bar::render(window, &t))
            .child(
                div().flex_1().min_h_0().flex().child(ui::sidebar::render(self, &t, cx)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                // One scroll position per page: they don't carry over.
                                .id(("content", self.section as usize))
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .px(px(PAD_X))
                                .child(content.max_w(px(MAX_W)).mx_auto()),
                        )
                        .children(ui::status_bar::render(self, &t, cx)),
                ),
            )
    }
}
