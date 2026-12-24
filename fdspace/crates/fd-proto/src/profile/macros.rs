//! Macros in the profile: a block of 538 bytes (protocol < 0x0302).
//!
//! `[count, offsets (up to the maximum of macros), units...]`. Each unit starts at
//! `1 + max + offset × 4` and has `[button, number of steps (u16 LE), activation, steps...]`; each step is
//! `[time (u16 LE, cumulative, × minimum interval), button, event]`.
//! The intervals between cycles are in the extra area, in units of 10 ms.

use super::directions;

/// Most macros per profile.
pub fn max_macros(proto: u16) -> usize {
    if proto >= 0x0302 { 10 } else { 5 }
}

/// Time unit of the steps, in ms.
pub fn time_unit_ms(proto: u16) -> u32 {
    if proto >= 0x0302 { 1 } else { 10 }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroStep {
    /// Time since the previous step, in ms.
    pub delay_ms: u32,
    pub key: u8,
    /// See [`event`].
    pub event: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Macro {
    /// The button that fires it.
    pub key: u8,
    /// 0 none, 1 once, 2 hold, 3 toggle ([`activation`]).
    pub activation: u8,
    pub steps: Vec<MacroStep>,
    /// Interval between cycles in ms, if the profile has the extra area.
    pub interval_ms: Option<u32>,
}

/// `block` = the 538 bytes; `intervals` = extra area (5 bytes, × 10 ms), if there is one.
pub fn parse_macros(block: &[u8], intervals: Option<&[u8]>, proto: u16) -> Vec<Macro> {
    let max = max_macros(proto);
    let n = block[0] as usize;
    if n == 0 || n > max {
        return Vec::new();
    }
    let unit = time_unit_ms(proto);
    let base = 1 + max;
    let mut out = Vec::new();
    for i in 0..n {
        let start = base + block[1 + i] as usize * 4;
        let end = if i + 1 == n { block.len() } else { (base + block[2 + i] as usize * 4).min(block.len()) };
        if start + 4 > end {
            continue;
        }
        let u = &block[start..end];
        let mut steps = Vec::new();
        let mut previous = 0u32;
        let count = u16::from_le_bytes([u[1], u[2]]) as usize;
        for s in u[4..].chunks_exact(4).take(count) {
            let at = u16::from_le_bytes([s[0], s[1]]) as u32 * unit;
            steps.push(MacroStep { delay_ms: at.saturating_sub(previous), key: s[2], event: s[3] });
            previous = at;
        }
        out.push(Macro {
            key: u[0],
            activation: u[3],
            steps,
            interval_ms: intervals.and_then(|iv| iv.get(i)).filter(|&&b| b != 0xFF).map(|&b| b as u32 * 10),
        });
    }
    out
}

/// Bytes of the macros in the profile's block and, in the extra area, of the intervals between cycles.
pub const BLOCK: std::ops::Range<usize> = 230..768;
pub const INTERVALS: std::ops::Range<usize> = 820..825;
/// Target, in the button table, of a button that fires a macro.
const MACRO_TARGET: u8 = 32;
/// Longest a macro can last (Space Station's limit).
pub const MAX_MS: u32 = 65_000;
/// Longest pause between cycles that fits in the byte (255 = no value).
pub const MAX_INTERVAL_MS: u32 = 2540;

/// The pause between cycles from the factory.
pub const DEFAULT_INTERVAL_MS: u32 = 30;

/// How a macro runs.
pub mod activation {
    pub const ONCE: u8 = 1;
    /// Repeats while the button is held.
    pub const HOLD: u8 = 2;
    /// One press starts repeating, another stops.
    pub const TOGGLE: u8 = 3;
}

/// What a step does. Space Station also shows "hold" (5), but only on screen,
/// joining a press and a release: it is never stored.
pub mod event {
    pub const RELEASE: u8 = 0;
    pub const PRESS: u8 = 1;
    pub const LEFT_STICK: u8 = 2;
    pub const RIGHT_STICK: u8 = 3;
}

impl Macro {
    /// Time of the last step.
    pub fn length_ms(&self) -> u32 {
        self.steps.iter().map(|s| s.delay_ms).sum()
    }
}

fn proto_of(block: &[u8]) -> u16 {
    u16::from_le_bytes([block[0], block[1]])
}

/// The macros of a whole profile block.
pub fn from_profile(block: &[u8]) -> Vec<Macro> {
    parse_macros(&block[BLOCK], block.get(INTERVALS), proto_of(block))
}

/// Units of 4 bytes available: each macro takes one, plus one per step.
pub fn capacity(proto: u16) -> usize {
    (BLOCK.len() - 1 - max_macros(proto)) / 4
}

/// Do they fit in the profile? (count, space shared by all of them, and duration)
pub fn fit(macros: &[Macro], proto: u16) -> bool {
    macros.len() <= max_macros(proto)
        && macros.iter().map(|m| m.steps.len() + 1).sum::<usize>() <= capacity(proto)
        && macros.iter().all(|m| m.length_ms() <= MAX_MS)
}

/// Writes the macros into the block and marks in the
/// button table who fires them. Only for the Apex 5's protocol (< 0x0302: after that macros have
/// a command of their own). `false` = they don't fit; the block stays as it was.
pub fn write_to_profile(block: &mut [u8], macros: &[Macro]) -> bool {
    let proto = proto_of(block);
    if proto >= 0x0302 || !fit(macros, proto) {
        return false;
    }
    let unit = time_unit_ms(proto);
    let mut out = vec![0u8; 1 + max_macros(proto)];
    out[0] = macros.len() as u8;
    let mut offset = 0;
    for (i, m) in macros.iter().enumerate() {
        out[1 + i] = offset as u8;
        offset += m.steps.len() + 1;
        let count = (m.steps.len() as u16).to_le_bytes();
        out.extend([m.key, count[0], count[1], m.activation]);
        let mut at = 0;
        for s in &m.steps {
            at += s.delay_ms / unit;
            out.extend((at as u16).to_le_bytes());
            out.extend([s.key, s.event]);
        }
        write_target(block, m.key);
    }
    block[BLOCK].fill(0xFF);
    block[BLOCK.start..BLOCK.start + out.len()].copy_from_slice(&out);
    if let Some(area) = block.get_mut(INTERVALS) {
        area.fill((DEFAULT_INTERVAL_MS / 10) as u8);
        for (byte, m) in area.iter_mut().zip(macros) {
            *byte = (m.interval_ms.unwrap_or(DEFAULT_INTERVAL_MS).min(MAX_INTERVAL_MS) / 10) as u8;
        }
    }
    true
}

fn write_target(block: &mut [u8], key: u8) {
    let at = super::write::KEYS_OFFSET + key as usize * 3;
    block[at..at + 3].copy_from_slice(&[MACRO_TARGET, 0, 0]);
}

/// A press as the screen shows it: a button or a stick direction, when it starts and how long it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    /// Button, or the direction ([`directions`]) if `stick` isn't 0.
    pub key: u8,
    pub start_ms: u32,
    pub hold_ms: u32,
    /// `event::LEFT_STICK`, `event::RIGHT_STICK` or 0 (button).
    pub stick: u8,
}

impl Press {
    pub fn button(key: u8, start_ms: u32, hold_ms: u32) -> Press {
        Press { key, start_ms, hold_ms, stick: 0 }
    }

    pub fn end_ms(&self) -> u32 {
        self.start_ms + self.hold_ms
    }
}

/// The controller's steps → presses. What is never released lasts until the end. A stick direction lasts
/// until the same stick's next one, or until it goes back to the center.
pub fn to_presses(steps: &[MacroStep]) -> Vec<Press> {
    let total: u32 = steps.iter().map(|s| s.delay_ms).sum();
    let mut out: Vec<Press> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0;
    for s in steps {
        at += s.delay_ms;
        let stick = if s.event == event::LEFT_STICK || s.event == event::RIGHT_STICK { s.event } else { 0 };
        if s.event != event::PRESS {
            let ends = |p: &Press| p.stick == stick && (stick != 0 || p.key == s.key);
            if let Some(i) = open.iter().position(|&i| ends(&out[i])) {
                let press = &mut out[open.remove(i)];
                press.hold_ms = at - press.start_ms;
            }
        }
        if s.event == event::PRESS || (stick != 0 && s.key != directions::CENTER) {
            open.push(out.len());
            out.push(Press { key: s.key, start_ms: at, hold_ms: total - at, stick });
        }
    }
    out
}

/// Presses → steps. Times in multiples of 10 ms and, as in Space Station, at least 10 ms
/// between one step and the next; at the same moment, a release comes before a press.
pub fn to_steps(presses: &[Press]) -> Vec<MacroStep> {
    const UNIT: u32 = 10;
    let round = |ms: u32| (ms + UNIT / 2) / UNIT * UNIT;
    let mut events: Vec<(u32, u8, u8)> = Vec::new();
    for p in presses {
        let start = round(p.start_ms);
        let end = start + round(p.hold_ms).max(UNIT);
        if p.stick == 0 {
            events.push((start, event::PRESS, p.key));
            events.push((end, event::RELEASE, p.key));
            continue;
        }
        events.push((start, p.stick, p.key));
        // If the same stick has already gone another way, that wins: it doesn't go back to the center.
        let next = presses.iter().filter(|o| o.stick == p.stick).map(|o| round(o.start_ms)).filter(|&s| s > start).min();
        if next.is_none_or(|next| next > end) {
            events.push((end, p.stick, directions::CENTER));
        }
    }
    events.sort_by_key(|&(at, event, _)| (at, event));
    // The macro starts at its first step.
    let first = events.first().map_or(0, |e| e.0);
    let mut previous = None;
    events
        .into_iter()
        .map(|(at, event, key)| {
            let at = previous.map_or(at - first, |p| (at - first).max(p + UNIT));
            let delay_ms = at - previous.unwrap_or(0);
            previous = Some(at);
            MacroStep { delay_ms, key, event }
        })
        .collect()
}

pub fn event_name(event: u8) -> &'static str {
    match event {
        0 => "release",
        1 => "press",
        2 => "left stick",
        3 => "right stick",
        _ => "?",
    }
}

pub fn activation_name(activation: u8) -> &'static str {
    match activation {
        0 => "none",
        1 => "once",
        2 => "hold",
        3 => "toggle",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_macro_two_steps() {
        let mut block = vec![0xFFu8; 538];
        block[0] = 1; // one macro
        block[1] = 0; // offset 0
        let base = 1 + 5;
        // button M1 (18), 2 steps, "once" activation
        block[base..base + 4].copy_from_slice(&[18, 2, 0, 1]);
        // press A at 0 ms, release A at 50 ms (5 × 10 ms)
        block[base + 4..base + 8].copy_from_slice(&[0, 0, 4, 1]);
        block[base + 8..base + 12].copy_from_slice(&[5, 0, 4, 0]);
        let m = parse_macros(&block, Some(&[3, 0xFF, 0xFF, 0xFF, 0xFF]), 0x0301);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].key, m[0].activation, m[0].interval_ms), (18, 1, Some(30)));
        assert_eq!(m[0].steps, vec![MacroStep { delay_ms: 0, key: 4, event: 1 }, MacroStep { delay_ms: 50, key: 4, event: 0 }]);
    }

    fn sample(key: u8, presses: &[Press], activation: u8) -> Macro {
        Macro { key, activation, steps: to_steps(presses), interval_ms: Some(120) }
    }

    #[test]
    fn macros_round_trip_in_a_profile() {
        let mut block = vec![0xFFu8; 840];
        block[0] = 0x01;
        block[1] = 0x03;
        // Two overlapping presses, and one after.
        let presses = [Press::button(4, 0, 60), Press::button(5, 30, 200), Press::button(4, 300, 50)];
        let macros = vec![sample(18, &presses, activation::ONCE), sample(22, &presses[..1], activation::TOGGLE)];
        assert!(write_to_profile(&mut block, &macros));
        assert_eq!(from_profile(&block), macros);
        assert_eq!(to_presses(&macros[0].steps), presses);
        // The header: 2 macros; the second starts after 6 steps + 1.
        assert_eq!(&block[230..236], &[2, 0, 7, 0, 0, 0]);
        assert_eq!(&block[236..240], &[18, 6, 0, 1]);
        assert_eq!(&block[13 + 18 * 3..16 + 18 * 3], &[32, 0, 0]);
        assert!(write_to_profile(&mut block, &[]));
        // No macros: equal to the factory block read from the controller.
        assert_eq!(&block[230..237], &[0, 0, 0, 0, 0, 0, 0xFF]);
        assert_eq!(&block[820..825], &[3; 5]);
    }

    #[test]
    fn limits() {
        let press: Vec<Press> = (0..64).map(|i| Press::button(4, i * 100, 50)).collect();
        assert_eq!(capacity(0x0301), 133);
        assert!(fit(&[sample(18, &press, 1)], 0x0301)); // 129 units
        assert!(!fit(&[sample(18, &press, 1), sample(19, &press[..2], 1)], 0x0301)); // 134
        assert!(!fit(&[sample(18, &[Press::button(4, 0, 66_000)], 1)], 0x0301));
        assert!(!fit(&vec![sample(18, &press[..1], 1); 6], 0x0301));
    }

    #[test]
    fn steps_are_rounded_spaced_and_start_at_zero() {
        // Releasing A and pressing B at the same moment: release first, 10 ms apart.
        let steps = to_steps(&[Press::button(4, 503, 47), Press::button(5, 550, 3)]);
        let flat: Vec<_> = steps.iter().map(|s| (s.delay_ms, s.key, s.event)).collect();
        assert_eq!(flat, vec![(0, 4, 1), (50, 4, 0), (10, 5, 1), (10, 5, 0)]);
        assert!(to_steps(&[]).is_empty());
    }

    #[test]
    fn stick_moves_last_until_the_next_one() {
        let stick = |key, start_ms, hold_ms| Press { key, start_ms, hold_ms, stick: event::LEFT_STICK };
        // Up, then right away right (no center in between), center, and left afterwards.
        let presses = [stick(161, 0, 100), Press::button(4, 50, 30), stick(163, 100, 200), stick(167, 400, 100)];
        let steps = to_steps(&presses);
        let sticks: Vec<_> = steps.iter().filter(|s| s.event == event::LEFT_STICK).map(|s| s.key).collect();
        assert_eq!(sticks, [161, 163, 160, 167, 160]);
        assert_eq!(to_presses(&steps), presses);
        // Overlapping: the new direction cuts the previous one.
        assert_eq!(to_presses(&to_steps(&[stick(161, 0, 300), stick(163, 200, 200)])), [stick(161, 0, 200), stick(163, 200, 200)]);
        // The two sticks don't mix.
        let right = Press { stick: event::RIGHT_STICK, ..stick(165, 50, 100) };
        assert_eq!(to_presses(&to_steps(&[stick(161, 0, 300), right])), [stick(161, 0, 300), right]);
    }
}
