//! Recording a macro: what is pressed on the controller becomes a macro's list.

use crate::{Controller, Live, Transport};
use anyhow::Result;
use fd_proto::input::RawInput;
use fd_proto::profile::macros::Press;
use fd_proto::profile::recorder::Recorder;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

impl<T: Transport> Controller<T> {
    /// Records until `stop` or the limit. `live` gets each packet and the presses up to it.
    pub fn capture_macro(&self, max_presses: usize, stop: &AtomicBool, mut live: impl FnMut(&RawInput, &[Press])) -> Result<Vec<Press>> {
        let started = Instant::now();
        let now = || started.elapsed().as_millis() as u32;
        let mut recorder = Recorder::new(max_presses);
        self.stream_input(
            || !stop.load(Ordering::Relaxed),
            |packet| {
                let Live::Input(raw) = packet else { return true };
                let at = now();
                let more = recorder.feed(&raw, at);
                live(&raw, &recorder.presses(at));
                more
            },
        )?;
        Ok(recorder.presses(now()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeController;

    #[test]
    fn captures_until_the_limit_and_turns_raw_mode_off() {
        let ctl = Controller::with_transport(FakeController::new());
        ctl.dev().play(&[0, 1 << 4, 1 << 4, 0]);
        let mut seen = 0;
        let presses = ctl.capture_macro(1, &AtomicBool::new(false), |_, _| seen += 1).unwrap();
        assert_eq!((presses.len(), presses[0].key, seen), (1, 4, 4));
        assert!(!ctl.dev().raw_mode());
    }

    #[test]
    fn stop_ends_the_capture() {
        let ctl = Controller::with_transport(FakeController::new());
        assert!(ctl.capture_macro(5, &AtomicBool::new(true), |_, _| {}).unwrap().is_empty());
        assert!(!ctl.dev().raw_mode());
    }
}
