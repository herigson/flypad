//! Backups of the profiles: one file per different state (the block with its light), in
//! `%LOCALAPPDATA%\FlyPad\copias`. To go back: "Restore" in the
//! app, or `fdctl restore --file <backup> --save`.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn default_dir() -> Result<PathBuf> {
    Ok(crate::data_dir().context("%LOCALAPPDATA% is not set")?.join("copias"))
}

/// Stores the block of profile `slot` (0-3). If there already is an identical backup, returns that one.
pub fn save(dir: &Path, slot: u8, version: u16, block: &[u8]) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("could not create {}", dir.display()))?;
    let prefix = format!("perfil-{}-", slot + 1);
    for entry in std::fs::read_dir(dir)?.flatten() {
        let same_profile = entry.file_name().to_string_lossy().starts_with(&prefix);
        if same_profile && std::fs::read(entry.path()).is_ok_and(|b| b == block) {
            return Ok(entry.path());
        }
    }
    let millis = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let path = dir.join(format!("{prefix}v{version:04X}-{millis}.bin"));
    std::fs::write(&path, block).with_context(|| format!("could not write {}", path.display()))?;
    Ok(path)
}

/// A stored backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    /// When it was made; `None` = the very first one (`...-original.bin`), with no date in its name.
    pub taken: Option<SystemTime>,
    pub block: Vec<u8>,
}

/// The backups of profile `slot` (0-3), from the newest to the oldest.
pub fn list(dir: &Path, slot: u8) -> Vec<Copy> {
    let prefix = format!("perfil-{}-v", slot + 1);
    let mut out: Vec<Copy> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            // `VERSION-WHEN.bin`
            let (_, when) = name.strip_prefix(&prefix)?.strip_suffix(".bin")?.split_once('-')?;
            Some(Copy { taken: time_in_name(when), block: std::fs::read(entry.path()).ok()? })
        })
        .collect();
    out.sort_by(|a, b| b.taken.cmp(&a.taken));
    out
}

/// Milliseconds since 1970; `fdctl`'s first backups used seconds.
fn time_in_name(text: &str) -> Option<SystemTime> {
    let n: u64 = text.parse().ok()?;
    let since = if n > 100_000_000_000 { Duration::from_millis(n) } else { Duration::from_secs(n) };
    UNIX_EPOCH.checked_add(since)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_copy_per_different_state() {
        let dir = std::env::temp_dir().join(format!("flypad-teste-copias-{}", std::process::id()));
        let first = save(&dir, 0, 0x1234, &[1; 840]).unwrap();
        assert_eq!(save(&dir, 0, 0x9999, &[1; 840]).unwrap(), first);
        assert_ne!(save(&dir, 1, 0x1234, &[1; 840]).unwrap(), first); // another profile
        assert_ne!(save(&dir, 0, 0x1234, &[2; 840]).unwrap(), first); // other contents
        assert_eq!(std::fs::read(&first).unwrap(), vec![1; 840]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lists_newest_first() {
        let dir = std::env::temp_dir().join(format!("flypad-teste-lista-{}", std::process::id()));
        assert!(list(&dir, 0).is_empty(), "no folder, no copies");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, byte) in [("1-v0001-original", 1), ("1-v0002-1797468255", 2), ("1-v0003-1798070674958", 3), ("2-v0001-1798070674958", 4)] {
            std::fs::write(dir.join(format!("perfil-{name}.bin")), [byte]).unwrap();
        }
        std::fs::write(dir.join("perfil-1-anotacoes.txt"), "x").unwrap();
        let seen: Vec<u8> = list(&dir, 0).iter().map(|c| c.block[0]).collect();
        assert_eq!(seen, [3, 2, 1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
