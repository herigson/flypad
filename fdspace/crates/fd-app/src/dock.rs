//! The dock in `AppView`. It is a separate device: it works without the controller and with DualSense Mode
//! on, and has a draft of its own.
//!
//! The light goes through a draft (Save to dock); the options take effect right away, like the controller's.

use crate::app::{AppView, Section};
use crate::color::Picking;
use crate::device;
use crate::problem::Problem;
use fd_control::DockState;
use fd_proto::dock::light::{Effect, Light};
use fd_proto::dock::Setting;
use gpui::{AsyncApp, Context, WeakEntity};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DockLink {
    /// Not on Windows' device list.
    #[default]
    Absent,
    Reading,
    Online,
    /// It is connected, but the read failed.
    Failed(Problem),
}

/// What is being sent to the dock.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DockTask {
    #[default]
    Idle,
    Saving,
    /// The light was saved; goes away in a few seconds.
    Saved,
    SaveFailed(Problem),
    ChangingOption,
    OptionFailed(Problem),
}

#[derive(Default)]
pub struct DockView {
    pub link: DockLink,
    /// Last reading.
    pub state: Option<DockState>,
    /// Light chosen and not saved yet (`None` = same as saved).
    pub draft: Option<Light>,
    pub task: DockTask,
    pub picking: Picking,
}

impl DockView {
    pub fn saved_light(&self) -> Option<Light> {
        self.state.as_ref().map(|s| Light::read(&s.led))
    }

    /// The draft, if there is one, otherwise the saved light.
    pub fn light(&self) -> Option<Light> {
        self.draft.clone().or_else(|| self.saved_light())
    }

    pub fn is_on(&self, setting: Setting) -> bool {
        self.state.as_ref().is_some_and(|s| s.info.is_on(setting))
    }

    /// Connected and with nothing in progress.
    pub fn is_ready(&self) -> bool {
        self.link == DockLink::Online && !matches!(self.task, DockTask::Saving | DockTask::ChangingOption)
    }
}

impl AppView {
    /// What the presence watch found (every 1.5 s).
    pub fn on_dock_presence(&mut self, present: bool, cx: &mut Context<Self>) {
        match (&self.dock.link, present) {
            (DockLink::Absent, true) => self.read_dock(cx),
            (DockLink::Online | DockLink::Failed(_), false) => {
                self.dock.link = DockLink::Absent;
                cx.notify();
            }
            _ => {}
        }
    }

    /// Reads the dock again. Changes nothing in it, and the draft stays.
    pub fn read_dock(&mut self, cx: &mut Context<Self>) {
        if self.dock.link == DockLink::Reading || matches!(self.dock.task, DockTask::Saving | DockTask::ChangingOption) {
            return;
        }
        self.dock.link = DockLink::Reading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { device::read_dock() }).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(state) => this.dock_answered(state),
                    Err(e) => {
                        this.dock.link = match Problem::from_error(&e) {
                            Problem::NotFound => DockLink::Absent,
                            other => DockLink::Failed(other),
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn dock_answered(&mut self, state: DockState) {
        self.dock.state = Some(state);
        self.dock.link = DockLink::Online;
        self.drop_equal_draft();
    }

    fn drop_equal_draft(&mut self) {
        let saved = self.dock.saved_light();
        self.dock.draft = self.dock.draft.take().filter(|d| saved.is_none_or(|s| !s.same(d)));
    }

    pub fn edit_dock_light(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Light)) {
        let Some(mut light) = self.dock.light().filter(|_| self.dock.is_ready()) else { return };
        change(&mut light);
        self.dock.draft = Some(light);
        self.dock.task = DockTask::Idle;
        self.drop_equal_draft();
        cx.notify();
    }

    pub fn set_effect(&mut self, effect: Effect, cx: &mut Context<Self>) {
        self.open_select = None;
        self.edit_dock_light(cx, |light| light.set_effect(effect));
    }

    pub fn discard_light(&mut self, cx: &mut Context<Self>) {
        if self.dock.task != DockTask::Saving {
            self.dock.draft = None;
            self.dock.task = DockTask::Idle;
            cx.notify();
        }
    }

    /// Saves the light to the dock: it changes right away and is stored.
    pub fn save_light(&mut self, cx: &mut Context<Self>) {
        let Some(wanted) = self.dock.draft.clone().filter(|_| self.dock.is_ready()) else { return };
        self.dock.task = DockTask::Saving;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let led = wanted.to_config();
            let result = cx.background_executor().spawn(async move { device::write_dock_led(&led) }).await;
            let _ = this.update(cx, |this, cx| {
                this.dock.task = match result {
                    Ok(state) => {
                        this.dock_answered(state);
                        if this.dock.draft.is_none() { DockTask::Saved } else { DockTask::SaveFailed(Problem::NotApplied) }
                    }
                    Err(e) => DockTask::SaveFailed(Problem::from_error(&e)),
                };
                cx.notify();
            });
            forget_saved(this, cx).await;
        })
        .detach();
    }

    /// Turns one of the dock's options on or off. Takes effect right away.
    pub fn toggle_dock_option(&mut self, setting: Setting, cx: &mut Context<Self>) {
        if !self.dock.is_ready() {
            return;
        }
        let wanted = !self.dock.is_on(setting);
        self.dock.task = DockTask::ChangingOption;
        self.open_select = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::set_dock_option(setting, wanted) }).await;
            let _ = this.update(cx, |this, cx| {
                this.dock.task = match result {
                    Ok(state) => {
                        let kept = state.info.is_on(setting) == wanted;
                        this.dock_answered(state);
                        if kept { DockTask::Idle } else { DockTask::OptionFailed(Problem::NotApplied) }
                    }
                    Err(e) => DockTask::OptionFailed(Problem::from_error(&e)),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Ctrl+S: saves what the open page shows as pending.
    pub fn save_here(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Dock && self.dock.draft.is_some() {
            self.save_light(cx);
        } else {
            self.save_to_controller(cx);
        }
    }
}

/// Takes the "saved" off the status bar after 3 s.
async fn forget_saved(this: WeakEntity<AppView>, cx: &mut AsyncApp) {
    cx.background_executor().timer(Duration::from_secs(3)).await;
    let _ = this.update(cx, |this, cx| {
        if this.dock.task == DockTask::Saved {
            this.dock.task = DockTask::Idle;
            cx.notify();
        }
    });
}
