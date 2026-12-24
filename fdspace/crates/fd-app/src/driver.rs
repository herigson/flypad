//! The driver on the DualSense Mode page: whether it is there, installing it and restarting Windows.

use crate::app::AppView;
use crate::device;
use crate::problem::Problem;
use crate::system::driver::{self, Presence};
use gpui::Context;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverState {
    Ready,
    Missing,
    Installing,
    /// Installed; Windows has to restart. Stays with a problem if asking for the restart failed.
    NeedsRestart(Option<Problem>),
    /// It couldn't be installed; the person can try again.
    Failed(Problem),
}

impl DriverState {
    pub fn read() -> DriverState {
        match driver::presence() {
            Presence::Working => DriverState::Ready,
            Presence::Waiting => DriverState::NeedsRestart(None),
            Presence::Missing => DriverState::Missing,
        }
    }
}

impl AppView {
    /// It may have been installed or removed outside the app. A restart that is needed stays needed.
    pub fn check_driver(&mut self) {
        if !matches!(self.driver, DriverState::Installing | DriverState::NeedsRestart(_)) {
            self.driver = DriverState::read();
        }
    }

    /// USB devices stop for a moment: not in the middle of a conversation with the controller.
    pub fn can_install_driver(&self) -> bool {
        matches!(self.driver, DriverState::Missing | DriverState::Failed(_)) && self.is_free()
    }

    pub fn install_driver(&mut self, cx: &mut Context<Self>) {
        if !self.can_install_driver() {
            return;
        }
        self.driver = DriverState::Installing;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { device::install_driver() }).await;
            let _ = this.update(cx, |this, cx| {
                this.driver = match result {
                    Ok(()) => DriverState::NeedsRestart(None),
                    Err(e) => DriverState::Failed(Problem::from_driver(&e)),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub fn restart_windows(&mut self, cx: &mut Context<Self>) {
        if !self.has_unsaved() {
            let problem = driver::restart_windows().err().map(|e| Problem::Restart(format!("{e:#}")));
            self.driver = DriverState::NeedsRestart(problem);
            cx.notify();
        }
    }
}
