//! Draft and saved (DESIGN.md, section 8): editing works on a copy of the profile's block;
//! nothing goes to the controller until the person saves. The difference between the two copies decides
//! what the status bar says ("N unsaved changes").
//!
//! Pure logic; `device::save_profile` does the saving.

use crate::i18n::tr;
use crate::problem::Problem;
use crate::tuning;
use fd_control::FailureKind;
use fd_proto::model::Card;
use fd_proto::profile::keys::{self, KeyMapping};
use fd_proto::profile::macros::{self, Macro, Press};
use fd_proto::profile::write::{self, TurboActivation, TURBO_DEFAULT};

/// The copy of profile `slot` being edited. It keeps its own base: reading the controller again neither erases
/// what the person edited nor mistakes a half-done save for the saved profile.
#[derive(Debug, Clone)]
pub struct Draft {
    pub slot: u8,
    /// The profile as it was saved when the editing began.
    pub base: Vec<u8>,
    pub block: Vec<u8>,
    /// Blocks sent in saves that ended uncertain (`FailureKind::Uncertain`): the
    /// controller may have pieces of them. Empty = the controller has `base`.
    pub attempts: Vec<Vec<u8>>,
}

impl Draft {
    pub fn new(slot: u8, saved: &[u8]) -> Draft {
        Draft { slot, base: saved.to_vec(), block: saved.to_vec(), attempts: Vec::new() }
    }

    pub fn changes(&self) -> usize {
        differences(&self.base, &self.block)
    }

    pub fn is_uncertain(&self) -> bool {
        !self.attempts.is_empty()
    }

    /// Nothing edited and nothing pending in the controller: can be dropped without losing anything.
    pub fn is_empty(&self) -> bool {
        self.block == self.base && !self.is_uncertain()
    }

    /// The controller was read again and has `saved`: puts the edits on top of it. After an
    /// uncertain save the reading can't be the base (it shows the copy in use, maybe half done).
    pub fn rebase(&mut self, saved: &[u8]) {
        if self.is_uncertain() || self.base == saved {
            return;
        }
        let mut block = saved.to_vec();
        if name(&self.base) != name(&self.block) {
            set_name(&mut block, saved, &name(&self.block));
        }
        for key in (0..32u8).filter(|&k| key_changed(&self.base, &self.block, k)) {
            let wanted = mapping(&self.block, key);
            if wanted == KeyMapping::Macro {
                set_macro(&mut block, saved, key, macro_of(&self.block, key));
            } else if mapping(saved, key) != wanted {
                set_macro(&mut block, saved, key, None);
                block[key_bytes(key)].copy_from_slice(&self.block[key_bytes(key)]);
            }
        }
        tuning::carry(&self.base, &self.block, &mut block);
        for i in (0..block.len()).filter(|&i| is_other(i) && self.base[i] != self.block[i]) {
            block[i] = self.block[i];
        }
        self.base = saved.to_vec();
        self.block = block;
    }
}

/// How many settings change from `a` to `b`: buttons, name, sticks, triggers, vibration and gyro
/// count one each; what the app doesn't edit, one in all. It is 0 only if they are equal.
pub fn differences(a: &[u8], b: &[u8]) -> usize {
    let other = (0..a.len()).any(|i| is_other(i) && a[i] != b[i]);
    let named = changed_keys(a, b) + (name(a) != name(b)) as usize + tuning::changed_parts(a, b).count() + other as usize;
    named.max((a != b) as usize)
}

/// A byte of the block that no page edits. (The version is the controller's: it doesn't count.)
fn is_other(at: usize) -> bool {
    const KEYS_END: usize = write::KEYS_OFFSET + 32 * 3;
    let known = [
        write::KEYS_OFFSET..KEYS_END,
        write::DATA_VERSION_OFFSET..write::DATA_VERSION_OFFSET + 2,
        macros::BLOCK,
        macros::INTERVALS,
        NAME_AREA,
    ];
    !known.iter().any(|area| area.contains(&at)) && !tuning::is_part(at)
}

/// Replaces the whole draft with `source` (a backup or the factory profile). What means the same
/// as what is saved keeps the saved bytes, so that nothing is sent for no reason.
pub fn restore(draft: &mut [u8], saved: &[u8], source: &[u8]) {
    draft.copy_from_slice(source);
    let keep = |draft: &mut [u8], area: std::ops::Range<usize>| draft[area.clone()].copy_from_slice(&saved[area]);
    keep(draft, write::DATA_VERSION_OFFSET..write::DATA_VERSION_OFFSET + 2);
    if name(draft) == name(saved) {
        keep(draft, NAME_AREA);
    }
    if macros::from_profile(draft) == macros::from_profile(saved) {
        keep(draft, macros::BLOCK);
        keep(draft, macros::INTERVALS);
    }
    for key in (0..32).filter(|&k| mapping(source, k) == mapping(saved, k)) {
        keep(draft, key_bytes(key));
    }
    tuning::keep_equal(draft, saved);
}

/// State of the save (status bar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveState {
    Idle,
    Saving,
    /// It worked; goes away in a few seconds.
    Done(Outcome),
    /// How the controller ended up and why.
    Failed(FailureKind, Problem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    /// An uncertain save was undone.
    Restored,
    /// The profile had changed elsewhere; the draft was let go.
    ShowingCurrent,
}

impl Outcome {
    pub fn text(self) -> &'static str {
        match self {
            Outcome::Saved => tr().saved,
            Outcome::Restored => tr().restored,
            Outcome::ShowingCurrent => tr().changed_showing_current,
        }
    }
}

pub fn failure_text(kind: FailureKind, why: &Problem) -> String {
    let text = match kind {
        FailureKind::Unchanged => tr().failed_unchanged,
        FailureKind::Uncertain => tr().failed_uncertain,
        FailureKind::Conflict => tr().failed_conflict,
    };
    text(&why.text())
}

/// The Apex 5's 6 extra buttons (M1–M6).
/// M1, M2, M5 and M6 checked by pressing them one at a time in the
/// guided capture (docs/03). **Provisional:** which side each paddle (M3/M4) is on.
pub const EXTRAS: std::ops::RangeInclusive<u8> = 18..=23;

/// Buttons a remapping can point to, in the order of the list ([`keys`] numbers).
pub const TARGETS: [u8; 16] = [4, 5, 7, 8, 10, 11, 12, 13, 14, 15, 6, 9, 0, 2, 3, 1];

/// Name of a button ("View", "D-pad up", "Back right").
pub fn key_label(key: u8) -> &'static str {
    match key {
        0 => tr().dpad_up,
        1 => tr().dpad_right,
        2 => tr().dpad_down,
        3 => tr().dpad_left,
        6 => "View",
        9 => "Menu",
        18 => tr().back_right,
        19 => tr().back_left,
        20 => tr().paddle_left,
        21 => tr().paddle_right,
        22 => tr().top_left,
        23 => tr().top_right,
        other => keys::key_name(other),
    }
}

/// A button whose side hasn't been checked on the controller yet (the removable paddles).
pub fn is_provisional(key: u8) -> bool {
    matches!(key, 20 | 21)
}

pub fn is_extra(key: u8) -> bool {
    EXTRAS.contains(&key)
}

/// Name for "not remapped": on an extra button (M1–M6) it means doing nothing in Xbox mode; on the others,
/// the button does its own job.
fn same_label(key: u8) -> String {
    if is_extra(key) {
        tr().no_function.into()
    } else {
        (tr().default_key)(key_label(key))
    }
}

/// A button's turbo, as the page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turbo {
    pub activation: TurboActivation,
    pub frequency: u8,
}

impl Turbo {
    pub fn new(activation: TurboActivation) -> Turbo {
        Turbo { activation, frequency: TURBO_DEFAULT }
    }

    pub fn of(m: KeyMapping) -> Option<Turbo> {
        match m {
            KeyMapping::Turbo { activation, frequency, .. } => {
                let activation = if activation == 2 { TurboActivation::Toggle } else { TurboActivation::Hold };
                Some(Turbo { activation, frequency })
            }
            _ => None,
        }
    }
}

/// Which button `key` presses with mapping `m`: `None` = it isn't remapped.
pub fn target(key: u8, m: KeyMapping) -> Option<u8> {
    match m {
        KeyMapping::Key(to) | KeyMapping::Turbo { output: to, .. } if to != key => Some(to),
        _ => None,
    }
}

/// What the Function field shows: turbo has its own row, so only the output button here.
pub fn target_label(key: u8, m: KeyMapping) -> String {
    match (m, target(key, m)) {
        (KeyMapping::Macro, _) => "Macro".into(),
        (KeyMapping::KeyboardOrSpecial, _) => function_name(key, m),
        (_, Some(to)) => key_label(to).to_string(),
        (_, None) => same_label(key),
    }
}

/// Turbo needs a button to repeat: an extra one without a function has none.
pub fn can_turbo(key: u8, m: KeyMapping) -> bool {
    !matches!(m, KeyMapping::Macro | KeyMapping::KeyboardOrSpecial) && (target(key, m).is_some() || !is_extra(key))
}

const NAME_AREA: std::ops::Range<usize> = write::NAME_OFFSET..write::NAME_OFFSET + 2 * write::NAME_UNITS;

fn key_bytes(key: u8) -> std::ops::Range<usize> {
    let at = write::KEYS_OFFSET + key as usize * 3;
    at..at + 3
}

/// The macro `key` fires.
pub fn macro_of(block: &[u8], key: u8) -> Option<Macro> {
    (mapping(block, key) == KeyMapping::Macro).then(|| macros::from_profile(block).into_iter().find(|m| m.key == key)).flatten()
}

/// Puts (or takes off, with `None`) `key`'s macro in the draft. If the macros become the saved
/// ones again, the original bytes come back too. Taking it off leaves the button not remapped.
/// `false` = it doesn't fit; the draft stays as it was.
pub fn set_macro(draft: &mut [u8], saved: &[u8], key: u8, new: Option<Macro>) -> bool {
    let had = mapping(draft, key) == KeyMapping::Macro;
    let removing = new.is_none();
    let mut list = macros::from_profile(draft);
    let at = list.iter().position(|m| m.key == key);
    match (at, new) {
        (Some(i), Some(m)) => list[i] = m,
        (Some(i), None) => drop(list.remove(i)),
        (None, Some(m)) => list.push(m),
        (None, None) if !had => return true,
        (None, None) => {}
    }
    if !macros::write_to_profile(draft, &list) {
        return false;
    }
    if removing {
        write::set_key(draft, key, None);
    }
    if list == macros::from_profile(saved) {
        draft[macros::BLOCK].copy_from_slice(&saved[macros::BLOCK]);
        draft[macros::INTERVALS].copy_from_slice(&saved[macros::INTERVALS]);
    }
    true
}

/// How many more presses fit in `key`'s macro (each one is two steps).
pub fn room_for_presses(block: &[u8], key: u8) -> usize {
    let used: usize = macros::from_profile(block).iter().filter(|m| m.key != key).map(|m| m.steps.len() + 1).sum();
    (macros::capacity(0x0301).saturating_sub(used + 1)) / 2
}

/// The press that "add" puts at the end: like the last one, a little after it.
pub fn next_press(presses: &[Press]) -> Press {
    const GAP_MS: u32 = 50;
    const HOLD_MS: u32 = 50;
    const A: u8 = 4;
    match (presses.last(), presses.iter().map(Press::end_ms).max()) {
        (Some(last), Some(end)) => Press { start_ms: end + GAP_MS, hold_ms: HOLD_MS, ..*last },
        _ => Press::button(A, 0, HOLD_MS),
    }
}

/// Is there room for a new macro? (up to 5 per profile)
pub fn can_add_macro(block: &[u8]) -> bool {
    macros::from_profile(block).len() < macros::max_macros(0x0301) && room_for_presses(block, 0xFF) > 0
}

/// First button with a macro that has no presses (it can't be saved like that).
pub fn empty_macro(block: &[u8]) -> Option<u8> {
    (0..32u8).find(|&k| mapping(block, k) == KeyMapping::Macro && macro_of(block, k).is_none_or(|m| m.steps.is_empty()))
}

/// Name stored in the block.
pub fn name(block: &[u8]) -> String {
    fd_proto::profile::block_name(block)
}

/// Changes the name in the draft; the saved name comes back with its original bytes. Empty or too long
/// changes nothing.
pub fn set_name(draft: &mut [u8], saved: &[u8], new: &str) {
    if name(saved) == new {
        draft[NAME_AREA].copy_from_slice(&saved[NAME_AREA]);
    } else {
        let _ = write::set_name(draft, new);
    }
}

/// Options in `key`'s selector: "not remapped" first, then the other buttons.
pub fn options_for(key: u8) -> Vec<(Option<u8>, String)> {
    let mut out = vec![(None, same_label(key))];
    out.extend(TARGETS.iter().filter(|&&to| to != key).map(|&to| (Some(to), key_label(to).to_string())));
    out
}

/// A button's mapping in the block.
pub fn mapping(block: &[u8], key: u8) -> KeyMapping {
    let at = write::KEYS_OFFSET + key as usize * 3;
    keys::parse_key(key, [block[at], block[at + 1], block[at + 2]])
}

/// Name of `key`'s current function, to show in the field.
pub fn function_name(key: u8, m: KeyMapping) -> String {
    match m {
        KeyMapping::Same => same_label(key),
        KeyMapping::Key(to) => key_label(to).to_string(),
        KeyMapping::Turbo { output, frequency, .. } => (tr().turbo)(key_label(output), frequency),
        KeyMapping::Macro => tr().macro_word.into(),
        KeyMapping::KeyboardOrSpecial => tr().keyboard_or_special.into(),
    }
}

/// Remapped buttons, for the profile's summary: "M1 → RB".
pub fn remapped(mappings: &[KeyMapping], card: &Card) -> Vec<String> {
    card.keys
        .iter()
        .filter_map(|&key| {
            let m = *mappings.get(key as usize)?;
            let name = if is_extra(key) { keys::key_name(key) } else { key_label(key) };
            (m != KeyMapping::Same).then(|| format!("{name} → {}", function_name(key, m)))
        })
        .collect()
}

/// Changes `key`'s function and turbo in the draft. If it becomes the saved one again, that button's
/// original bytes are restored: the draft is identical again and nothing is sent for no reason
/// (the same function may have different bytes, like `FF 00 00` and `FF FF FF`).
pub fn set_function(draft: &mut [u8], saved: &[u8], key: u8, to: Option<u8>, turbo: Option<Turbo>) {
    let to = to.filter(|&to| to != key);
    let turbo = turbo.filter(|_| to.is_some() || !is_extra(key));
    let wanted = match (to, turbo) {
        (_, Some(t)) => KeyMapping::Turbo { output: to.unwrap_or(key), activation: t.activation as u8, frequency: t.frequency },
        (Some(to), None) => KeyMapping::Key(to),
        (None, None) => KeyMapping::Same,
    };
    if mapping(draft, key) == KeyMapping::Macro {
        set_macro(draft, saved, key, None);
    }
    if mapping(saved, key) == wanted {
        draft[key_bytes(key)].copy_from_slice(&saved[key_bytes(key)]);
    } else if let Some(t) = turbo {
        write::set_turbo(draft, key, to.unwrap_or(key), t.activation, t.frequency);
    } else {
        write::set_key(draft, key, to);
    }
}

/// How many buttons changed function between saved and draft (by meaning).
pub fn changed_keys(saved: &[u8], draft: &[u8]) -> usize {
    (0..32u8).filter(|&k| key_changed(saved, draft, k)).count()
}

pub fn key_changed(saved: &[u8], draft: &[u8], key: u8) -> bool {
    mapping(saved, key) != mapping(draft, key) || macro_of(saved, key) != macro_of(draft, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_and_counting() {
        // Saved with `FF FF FF` (same meaning as `FF 00 00`).
        let saved = vec![0xFFu8; 840];
        let mut draft = saved.clone();
        set_function(&mut draft, &saved, 18, Some(11), None);
        assert_eq!(mapping(&draft, 18), KeyMapping::Key(11));
        assert_eq!(function_name(18, mapping(&draft, 18)), "RB");
        assert_eq!(function_name(19, mapping(&draft, 19)), "None");
        assert_eq!(function_name(4, mapping(&draft, 4)), "Default (A)");
        assert_eq!(options_for(4).len(), 16); // not remapped + 15 others (A doesn't become A)
        assert_eq!(changed_keys(&saved, &draft), 1);
        // Back to the saved function: the draft is identical, byte by byte.
        set_function(&mut draft, &saved, 18, None, None);
        assert_eq!(changed_keys(&saved, &draft), 0);
        assert_eq!(draft, saved);
    }

    #[test]
    fn turbo_and_name() {
        let mut saved = vec![0xFFu8; 840];
        write::set_name(&mut saved, "Padrão").unwrap();
        let mut draft = saved.clone();
        let turbo = Turbo::new(TurboActivation::Hold);
        // Ordinary button: repeats itself. Extra one without a function: nothing to repeat.
        set_function(&mut draft, &saved, 4, None, Some(turbo));
        assert_eq!((target(4, mapping(&draft, 4)), Turbo::of(mapping(&draft, 4))), (None, Some(turbo)));
        set_function(&mut draft, &saved, 22, None, Some(turbo));
        assert_eq!(mapping(&draft, 22), KeyMapping::Same);
        assert!(!can_turbo(22, KeyMapping::Same) && can_turbo(22, KeyMapping::Key(8)) && can_turbo(4, KeyMapping::Same));
        set_name(&mut draft, &saved, "Corrida");
        assert_eq!((name(&draft), changed_keys(&saved, &draft)), ("Corrida".into(), 1));
        // Empty and too long don't count.
        set_name(&mut draft, &saved, "");
        set_name(&mut draft, &saved, "12345678901");
        assert_eq!(name(&draft), "Corrida");
        set_name(&mut draft, &saved, &name(&saved));
        set_function(&mut draft, &saved, 4, None, None);
        assert_eq!(draft, saved);
    }

    #[test]
    fn macros_in_the_draft() {
        use macros::to_steps;
        let mut saved = vec![0xFFu8; 840];
        saved[..2].copy_from_slice(&[1, 3]);
        assert!(macros::write_to_profile(&mut saved, &[]));
        let new = |hold| Macro { key: 18, activation: 1, steps: to_steps(&[Press::button(4, 0, hold)]), interval_ms: Some(30) };
        let mut d = Draft::new(0, &saved);
        assert!(can_add_macro(&d.block));
        set_macro(&mut d.block, &saved, 18, Some(Macro { steps: vec![], ..new(0) }));
        assert_eq!((empty_macro(&d.block), d.changes()), (Some(18), 1));
        set_macro(&mut d.block, &saved, 18, Some(new(50)));
        assert_eq!((empty_macro(&d.block), macro_of(&d.block, 18)), (None, Some(new(50))));
        assert_eq!(next_press(&[]), Press::button(4, 0, 50));
        assert_eq!(next_press(&[Press::button(4, 0, 300), Press::button(5, 100, 50)]), Press::button(5, 350, 50));
        assert_eq!(room_for_presses(&d.block, 18), 66);
        assert_eq!(room_for_presses(&d.block, 19), 64);
        // Reading again with another change from elsewhere keeps the edited macro.
        let mut reread = saved.clone();
        write::set_key(&mut reread, 4, Some(5));
        d.rebase(&reread);
        assert_eq!((macro_of(&d.block, 18), mapping(&d.block, 4)), (Some(new(50)), KeyMapping::Key(5)));
        // Only the contents changed: that counts too.
        let with_macro = d.block.clone();
        set_macro(&mut d.block, &with_macro, 18, Some(new(90)));
        assert_eq!(changed_keys(&with_macro, &d.block), 1);
        // Changing the function takes the macro away.
        set_function(&mut d.block, &reread, 18, None, None);
        assert_eq!(d.block, reread);
    }

    #[test]
    fn restoring_a_whole_profile() {
        use fd_proto::profile::factory;
        let mut saved = factory::block(0);
        write::set_data_version(&mut saved, 0x1234);
        // `FF FF FF` and `FF 00 00` are the same: not counted, not sent.
        saved[key_bytes(5)].fill(0xFF);
        let mut d = Draft::new(0, &saved);
        restore(&mut d.block, &saved, &factory::block(0));
        assert!(d.is_empty());

        let mut old = factory::block(0);
        write::set_key(&mut old, 18, Some(11));
        write::set_name(&mut old, "FPS").unwrap();
        old[830] = 1; // gyro curve: the app doesn't show it, but it comes back too
        restore(&mut d.block, &saved, &old);
        assert_eq!((d.changes(), name(&d.block), mapping(&d.block, 18)), (3, "FPS".into(), KeyMapping::Key(11)));
        assert_eq!(d.block[225..227], saved[225..227]);
        // Reading the controller again keeps everything that was restored.
        let mut reread = saved.clone();
        write::set_key(&mut reread, 4, Some(5));
        d.rebase(&reread);
        assert_eq!((d.changes(), d.block[830], mapping(&d.block, 4)), (3, 1, KeyMapping::Key(5)));
    }

    #[test]
    fn rereading_keeps_edits_and_outside_changes() {
        let saved = vec![0xFFu8; 840];
        let mut d = Draft::new(0, &saved);
        assert!(d.is_empty());
        set_function(&mut d.block, &saved, 22, Some(8), None);
        set_name(&mut d.block, &saved, "FPS");
        let mut reread = saved.clone();
        write::set_key(&mut reread, 4, Some(5)); // changed elsewhere
        d.rebase(&reread);
        assert_eq!((mapping(&d.block, 22), mapping(&d.block, 4)), (KeyMapping::Key(8), KeyMapping::Key(5)));
        assert_eq!((d.changes(), name(&d.block)), (2, "FPS".into()));

        // Uncertain save: what is read (maybe half done) doesn't become the base.
        d.attempts.push(d.block.clone());
        let half = d.block.clone();
        d.rebase(&half);
        assert_eq!(d.base, reread);
        assert!(!d.is_empty());
    }
}
