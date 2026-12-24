//! Turns the raw packets of somebody playing into macro presses. Pure logic.

use super::directions::{self, CENTER};
use super::macros::{event, Press, MAX_MS};
use crate::input::RawInput;

/// Buttons a macro can press: the 16 of an Xbox controller (0-15). M1–M6, Home, Fn and
/// Turbo are left out.
const RECORDABLE: u32 = 0xFFFF;
/// A direction that lasts less than this before becoming another is only the way there: taking the
/// stick to a diagonal passes through "up" or "right".
const PASSING_MS: u32 = 40;

/// Records up to `max_presses` presses or [`MAX_MS`]. Time counts from the first press.
pub struct Recorder {
    presses: Vec<Press>,
    /// Presses not released yet (indexes into `presses`).
    open: Vec<usize>,
    /// Buttons and direction of each stick in the previous packet.
    before: Option<(u32, [u8; 2])>,
    first_ms: Option<u32>,
    max_presses: usize,
}

impl Recorder {
    pub fn new(max_presses: usize) -> Recorder {
        Recorder { presses: Vec::new(), open: Vec::new(), before: None, first_ms: None, max_presses }
    }

    /// One packet, `now_ms` after the recording started. `false` = the limit was reached.
    pub fn feed(&mut self, raw: &RawInput, now_ms: u32) -> bool {
        let buttons = raw.buttons & RECORDABLE;
        let was = self.before.map_or([CENTER; 2], |(_, sticks)| sticks);
        let sticks = [directions::of(raw.lx, raw.ly, was[0]), directions::of(raw.rx, raw.ry, was[1])];
        // What was already held when the recording started doesn't count.
        let (before, was) = self.before.replace((buttons, sticks)).unwrap_or((buttons, sticks));
        for key in 0..16u8 {
            let bit = 1 << key;
            match (before & bit != 0, buttons & bit != 0) {
                (false, true) => self.press(Press::button(key, 0, 0), now_ms),
                (true, false) => self.release(|p| p.stick == 0 && p.key == key, now_ms),
                _ => {}
            }
        }
        for (i, stick) in [event::LEFT_STICK, event::RIGHT_STICK].into_iter().enumerate() {
            if sticks[i] != was[i] {
                self.turn(stick, sticks[i], now_ms);
            }
        }
        self.at(now_ms) < MAX_MS && (self.presses.len() < self.max_presses || !self.open.is_empty())
    }

    /// Time since the first press.
    fn at(&self, now_ms: u32) -> u32 {
        now_ms - self.first_ms.unwrap_or(now_ms)
    }

    fn press(&mut self, press: Press, now_ms: u32) {
        let at = self.at(now_ms);
        if self.presses.len() < self.max_presses && at < MAX_MS {
            self.first_ms.get_or_insert(now_ms);
            self.open.push(self.presses.len());
            self.presses.push(Press { start_ms: at, ..press });
        }
    }

    fn release(&mut self, which: impl Fn(&Press) -> bool, now_ms: u32) {
        let at = self.at(now_ms);
        if let Some(i) = self.open.iter().position(|&i| which(&self.presses[i])) {
            let press = &mut self.presses[self.open.remove(i)];
            press.hold_ms = at - press.start_ms;
        }
    }

    /// The stick changed direction.
    fn turn(&mut self, stick: u8, direction: u8, now_ms: u32) {
        let at = self.at(now_ms);
        let current = self.open.iter().copied().find(|&i| self.presses[i].stick == stick);
        if let Some(press) = current.map(|i| &mut self.presses[i]).filter(|p| direction != CENTER && at - p.start_ms < PASSING_MS) {
            press.key = direction;
            return;
        }
        self.release(|p| p.stick == stick, now_ms);
        if direction != CENTER {
            self.press(Press { stick, ..Press::button(direction, 0, 0) }, now_ms);
        }
    }

    /// The presses so far; the ones still held last until `now_ms`.
    pub fn presses(&self, now_ms: u32) -> Vec<Press> {
        let at = self.at(now_ms).min(MAX_MS);
        let mut out = self.presses.clone();
        for &i in &self.open {
            out[i].hold_ms = at.saturating_sub(out[i].start_ms);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buttons(buttons: u32) -> RawInput {
        RawInput { buttons, ..Default::default() }
    }

    fn left(direction: u8) -> RawInput {
        let (lx, ly) = directions::vector(direction).unwrap();
        RawInput { lx, ly, ..Default::default() }
    }

    #[test]
    fn records_overlapping_presses() {
        let mut r = Recorder::new(10);
        let (a, b) = (1 << 4, 1 << 5);
        r.feed(&buttons(a), 0); // already held at the start: ignored
        r.feed(&buttons(0), 500);
        r.feed(&buttons(a), 1000);
        r.feed(&buttons(a | b | 1 << 18), 1040); // M1 doesn't go in
        r.feed(&buttons(b), 1100);
        assert!(r.feed(&buttons(0), 1300));
        assert_eq!(r.presses(1400), vec![Press::button(4, 0, 100), Press::button(5, 40, 260)]);
    }

    #[test]
    fn stops_at_the_limits() {
        let mut r = Recorder::new(1);
        assert!(r.feed(&buttons(0), 0));
        assert!(r.feed(&buttons(1), 10), "waits for the last one to be released");
        assert!(!r.feed(&buttons(0), 60));
        assert_eq!(r.presses(60), vec![Press::button(0, 0, 50)]);
        let mut r = Recorder::new(5);
        r.feed(&buttons(0), 0);
        r.feed(&buttons(1), 0);
        assert!(!r.feed(&buttons(1), MAX_MS));
        assert_eq!(r.presses(MAX_MS + 500), vec![Press::button(0, 0, MAX_MS)]);
    }

    #[test]
    fn records_stick_directions() {
        let mut r = Recorder::new(10);
        r.feed(&left(163), 0); // already tilted at the start: ignored
        r.feed(&left(CENTER), 100);
        r.feed(&left(161), 1000); // on the way to the diagonal
        r.feed(&left(162), 1020);
        r.feed(&left(163), 1200);
        r.feed(&left(CENTER), 1500);
        let stick = |key, start_ms, hold_ms| Press { key, start_ms, hold_ms, stick: event::LEFT_STICK };
        assert_eq!(r.presses(1600), vec![stick(162, 0, 200), stick(163, 200, 300)]);
    }
}
