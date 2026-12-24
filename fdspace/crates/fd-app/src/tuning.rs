//! Sticks, triggers, grip vibration, gyro and light in the profile's draft. The first half is pure logic
//! on the blocks; the second, what the pages ask of `AppView`.

use crate::app::AppView;
use crate::editor;
use crate::i18n::tr;
use fd_proto::profile::feel::{FeelMode, TriggerFeel};
use fd_proto::profile::grip::{self, GripVibration};
use fd_proto::profile::gyro::{self, Gyro};
use fd_proto::profile::light::{self, Light};
use fd_proto::profile::response::StickResponse;
use fd_proto::profile::Hand;
use gpui::Context;
use std::ops::Range;

/// A part of the profile that is edited (and counts as one change) as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Stick(Hand),
    Trigger(Hand),
    Grip,
    Gyro,
    Light,
}

impl Part {
    const ALL: [Part; 7] = [
        Part::Stick(Hand::Left),
        Part::Stick(Hand::Right),
        Part::Trigger(Hand::Left),
        Part::Trigger(Hand::Right),
        Part::Grip,
        Part::Gyro,
        Part::Light,
    ];

    fn areas(self) -> Vec<Range<usize>> {
        match self {
            Part::Stick(hand) => StickResponse::areas(hand).to_vec(),
            Part::Trigger(hand) => vec![TriggerFeel::area(hand)],
            Part::Grip => vec![grip::GRIP],
            Part::Gyro => vec![gyro::AREA],
            Part::Light => vec![light::AREA],
        }
    }

    /// Same setting in both blocks, even if with different bytes?
    fn same(self, a: &[u8], b: &[u8]) -> bool {
        match self {
            Part::Stick(hand) => StickResponse::read(a, hand) == StickResponse::read(b, hand),
            Part::Trigger(hand) => TriggerFeel::read(a, hand) == TriggerFeel::read(b, hand),
            Part::Grip => grip(a) == grip(b),
            Part::Gyro => Gyro::read(a) == Gyro::read(b),
            Part::Light => match (Light::read(a), Light::read(b)) {
                (Some(a), Some(b)) => a.same(&b),
                _ => a.get(light::AREA) == b.get(light::AREA),
            },
        }
    }

    fn copy(self, from: &[u8], to: &mut [u8]) {
        for area in self.areas() {
            // A profile in another format comes without the light.
            if let (Some(to), Some(from)) = (to.get_mut(area.clone()), from.get(area)) {
                to.copy_from_slice(from);
            }
        }
    }

    pub fn changed(self, saved: &[u8], draft: &[u8]) -> bool {
        self.areas().into_iter().any(|area| saved.get(area.clone()) != draft.get(area))
    }
}

pub fn changed_parts(saved: &[u8], draft: &[u8]) -> impl Iterator<Item = Part> {
    let changed: Vec<_> = Part::ALL.into_iter().filter(|p| p.changed(saved, draft)).collect();
    changed.into_iter()
}

/// Carries over to `new` (the profile read again) the parts edited between `base` and `draft`.
pub fn carry(base: &[u8], draft: &[u8], new: &mut [u8]) {
    for part in changed_parts(base, draft).filter(|p| !p.same(draft, new)).collect::<Vec<_>>() {
        part.copy(draft, new);
    }
}

/// Does byte `at` of the block belong to one of these parts?
pub fn is_part(at: usize) -> bool {
    Part::ALL.into_iter().flat_map(Part::areas).any(|area| area.contains(&at))
}

/// Parts with the same setting as the saved one get the saved bytes back.
pub fn keep_equal(draft: &mut [u8], saved: &[u8]) {
    for part in Part::ALL.into_iter().filter(|p| p.same(draft, saved)).collect::<Vec<_>>() {
        part.copy(saved, draft);
    }
}

/// Applies `write` to the draft. If the setting becomes the saved one again, the original bytes come back: the
/// same setting may have different bytes (the factory curve rounds down).
fn change(draft: &mut [u8], saved: &[u8], part: Part, write: impl FnOnce(&mut [u8])) {
    write(draft);
    if part.same(draft, saved) {
        part.copy(saved, draft);
    }
}

pub fn grip(block: &[u8]) -> GripVibration {
    grip::parse_grip(&block[grip::GRIP])
}

pub fn part_name(part: Part) -> &'static str {
    match part {
        Part::Stick(Hand::Left) => tr().stick_left,
        Part::Stick(Hand::Right) => tr().stick_right,
        Part::Trigger(Hand::Left) => tr().trigger_left,
        Part::Trigger(Hand::Right) => tr().trigger_right,
        Part::Grip => tr().grips,
        Part::Gyro => tr().gyro,
        Part::Light => tr().light_title,
    }
}

/// The button in the drawing ([`keys`] number) that stands for each part.
const ON_PAD: [(u8, Part); 4] =
    [(14, Part::Stick(Hand::Left)), (15, Part::Stick(Hand::Right)), (12, Part::Trigger(Hand::Left)), (13, Part::Trigger(Hand::Right))];
pub const PAD_KEYS: [u8; 4] = [14, 15, 12, 13];

pub fn pad_key(part: Part) -> Option<u8> {
    ON_PAD.iter().find(|(_, p)| *p == part).map(|(key, _)| *key)
}

/// Which of the buttons that turn the gyro on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GyroKey {
    First,
    /// Only with the "hold" activation.
    Second,
}

/// Buttons that can turn the gyro on, in the order of the list.
pub fn gyro_keys() -> impl Iterator<Item = u8> {
    editor::TARGETS.into_iter().chain(editor::EXTRAS)
}

impl AppView {
    /// Chooses a stick or trigger in the drawing.
    pub fn select_part(&mut self, key: u8, cx: &mut Context<Self>) {
        if let Some((_, part)) = ON_PAD.iter().find(|(k, _)| *k == key) {
            self.selected_part = *part;
            cx.notify();
        }
    }

    pub fn edit_stick(&mut self, hand: Hand, cx: &mut Context<Self>, with: impl FnOnce(&mut StickResponse)) {
        self.edit(cx, |draft, saved| {
            let mut r = StickResponse::read(draft, hand);
            with(&mut r);
            change(draft, saved, Part::Stick(hand), |b| r.write(b, hand));
        });
    }

    pub fn edit_trigger(&mut self, hand: Hand, cx: &mut Context<Self>, with: impl FnOnce(&mut TriggerFeel)) {
        self.edit(cx, |draft, saved| {
            let mut feel = TriggerFeel::read(draft, hand);
            with(&mut feel);
            change(draft, saved, Part::Trigger(hand), |b| feel.write(b, hand));
        });
    }

    /// Changes the trigger's mode: the saved one comes back, if it is the same; otherwise, the starting values.
    pub fn set_trigger_mode(&mut self, hand: Hand, mode: FeelMode, cx: &mut Context<Self>) {
        let Some(saved) = self.saved_block().map(|b| TriggerFeel::read(b, hand)) else { return };
        self.edit_trigger(hand, cx, |feel| {
            if feel.mode != mode {
                *feel = if saved.mode == mode { saved } else { TriggerFeel::new(mode) };
            }
        });
    }

    pub fn edit_grip(&mut self, cx: &mut Context<Self>, with: impl FnOnce(&mut GripVibration)) {
        self.edit(cx, |draft, saved| {
            let mut g = grip(draft);
            with(&mut g);
            change(draft, saved, Part::Grip, |b| grip::write_grip(b, &g));
        });
    }

    pub fn edit_gyro(&mut self, cx: &mut Context<Self>, with: impl FnOnce(&mut Gyro)) {
        self.open_select = None;
        self.edit(cx, |draft, saved| {
            let mut g = Gyro::read(draft);
            with(&mut g);
            change(draft, saved, Part::Gyro, |b| g.write(b));
        });
    }

    pub fn edit_light(&mut self, cx: &mut Context<Self>, with: impl FnOnce(&mut Light)) {
        self.edit(cx, |draft, saved| {
            let Some(mut light) = Light::read(draft) else { return };
            with(&mut light);
            change(draft, saved, Part::Light, |b| light.write(b));
        });
    }

    pub fn set_gyro_key(&mut self, which: GyroKey, key: Option<u8>, cx: &mut Context<Self>) {
        self.edit_gyro(cx, |g| match which {
            GyroKey::First => g.key = key,
            GyroKey::Second => g.second_key = key,
        });
    }

    /// Chooses in the drawing the button that turns the gyro on.
    pub fn pick_gyro_key(&mut self, key: u8, cx: &mut Context<Self>) {
        self.set_gyro_key(GyroKey::First, Some(key), cx);
    }

    /// Copies the setting of the stick or trigger `part` to the one on the other side.
    pub fn copy_to_other_side(&mut self, part: Part, cx: &mut Context<Self>) {
        let Some(block) = self.shown_block() else { return };
        match part {
            Part::Stick(hand) => {
                let r = StickResponse::read(block, hand);
                self.edit_stick(hand.other(), cx, |other| *other = r);
            }
            Part::Trigger(hand) => {
                let feel = TriggerFeel::read(block, hand);
                self.edit_trigger(hand.other(), cx, |other| *other = feel);
            }
            Part::Grip | Part::Gyro | Part::Light => {}
        }
    }
}

pub fn other_side(part: Part) -> Option<Part> {
    match part {
        Part::Stick(hand) => Some(Part::Stick(hand.other())),
        Part::Trigger(hand) => Some(Part::Trigger(hand.other())),
        Part::Grip | Part::Gyro | Part::Light => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Draft;

    /// With the Apex 5's factory bytes (curve rounded down).
    fn factory() -> Vec<u8> {
        let mut b = vec![0u8; 840];
        for hand in Hand::BOTH {
            StickResponse::default().write(&mut b, hand);
            TriggerFeel::new(FeelMode::Normal).write(&mut b, hand);
            let extra = StickResponse::areas(hand)[1].start;
            b[extra + 1..extra + 10].copy_from_slice(&[50, 62, 75, 87, 100, 112, 125, 137, 150]);
        }
        b
    }

    #[test]
    fn going_back_restores_the_original_bytes() {
        let saved = factory();
        let mut draft = saved.clone();
        let stick = Part::Stick(Hand::Left);
        let mut r = StickResponse::read(&saved, Hand::Left);
        r.set_center(12);
        change(&mut draft, &saved, stick, |b| r.write(b, Hand::Left));
        assert_eq!(changed_parts(&saved, &draft).collect::<Vec<_>>(), [stick]);
        r.set_center(0);
        change(&mut draft, &saved, stick, |b| r.write(b, Hand::Left));
        assert_eq!(draft, saved);
    }

    #[test]
    fn gyro_counts_once_and_goes_back() {
        use fd_proto::profile::gyro::{Activation, Target};
        let saved = fd_proto::profile::factory::block(0);
        let mut draft = saved.clone();
        let mut g = Gyro::read(&saved);
        (g.target, g.activation) = (Target::Stick(Hand::Right), Activation::Hold);
        change(&mut draft, &saved, Part::Gyro, |b| g.write(b));
        assert_eq!(editor::differences(&saved, &draft), 1);
        (g.target, g.activation) = (Target::Off, Activation::Toggle);
        change(&mut draft, &saved, Part::Gyro, |b| g.write(b));
        assert_eq!(draft, saved);
    }

    #[test]
    fn the_light_is_one_change() {
        use fd_proto::profile::light::Effect;
        let saved = fd_proto::profile::factory::block(0);
        let mut draft = saved.clone();
        let mut light = Light::read(&saved).unwrap();
        light.set_effect(Effect::Off);
        change(&mut draft, &saved, Part::Light, |b| light.write(b));
        assert_eq!((editor::differences(&saved, &draft), changed_parts(&saved, &draft).collect::<Vec<_>>()), (1, vec![Part::Light]));
        change(&mut draft, &saved, Part::Light, |b| Light::read(&saved).unwrap().write(b));
        assert_eq!(draft, saved);
    }

    #[test]
    fn rereading_keeps_tuning() {
        let saved = factory();
        let mut d = Draft::new(0, &saved);
        TriggerFeel::new(FeelMode::Racing).write(&mut d.block, Hand::Right);
        assert_eq!(d.changes(), 1);
        let mut reread = saved.clone();
        let mut r = StickResponse::default();
        r.set_edge(10);
        r.write(&mut reread, Hand::Left); // changed elsewhere
        d.rebase(&reread);
        assert_eq!(TriggerFeel::read(&d.block, Hand::Right).mode, FeelMode::Racing);
        assert_eq!(StickResponse::read(&d.block, Hand::Left).edge, 10);
        assert_eq!(d.changes(), 1);
        // The controller already has what was edited: nothing pending.
        let done = d.block.clone();
        d.rebase(&done);
        assert!(d.is_empty());
    }
}
