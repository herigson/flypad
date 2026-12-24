//! What moves by itself on the pages: the preview of the light and of the controller's screen. Only with one of them
//! open and the window focused, and if Windows doesn't ask for less animation.

use crate::app::{AppView, Section};
use crate::system;
use gpui::{Context, Task};
use std::time::{Duration, Instant};

/// ~30 frames per second.
const TICK: Duration = Duration::from_millis(33);

impl AppView {
    /// Called when the open page or the window's focus changes.
    pub fn update_preview(&mut self, cx: &mut Context<Self>) {
        let wanted = matches!(self.section, Section::Lights | Section::Screen) && self.window_active && !system::reduce_motion();
        if !wanted {
            self.preview = None;
        } else if self.preview.is_none() {
            self.preview = Some(run(cx));
        }
    }

    fn step_preview(&mut self, passed: Duration, cx: &mut Context<Self>) {
        let moved = match self.section {
            Section::Lights => self.step_light(passed),
            Section::Screen => self.screen.step(passed),
            _ => false,
        };
        if moved {
            cx.notify();
        }
    }
}

fn run(cx: &mut Context<AppView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut last = Instant::now();
        loop {
            cx.background_executor().timer(TICK).await;
            let passed = last.elapsed();
            last = Instant::now();
            if this.update(cx, |this, cx| this.step_preview(passed, cx)).is_err() {
                break;
            }
        }
    })
}
