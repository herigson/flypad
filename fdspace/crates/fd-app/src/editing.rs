//! Profile editing in `AppView`: draft, save, discard and profile switch.
//!
//! The draft belongs to a profile. If the active one changes elsewhere (Fn + letter), the draft is
//! kept and the page shows the profile that really is active; saving means going back to the draft's.

use crate::app::{AppView, Capture, EditTarget, InlineEdit, Link, Section, Select};
use crate::color;
use crate::device;
use crate::editor::{self, Draft, Outcome, SaveState, Turbo};
use crate::i18n::tr;
use crate::problem::Problem;
use fd_control::FailureKind;
use crate::ui::text_field::{TextField, TextFieldEvent};
use fd_proto::profile::macros::{self, activation, Macro, Press, DEFAULT_INTERVAL_MS, MAX_MS};
use fd_proto::profile::write::NAME_UNITS;
use gpui::{prelude::*, Context, Window};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where to take the profile: to the draft or back to the base (undoing an uncertain save).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goal {
    Save,
    Undo,
}

impl AppView {
    pub fn active_slot(&self) -> Option<u8> {
        self.snapshot.as_ref().map(|s| s.slots.active)
    }

    /// The draft, if it is the active profile's.
    fn draft_here(&self) -> Option<&Draft> {
        self.draft.as_ref().filter(|d| Some(d.slot) == self.active_slot())
    }

    /// The draft's profile, when it isn't the active one.
    pub fn draft_elsewhere(&self) -> Option<u8> {
        self.draft.as_ref().map(|d| d.slot).filter(|&slot| Some(slot) != self.active_slot())
    }

    /// Saved block of the active profile (what was read, or the draft's base).
    pub fn saved_block(&self) -> Option<&[u8]> {
        match self.draft_here() {
            Some(d) => Some(&d.base),
            None => self.snapshot.as_ref()?.active_profile().map(|p| p.raw.as_slice()),
        }
    }

    /// What the page shows: the active profile's draft, if there is one, otherwise what is saved.
    pub fn shown_block(&self) -> Option<&[u8]> {
        match self.draft_here() {
            Some(d) => Some(&d.block),
            None => self.saved_block(),
        }
    }

    /// Can the buttons be changed now?
    pub fn can_edit(&self) -> bool {
        self.save != SaveState::Saving && self.switching.is_none() && self.capture.is_none() && self.draft_elsewhere().is_none()
    }

    /// Why it can't be saved now (`None` = it can).
    pub fn save_blocker(&self) -> Option<String> {
        if self.is_offline() {
            Some(tr().block_offline.into())
        } else if self.ds.is_changing() {
            Some(tr().block_ds_mode.into())
        } else if let Some(slot) = self.draft_elsewhere() {
            Some((tr().block_other_profile)(slot + 1))
        } else if self.capture.is_some() {
            Some(tr().block_capture.into())
        } else if !self.can_change() {
            Some(tr().block_reading.into())
        } else if let Some(key) = self.draft.as_ref().and_then(|d| editor::empty_macro(&d.block)) {
            Some((tr().block_empty_macro)(editor::key_label(key)))
        } else {
            None
        }
    }

    /// Changes the draft with `change(draft, saved)`. Sends nothing to the controller.
    pub fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut [u8], &[u8])) {
        let (Some(slot), Some(saved)) = (self.active_slot(), self.saved_block().map(<[u8]>::to_vec)) else { return };
        if !self.can_edit() {
            return;
        }
        let mut draft = self.draft.take().unwrap_or_else(|| Draft::new(slot, &saved));
        change(&mut draft.block, &saved);
        self.draft = Some(draft).filter(|d| !d.is_empty());
        self.save = SaveState::Idle;
        cx.notify();
    }

    /// Changes a button's function, keeping its turbo.
    pub fn set_key_function(&mut self, key: u8, to: Option<u8>, cx: &mut Context<Self>) {
        self.open_select = None;
        self.edit_key(key, cx, |_, turbo| (to, turbo));
    }

    /// Turns a button's turbo on or off, or adjusts it, keeping the function.
    pub fn set_key_turbo(&mut self, key: u8, turbo: Option<Turbo>, cx: &mut Context<Self>) {
        self.edit_key(key, cx, |to, _| (to, turbo));
    }

    fn edit_key(&mut self, key: u8, cx: &mut Context<Self>, change: impl FnOnce(Option<u8>, Option<Turbo>) -> (Option<u8>, Option<Turbo>)) {
        let Some(now) = self.shown_block().map(|b| editor::mapping(b, key)) else { return };
        // Changing the function of a button with a macro would leave the macro orphaned in the
        // profile; the macro editor takes care of that.
        let (to, turbo) = change(editor::target(key, now), Turbo::of(now));
        self.edit(cx, |draft, saved| editor::set_function(draft, saved, key, to, turbo));
    }

    /// Opens a text field in place of the value. What is confirmed goes into the draft.
    pub fn start_editing(&mut self, target: EditTarget, window: &mut Window, cx: &mut Context<Self>) {
        let Some((text, max)) = self.text_to_edit(target) else { return };
        let theme = self.theme(window);
        let field = cx.new(|cx| TextField::new(&text, max, theme, window, cx));
        let events = cx.subscribe_in(&field, window, move |this, _, event, window, cx| {
            this.editing = None;
            window.focus(&this.focus, cx);
            if let TextFieldEvent::Confirm(text) = event {
                this.finish_editing(target, text, cx);
            }
            cx.notify();
        });
        self.editing = Some(InlineEdit { target, field, _events: events });
        cx.notify();
    }

    /// A field's current text and maximum size; `None` = it can't be edited now.
    fn text_to_edit(&self, target: EditTarget) -> Option<(String, usize)> {
        if let EditTarget::Color(lamp) = target {
            let color = self.picked_color(lamp).filter(|_| self.can_edit_lamp(lamp))?;
            return Some((color::to_hex(color), 7));
        }
        let block = self.shown_block().filter(|_| self.can_edit())?;
        let press = |i: usize| self.presses().get(i).copied();
        Some(match target {
            EditTarget::ProfileName => (editor::name(block), NAME_UNITS),
            EditTarget::PressStart(i) => (press(i).map_or(0, |p| p.start_ms).to_string(), 5),
            EditTarget::PressHold(i) => (press(i).map_or(0, |p| p.hold_ms).to_string(), 5),
            EditTarget::Color(_) => unreachable!("handled above"),
        })
    }

    fn finish_editing(&mut self, target: EditTarget, text: &str, cx: &mut Context<Self>) {
        let ms = || text.parse::<u32>().ok();
        match target {
            EditTarget::ProfileName => self.edit(cx, |draft, saved| editor::set_name(draft, saved, text)),
            EditTarget::Color(lamp) => self.set_color_text(lamp, text, cx),
            EditTarget::PressStart(i) => {
                if let Some(ms) = ms() {
                    self.edit_press(i, cx, |p| p.start_ms = ms.min(MAX_MS));
                }
            }
            EditTarget::PressHold(i) => {
                if let Some(ms) = ms() {
                    self.edit_press(i, cx, |p| p.hold_ms = ms.clamp(10, MAX_MS));
                }
            }
        }
    }

    // ---- The chosen button's macro ----

    pub fn selected_macro(&self) -> Option<Macro> {
        editor::macro_of(self.shown_block()?, self.selected_key)
    }

    /// The presses on the page: the ones being recorded or the draft's.
    pub fn presses(&self) -> Vec<Press> {
        match &self.capture {
            Some(c) => c.live.lock().unwrap_or_else(|p| p.into_inner()).1.clone(),
            None => self.selected_macro().map(|m| macros::to_presses(&m.steps)).unwrap_or_default(),
        }
    }

    /// Changes the chosen button's function to a macro (the saved one, if it already had one).
    pub fn use_macro(&mut self, cx: &mut Context<Self>) {
        self.open_select = None;
        let key = self.selected_key;
        let new = Macro { key, activation: activation::ONCE, steps: Vec::new(), interval_ms: Some(DEFAULT_INTERVAL_MS) };
        self.edit(cx, |draft, saved| {
            let m = editor::macro_of(draft, key).or_else(|| editor::macro_of(saved, key)).unwrap_or(new);
            editor::set_macro(draft, saved, key, Some(m));
        });
    }

    pub fn edit_macro(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Macro)) {
        let Some(mut m) = self.selected_macro() else { return };
        change(&mut m);
        // If it doesn't fit (65 s, room in the profile), the draft stays as it was.
        self.edit(cx, |draft, saved| {
            let key = m.key;
            editor::set_macro(draft, saved, key, Some(m));
        });
    }

    fn edit_presses(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Vec<Press>)) {
        let mut presses = self.presses();
        change(&mut presses);
        self.edit_macro(cx, |m| m.steps = macros::to_steps(&presses));
    }

    fn edit_press(&mut self, index: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut Press)) {
        let mut changed = None;
        self.edit_presses(cx, |all| {
            if let Some(press) = all.get_mut(index) {
                change(press);
                changed = Some(*press);
            }
        });
        // Changing the start may change the order: the selection follows the press.
        if let Some(at) = self.presses().iter().position(|p| Some(*p) == changed) {
            self.selected_press = at;
        }
    }

    /// Chooses a press of the macro, to change its button and times.
    pub fn select_press(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected_press = index;
        self.editing = None;
        self.open_select = None;
        cx.notify();
    }

    pub fn remove_press(&mut self, index: usize, cx: &mut Context<Self>) {
        self.edit_presses(cx, |all| {
            if index < all.len() {
                all.remove(index);
            }
        });
    }

    /// Changes the button or stick direction of a press, keeping the times.
    pub fn set_press_input(&mut self, index: usize, key: u8, stick: u8, cx: &mut Context<Self>) {
        self.open_select = None;
        self.edit_press(index, cx, |p| (p.key, p.stick) = (key, stick));
    }

    /// Is there room for one more press in the chosen button's macro?
    pub fn can_add_press(&self) -> bool {
        let room = self.shown_block().map_or(0, |b| editor::room_for_presses(b, self.selected_key));
        self.can_edit() && self.presses().len() < room
    }

    /// Adds a press at the end of the macro, without recording; the page lets you change button and times.
    pub fn add_press(&mut self, cx: &mut Context<Self>) {
        if self.can_add_press() {
            self.edit_presses(cx, |all| all.push(editor::next_press(all)));
            self.selected_press = self.presses().len().saturating_sub(1);
            self.editing = None;
        }
    }

    pub fn can_capture(&self) -> bool {
        self.section == Section::Buttons && self.can_talk() && self.can_edit() && self.selected_macro().is_some()
    }

    /// Starts or ends the recording (button or Ctrl+R).
    pub fn toggle_capture(&mut self, cx: &mut Context<Self>) {
        if self.capture.is_some() {
            self.stop_capture();
        } else if self.can_capture() {
            self.start_capture(cx);
        }
    }

    /// The recording ends by itself right after and hands over the result.
    pub fn stop_capture(&mut self) {
        if let Some(c) = &self.capture {
            c.stop.store(true, Ordering::Relaxed);
        }
    }

    fn start_capture(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.shown_block() else { return };
        let key = self.selected_key;
        let room = editor::room_for_presses(block, key);
        let (stop, live) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Default::default())));
        let ticker = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        });
        self.capture = Some(Capture { stop: stop.clone(), live: live.clone(), _ticker: ticker });
        self.editing = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::capture_macro(room, &stop, &live) }).await;
            let _ = this.update(cx, |this, cx| {
                this.capture = None;
                this.selected_press = 0;
                match result {
                    // Nothing was pressed: the macro from before stays.
                    Ok(presses) if presses.is_empty() => {}
                    Ok(presses) => this.edit_macro(cx, |m| m.steps = macros::to_steps(&presses)),
                    Err(e) => this.link = Link::Offline(Problem::from_error(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Discards the draft. If a save ended uncertain, the controller may have
    /// part of it: in that case, discarding saves the profile back as it was.
    pub fn discard(&mut self, cx: &mut Context<Self>) {
        if self.save == SaveState::Saving {
            return;
        }
        if self.draft.as_ref().is_some_and(Draft::is_uncertain) {
            self.send_draft(Goal::Undo, cx);
            return;
        }
        self.draft = None;
        self.save = SaveState::Idle;
        cx.notify();
    }

    /// Saves the draft to the controller (button or Ctrl+S).
    pub fn save_to_controller(&mut self, cx: &mut Context<Self>) {
        self.send_draft(Goal::Save, cx);
    }

    fn send_draft(&mut self, goal: Goal, cx: &mut Context<Self>) {
        if self.save_blocker().is_some() {
            return;
        }
        let (Some(draft), Some(snapshot)) = (self.draft.clone(), self.snapshot.as_ref()) else { return };
        let slot = draft.slot;
        let version = snapshot.slots.versions[slot as usize];
        let target = if goal == Goal::Save { draft.block.clone() } else { draft.base.clone() };
        let sent = target.clone();
        let ds = self.ds_session();
        self.save = SaveState::Saving;
        self.open_select = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { device::save_profile(slot, version, &draft.base, &draft.attempts, &target, ds.as_ref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(saved) => {
                        if let Some(snapshot) = this.snapshot.as_mut() {
                            snapshot.profiles[slot as usize] = fd_proto::profile::parse(slot, &saved.block).ok();
                            snapshot.slots = saved.slots;
                            this.names.remember(snapshot);
                        }
                        this.draft = None;
                        this.done(if goal == Goal::Save { Outcome::Saved } else { Outcome::Restored }, cx);
                    }
                    Err(e) => this.save_failed(goal, sent, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_failed(&mut self, goal: Goal, sent: Vec<u8>, e: fd_control::SaveFailure, cx: &mut Context<Self>) {
        let Some(draft) = self.draft.as_mut() else { return };
        self.save = SaveState::Failed(e.kind, Problem::from_save(&e.cause));
        match e.kind {
            FailureKind::Unchanged => draft.attempts.clear(),
            FailureKind::Uncertain => {
                if !draft.attempts.contains(&sent) {
                    draft.attempts.push(sent);
                }
            }
            FailureKind::Conflict => {
                draft.attempts.clear();
                if goal == Goal::Undo {
                    self.draft = None;
                    self.done(Outcome::ShowingCurrent, cx);
                }
                self.start_reading(cx);
            }
        }
    }

    /// Shows the result on the status bar for 3 s.
    fn done(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        self.save = SaveState::Done(outcome);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |this, cx| {
                if this.save == SaveState::Done(outcome) {
                    this.save = SaveState::Idle;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// After reading the controller again: puts the draft on top of what was read.
    pub fn rebase_draft(&mut self) {
        let (Some(snapshot), Some(mut draft)) = (self.snapshot.as_ref(), self.draft.take()) else { return };
        if let Some(profile) = snapshot.active_profile().filter(|p| p.slot == draft.slot) {
            draft.rebase(&profile.raw);
        }
        self.draft = Some(draft).filter(|d| !d.is_empty());
    }

    pub fn toggle_select(&mut self, select: Select, cx: &mut Context<Self>) {
        let closing = self.open_select == Some(select) || self.dismissed_select.take() == Some(select);
        self.open_select = if closing { None } else { Some(select) };
        cx.notify();
    }

    pub fn close_select(&mut self, cx: &mut Context<Self>) {
        if self.open_select.take().is_some() {
            cx.notify();
        }
    }

    /// A click outside the list closes it.
    pub fn dismiss_select(&mut self, cx: &mut Context<Self>) {
        self.dismissed_select = self.open_select;
        self.close_select(cx);
    }

    /// Chooses a button in the drawing.
    pub fn select_key(&mut self, key: u8, cx: &mut Context<Self>) {
        self.selected_key = key;
        self.selected_press = 0;
        self.editing = None;
        self.open_select = None;
        cx.notify();
    }

    /// Why the profile can't be switched now (`None` = it can).
    pub fn switch_blocker(&self) -> Option<String> {
        if let Some(slot) = self.draft_elsewhere() {
            Some((tr().switch_pending_in)(slot + 1))
        } else if self.draft.is_some() {
            Some(tr().switch_save_first.into())
        } else if self.is_offline() {
            Some(tr().switch_offline.into())
        } else if self.ds.is_changing() {
            Some(tr().switch_ds_mode.into())
        } else {
            None
        }
    }

    /// With pending changes, the only switch allowed is back to their profile.
    pub fn can_switch_to(&self, slot: u8) -> bool {
        self.can_change() && self.active_slot().is_some_and(|a| a != slot) && self.draft.as_ref().is_none_or(|d| d.slot == slot)
    }

    /// Activates profile `slot` on the controller and reads its block. The light and the buttons change right away:
    /// the controller only lets the active profile be saved, so editing a profile means using it.
    pub fn switch_profile(&mut self, slot: u8, cx: &mut Context<Self>) {
        if !self.can_switch_to(slot) {
            return;
        }
        self.switching = Some(slot);
        let ds = self.ds_session();
        self.open_select = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { device::activate_and_read(slot, ds.as_ref()) }).await;
            let _ = this.update(cx, |this, cx| {
                this.switching = None;
                match result {
                    Ok((slots, profile)) => {
                        if let Some(snapshot) = this.snapshot.as_mut() {
                            snapshot.slots = slots;
                            snapshot.profiles[slot as usize] = profile;
                            this.names.remember(snapshot);
                        }
                        this.rebase_draft();
                    }
                    Err(e) => this.link = Link::Offline(Problem::from_error(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
