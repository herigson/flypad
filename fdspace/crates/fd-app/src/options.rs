//! Device settings (outside the profiles). They take effect right away: they don't go through the draft.

use crate::app::AppView;
use crate::device;
use crate::problem::Problem;
use fd_proto::settings::Toggle;
use gpui::Context;

/// A setting being changed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum OptionState {
    #[default]
    Idle,
    Changing,
    /// The last one didn't work; the page shows the value the controller has.
    Failed(Problem),
}

impl AppView {
    /// Turns a device setting on or off.
    pub fn toggle_option(&mut self, option: Toggle, cx: &mut Context<Self>) {
        let Some(wanted) = self.snapshot.as_ref().map(|s| !option.read(&s.settings).enabled) else { return };
        if !self.can_change() {
            return;
        }
        self.option = OptionState::Changing;
        let ds = self.ds_session();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::set_option(option, wanted, ds.as_ref()) }).await;
            let _ = this.update(cx, |this, cx| {
                this.option = match result {
                    Ok(settings) => {
                        let kept = option.read(&settings).enabled == wanted;
                        if let Some(snapshot) = this.snapshot.as_mut() {
                            snapshot.settings = settings;
                        }
                        if kept { OptionState::Idle } else { OptionState::Failed(Problem::NotApplied) }
                    }
                    Err(e) => OptionState::Failed(Problem::from_error(&e)),
                };
                cx.notify();
            });
        })
        .detach();
    }
}
