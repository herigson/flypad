//! The profile applied in software, for raw mode (where the controller sends the physical buttons):
//! stick response, remapping, turbo and macros. Pure logic: time comes from outside.

use crate::input::{apply_profile, RawInput};
use crate::profile::directions;
use crate::profile::keys::KeyMapping;
use crate::profile::macros::{activation, event, Macro};
use crate::profile::response::{apply_raw, StickResponse};
use std::time::Duration;

/// Shortest cycle of a repeating macro (its pause may be 0).
const MIN_CYCLE_MS: u64 = 10;

pub struct Remapper {
    keys: Vec<KeyMapping>,
    macros: Vec<Macro>,
    /// Dead zone, edge and curve: left and right.
    sticks: [StickResponse; 2],
    /// Physical buttons held in the previous packet.
    before: u32,
    /// Per button: turbo on (toggle mode) and when the current turbo started.
    latched: u32,
    turbo_since: [Duration; 32],
    /// Per macro: when the current run started.
    running: Vec<Option<Duration>>,
}

impl Remapper {
    pub fn new(keys: Vec<KeyMapping>, macros: Vec<Macro>) -> Remapper {
        let running = vec![None; macros.len()];
        Remapper { keys, macros, sticks: Default::default(), before: 0, latched: 0, turbo_since: [Duration::ZERO; 32], running }
    }

    pub fn with_sticks(mut self, sticks: [StickResponse; 2]) -> Remapper {
        self.sticks = sticks;
        self
    }

    pub fn apply(&mut self, raw: &RawInput, now: Duration) -> RawInput {
        let mut out = apply_profile(raw, &self.keys);
        // Before the macros: the direction they send goes to the game untouched.
        (out.lx, out.ly) = apply_raw(&self.sticks[0], raw.lx, raw.ly);
        (out.rx, out.ry) = apply_raw(&self.sticks[1], raw.rx, raw.ry);
        let started = raw.buttons & !self.before;
        self.before = raw.buttons;
        self.turbo(raw, started, now, &mut out);
        self.run_macros(raw, started, now, &mut out);
        out
    }

    fn turbo(&mut self, raw: &RawInput, started: u32, now: Duration, out: &mut RawInput) {
        for (key, mapping) in self.keys.iter().enumerate().take(32) {
            let KeyMapping::Turbo { output, activation, frequency } = *mapping else { continue };
            let bit = 1u32 << key;
            if started & bit != 0 {
                self.latched ^= bit;
                self.turbo_since[key] = now;
            }
            // 2 = each press turns it on or off; otherwise only while held.
            let active = if activation == 2 { self.latched & bit != 0 } else { raw.buttons & bit != 0 };
            // Half of the period pressed, half released, starting pressed.
            let halves = now.saturating_sub(self.turbo_since[key]).as_micros() * 2 * frequency.max(1) as u128 / 1_000_000;
            if active && halves % 2 == 0 {
                press(out, output);
            }
        }
    }

    fn run_macros(&mut self, raw: &RawInput, started: u32, now: Duration, out: &mut RawInput) {
        for (m, running) in self.macros.iter().zip(&mut self.running) {
            let bit = 1u32.checked_shl(m.key as u32).unwrap_or(0);
            // The button table decides: a macro no button points to doesn't run.
            if self.keys.get(m.key as usize) != Some(&KeyMapping::Macro) || m.steps.is_empty() {
                continue;
            }
            let pressed_now = started & bit != 0;
            match m.activation {
                activation::TOGGLE if pressed_now => *running = if running.is_some() { None } else { Some(now) },
                activation::HOLD if raw.buttons & bit == 0 => *running = None,
                _ if pressed_now && running.is_none() => *running = Some(now),
                _ => {}
            }
            let Some(since) = *running else { continue };
            let mut at = now.saturating_sub(since).as_millis() as u64;
            let length = m.length_ms() as u64;
            if m.activation == activation::HOLD || m.activation == activation::TOGGLE {
                at %= (length + m.interval_ms.unwrap_or(0) as u64).max(MIN_CYCLE_MS);
            } else if at > length {
                *running = None;
                continue;
            }
            play(m, at, out);
        }
    }
}

/// The macro's state `at` ms after its start: goes through the steps up to there.
fn play(m: &Macro, at: u64, out: &mut RawInput) {
    let mut held = 0u32;
    let (mut left, mut right) = (None, None);
    let mut time = 0u64;
    for s in &m.steps {
        time += s.delay_ms as u64;
        if time > at {
            break;
        }
        let bit = 1u32.checked_shl(s.key as u32).unwrap_or(0);
        match s.event {
            event::PRESS => held |= bit,
            event::RELEASE => held &= !bit,
            event::LEFT_STICK => left = directions::vector(s.key),
            event::RIGHT_STICK => right = directions::vector(s.key),
            _ => {}
        }
    }
    (0..32).filter(|b| held >> b & 1 == 1).for_each(|b| press(out, b));
    // At the center, the stick is the player's again.
    if let Some((x, y)) = left.filter(|&d| d != (0, 0)) {
        (out.lx, out.ly) = (x, y);
    }
    if let Some((x, y)) = right.filter(|&d| d != (0, 0)) {
        (out.rx, out.ry) = (x, y);
    }
}

fn press(out: &mut RawInput, key: u8) {
    if key < 32 {
        out.buttons |= 1 << key;
    }
    match key {
        12 => out.lt = 0xFF,
        13 => out.rt = 0xFF,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::btn;
    use crate::profile::macros::{to_steps, MacroStep, Press};

    const M1: usize = 18;

    fn with(key: usize, mapping: KeyMapping, macros: Vec<Macro>) -> Remapper {
        let mut keys = vec![KeyMapping::Same; 32];
        keys[key] = mapping;
        Remapper::new(keys, macros)
    }

    fn at(r: &mut Remapper, buttons: u32, ms: u64) -> RawInput {
        r.apply(&RawInput { buttons, ..Default::default() }, Duration::from_millis(ms))
    }

    #[test]
    fn each_stick_follows_its_own_response() {
        let mut left = StickResponse::default();
        left.set_center(50);
        let mut r = Remapper::new(Vec::new(), Vec::new()).with_sticks([left, StickResponse::default()]);
        let raw = RawInput { lx: 7200, rx: 7200, ..Default::default() };
        let out = r.apply(&raw, Duration::ZERO);
        assert_eq!((out.lx, out.rx), (0, 7200));
    }

    #[test]
    fn turbo_while_held() {
        // 10 per second: 50 ms pressed, 50 ms released.
        let mut r = with(4, KeyMapping::Turbo { output: 5, activation: 1, frequency: 10 }, vec![]);
        let seen: Vec<bool> = [1000, 1040, 1060, 1090, 1110].map(|ms| at(&mut r, btn::A, ms).buttons == btn::B).to_vec();
        assert_eq!(seen, [true, true, false, false, true]);
        assert_eq!(at(&mut r, 0, 1120).buttons, 0, "soltou, parou");
    }

    #[test]
    fn turbo_toggles_and_reaches_triggers() {
        let mut r = with(4, KeyMapping::Turbo { output: 13, activation: 2, frequency: 10 }, vec![]);
        at(&mut r, btn::A, 0);
        assert_eq!(at(&mut r, 0, 110).rt, 0xFF, "continua depois de soltar");
        assert_eq!(at(&mut r, btn::A, 200).rt, 0, "the second press stops it");
        assert_eq!(at(&mut r, 0, 310).rt, 0);
    }

    fn macro_of(activation: u8) -> Vec<Macro> {
        let steps = to_steps(&[Press::button(4, 0, 50), Press::button(5, 30, 70)]);
        vec![Macro { key: M1 as u8, activation, steps, interval_ms: Some(100) }]
    }

    #[test]
    fn macro_once_plays_to_the_end() {
        let mut r = with(M1, KeyMapping::Macro, macro_of(activation::ONCE));
        assert_eq!(at(&mut r, btn::REAR_RIGHT, 1000).buttons, btn::A);
        assert_eq!(at(&mut r, 0, 1040).buttons, btn::A | btn::B, "segue depois de soltar o gatilho da macro");
        assert_eq!(at(&mut r, 0, 1060).buttons, btn::B);
        assert_eq!(at(&mut r, 0, 1150).buttons, 0);
        assert_eq!(at(&mut r, 0, 1250).buttons, 0, "doesn't repeat");
        assert_eq!(at(&mut r, btn::REAR_RIGHT, 1300).buttons, btn::A, "roda de novo");
    }

    #[test]
    fn macro_loops() {
        let mut hold = with(M1, KeyMapping::Macro, macro_of(activation::HOLD));
        assert_eq!(at(&mut hold, btn::REAR_RIGHT, 0).buttons, btn::A);
        assert_eq!(at(&mut hold, btn::REAR_RIGHT, 210).buttons, btn::A, "ciclo de 100 + 100 de pausa");
        assert_eq!(at(&mut hold, 0, 215).buttons, 0, "soltou, parou");

        let mut toggle = with(M1, KeyMapping::Macro, macro_of(activation::TOGGLE));
        at(&mut toggle, btn::REAR_RIGHT, 0);
        assert_eq!(at(&mut toggle, 0, 410).buttons, btn::A);
        at(&mut toggle, btn::REAR_RIGHT, 420);
        assert_eq!(at(&mut toggle, 0, 610).buttons, 0);
    }

    #[test]
    fn macro_moves_sticks_and_needs_its_button() {
        let steps = vec![
            MacroStep { delay_ms: 0, key: 161, event: event::LEFT_STICK },
            MacroStep { delay_ms: 50, key: 160, event: event::LEFT_STICK },
        ];
        let m = Macro { key: M1 as u8, activation: activation::ONCE, steps, interval_ms: None };
        let mut r = with(M1, KeyMapping::Macro, vec![m.clone()]);
        assert_eq!(at(&mut r, btn::REAR_RIGHT, 0).ly, i16::MAX);
        assert_eq!(at(&mut r, 0, 50).ly, 0);
        let mut orphan = with(M1, KeyMapping::Key(4), vec![m]);
        assert_eq!(at(&mut orphan, btn::REAR_RIGHT, 0).ly, 0);
    }
}
