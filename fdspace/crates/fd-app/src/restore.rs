//! Restoring the active profile: a backup made before a save, or the factory defaults. Only the draft
//! changes: nothing goes to the controller until the person saves, and Discard undoes it.

use crate::app::{AppView, Select};
use crate::editor;
use fd_control::backup;
use fd_proto::profile::{factory, light};
use gpui::Context;
use std::time::SystemTime;

/// How many backups the list shows (the newest ones).
const SHOWN: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Factory,
    /// A backup made this many minutes ago.
    Copy { minutes_ago: u64 },
    /// The first backup, without a date.
    FirstCopy,
}

/// An option in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restorable {
    pub origin: Origin,
    /// How many settings change compared to what is on the page.
    pub differences: usize,
    pub block: Vec<u8>,
}

/// The factory defaults first, then the backups that differ from `shown`.
fn choices(slot: u8, shown: &[u8], copies: Vec<backup::Copy>, now: SystemTime) -> Vec<Restorable> {
    // Another profile format (another firmware) doesn't mix with this one.
    let fits = |block: &[u8]| block.len() == shown.len() && block[..2] == shown[..2];
    let choice = |origin, block: Vec<u8>| {
        let mut result = shown.to_vec();
        editor::restore(&mut result, shown, &block);
        Restorable { origin, differences: editor::differences(shown, &result), block }
    };

    let factory = Some(factory::block(slot)).filter(|b| fits(b)).map(|b| choice(Origin::Factory, b));
    let copies = copies.into_iter().map(|c| backup::Copy { block: light::complete(c.block, shown), ..c }).filter(|c| fits(&c.block)).map(|c| {
        let origin = match c.taken {
            Some(at) => Origin::Copy { minutes_ago: now.duration_since(at).map_or(0, |d| d.as_secs() / 60) },
            None => Origin::FirstCopy,
        };
        choice(origin, c.block)
    });
    factory.into_iter().chain(copies.filter(|c| c.differences > 0).take(SHOWN)).collect()
}

impl AppView {
    /// Opens (or closes) the active profile's menu, with what can be restored.
    pub fn toggle_profile_menu(&mut self, cx: &mut Context<Self>) {
        if let (Some(slot), Some(shown)) = (self.active_slot(), self.shown_block()) {
            let copies = backup::default_dir().map(|dir| backup::list(&dir, slot)).unwrap_or_default();
            self.restorable = choices(slot, shown, copies, SystemTime::now());
        }
        self.toggle_select(Select::Profile, cx);
    }

    /// Puts option `index` of the list in the draft.
    pub fn restore(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_select = None;
        if index < self.restorable.len() {
            let source = self.restorable.swap_remove(index).block;
            self.edit(cx, |draft, saved| editor::restore(draft, saved, &source));
        }
        self.restorable.clear();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_proto::profile::write;
    use std::time::Duration;

    #[test]
    fn lists_what_differs() {
        let shown = factory::block(0);
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
        let copy = |key, taken: Option<u64>| {
            let mut block = shown.clone();
            write::set_key(&mut block, 18, key);
            backup::Copy { taken: taken.map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)), block }
        };
        let mut other_format = copy(Some(4), Some(9_000));
        other_format.block[0] = 2;
        let list = choices(0, &shown, vec![copy(None, Some(9_990)), copy(Some(11), Some(9_700)), other_format, copy(Some(10), None)], now);
        let seen: Vec<_> = list.iter().map(|r| (r.origin.clone(), r.differences)).collect();
        assert_eq!(seen, [(Origin::Factory, 0), (Origin::Copy { minutes_ago: 5 }, 1), (Origin::FirstCopy, 1)]);
    }
}
