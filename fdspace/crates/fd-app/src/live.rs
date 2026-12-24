//! Live sticks, triggers and buttons on the controller's drawing, while a page that shows it is
//! open and the window is focused. During a macro recording, the recording does the reading.
//!
//! The reading keeps the controller busy, but gives way: `device::watch_input` ends by itself when
//! another operation wants to talk to it (save, switch profiles, turn DualSense Mode on), and it
//! starts again here when the controller is free. With DualSense Mode on, the engine does the reading and
//! the position comes from it.

use crate::app::{AppView, DsState, Section};
use crate::device::{self, Seen};
use fd_proto::input::RawInput;
use fd_proto::profile::{Hand, Slots};
use gpui::{Context, Task};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// ~30 frames per second.
const FRAME: Duration = Duration::from_millis(33);
const RETRY: Duration = Duration::from_millis(300);

pub struct LiveInput {
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<Seen>>,
    _reader: Task<()>,
    _frames: Task<()>,
}

impl Drop for LiveInput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn lock(latest: &Mutex<Seen>) -> MutexGuard<'_, Seen> {
    latest.lock().unwrap_or_else(|p| p.into_inner())
}

/// What changes on the page: without this, the trembling of a stick at rest would redraw everything nonstop.
/// The gyro only counts where it is shown (`with_gyro`), because it is almost never still.
fn visible(raw: Option<RawInput>, with_gyro: bool) -> Option<([i16; 4], u8, u8, u32, [i16; 3])> {
    let gyro = |r: &RawInput| if with_gyro { r.gyro.map(|v| v / 128) } else { [0; 3] };
    raw.map(|r| ([r.lx, r.ly, r.rx, r.ry].map(|v| v / 256), r.lt, r.rt, r.buttons, gyro(&r)))
}

/// Position of a stick: −1 to 1 on each axis, y up.
pub fn position(raw: &RawInput, hand: Hand) -> (f32, f32) {
    let (x, y) = match hand {
        Hand::Left => (raw.lx, raw.ly),
        Hand::Right => (raw.rx, raw.ry),
    };
    let unit = |v: i16| (v as f32 / i16::MAX as f32).max(-1.);
    (unit(x), unit(y))
}

/// Travel of a trigger, 0 to 1.
pub fn travel(raw: &RawInput, hand: Hand) -> f32 {
    let v = match hand {
        Hand::Left => raw.lt,
        Hand::Right => raw.rt,
    };
    v as f32 / 255.
}

impl AppView {
    /// The last position read (`None` = nothing being read now).
    pub fn live_input(&self) -> Option<RawInput> {
        if let Some(capture) = &self.capture {
            return capture.live.lock().unwrap_or_else(|p| p.into_inner()).0;
        }
        let live = self.live.as_ref()?;
        match &self.ds {
            DsState::On(mode) => mode.session().latest_input(),
            _ => lock(&live.latest).input,
        }
    }

    /// The active profile according to whoever is reading the controller now: the DualSense Mode engine or the
    /// live reading. `None` = nobody reading, or no reply yet.
    fn slots_seen(&self) -> Option<Slots> {
        match &self.ds {
            DsState::On(mode) => mode.session().slots(),
            _ => lock(&self.live.as_ref()?.latest).slots.clone(),
        }
    }

    /// Reads again if the profile was switched or saved on the controller itself (Fn + letter).
    pub fn follow_active_profile(&mut self, cx: &mut Context<Self>) {
        let now = self.slots_seen();
        if now.is_some() && now.as_ref() != self.snapshot.as_ref().map(|s| &s.slots) && self.can_change() {
            self.start_reading(cx);
        }
    }

    /// Starts or ends the reading according to the page and the window's focus.
    pub fn update_live(&mut self, cx: &mut Context<Self>) {
        let wanted = matches!(self.section, Section::Sticks | Section::Buttons | Section::Gyro) && self.window_active;
        if !wanted {
            self.live = None;
        } else if self.live.is_none() {
            self.live = Some(start(cx));
        }
    }
}

fn start(cx: &mut Context<AppView>) -> LiveInput {
    let stop = Arc::new(AtomicBool::new(false));
    let latest = Arc::new(Mutex::new(Seen::default()));
    let (reader_stop, reader_latest) = (stop.clone(), latest.clone());
    let reader = cx.spawn(async move |this, cx| loop {
        let Ok(free) = this.update(cx, |this, _| this.can_talk()) else { break };
        if free {
            let (stop, latest) = (reader_stop.clone(), reader_latest.clone());
            // A failure here doesn't end the link: the presence watch decides that.
            let _ = cx.background_executor().spawn(async move { device::watch_input(&stop, &latest) }).await;
            // Another operation is about to use the controller: what was seen before it is no longer valid.
            *lock(&reader_latest) = Seen::default();
        }
        cx.background_executor().timer(RETRY).await;
    });
    let frames = cx.spawn(async move |this, cx| {
        let mut drawn = None;
        loop {
            cx.background_executor().timer(FRAME).await;
            let alive = this.update(cx, |this, cx| {
                this.follow_active_profile(cx);
                let now = visible(this.live_input(), this.section == Section::Gyro);
                if now != drawn {
                    drawn = now;
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        }
    });
    LiveInput { stop, latest, _reader: reader, _frames: frames }
}
