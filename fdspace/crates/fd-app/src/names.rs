//! The names of the 4 profiles, without having to read all 4.
//!
//! Reading a profile activates it on the controller: the light and the buttons change. But each one's **version**
//! comes without switching anything, and changes with every save. So the app stores each name with the version it
//! had when read, in `%LOCALAPPDATA%\FlyPad\nomes.txt`; while the version is the same, the name holds.

use crate::device::DeviceSnapshot;
use fd_proto::profile::{Slots, SLOTS};
use std::path::PathBuf;

/// A profile that was never saved: it still has its factory name.
const NEVER_SAVED: u16 = 0xFFFF;

/// Version and name last read, one per profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names([Option<(u16, String)>; SLOTS]);

impl Names {
    /// One line per profile: `number version name`. Whatever can't be understood is ignored.
    fn parse(text: &str) -> Names {
        let mut names = Names::default();
        for line in text.lines() {
            let mut parts = line.splitn(3, ' ');
            let slot = parts.next().and_then(|v| v.parse::<usize>().ok()).and_then(|n| n.checked_sub(1));
            let version = parts.next().and_then(|v| u16::from_str_radix(v, 16).ok());
            if let (Some(entry), Some(version)) = (slot.and_then(|s| names.0.get_mut(s)), version) {
                *entry = Some((version, parts.next().unwrap_or("").to_string()));
            }
        }
        names
    }

    fn to_text(&self) -> String {
        let known = self.0.iter().enumerate().filter_map(|(slot, entry)| entry.as_ref().map(|(version, name)| (slot + 1, version, name)));
        known.map(|(slot, version, name)| format!("{slot} {version:04X} {name}\n")).collect()
    }

    pub fn load() -> Names {
        path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Names::default, |text| Names::parse(&text))
    }

    /// Stores the names of the profiles that were read.
    pub fn remember(&mut self, snapshot: &DeviceSnapshot) {
        let before = self.clone();
        for (slot, profile) in snapshot.profiles.iter().enumerate() {
            if let Some(profile) = profile {
                self.0[slot] = Some((snapshot.slots.versions[slot], profile.name.clone()));
            }
        }
        if *self != before {
            self.save();
        }
    }

    /// The name saved in profile `slot`; `None` = it has to be read (another app or PC saved it).
    pub fn get(&self, slot: u8, slots: &Slots) -> Option<&str> {
        let version = slots.versions[slot as usize];
        match &self.0[slot as usize] {
            Some((known, name)) if *known == version => Some(name),
            _ if version == NEVER_SAVED => Some(""),
            _ => None,
        }
    }

    fn save(&self) {
        let Some(path) = path() else { return };
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, self.to_text()));
        if let Err(e) = written {
            eprintln!("[names] could not write {}: {e}", path.display());
        }
    }
}

fn path() -> Option<PathBuf> {
    Some(fd_control::data_dir()?.join("nomes.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_lasts_while_the_version_does() {
        let names = Names::parse("1 A0BB Meu FPS\n2 1234 \nlixo\n9 0001 x\n3 zz y\n");
        assert_eq!(Names::parse(&names.to_text()), names);
        let slots = |versions| Slots { active: 0, active_ns: 0, versions };
        let now = slots([0xA0BB, 0x1234, NEVER_SAVED, 0x0001]);
        let seen: Vec<_> = (0..4).map(|slot| names.get(slot, &now)).collect();
        // Read; read without a name; factory; saved elsewhere.
        assert_eq!(seen, [Some("Meu FPS"), Some(""), Some(""), None]);
        assert_eq!(names.get(0, &slots([0xA0BC, 0, 0, 0])), None);
    }
}
