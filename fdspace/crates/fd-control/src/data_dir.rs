//! FlyPad's folder for this person: preferences, names and profile backups.

use std::path::{Path, PathBuf};

const NAME: &str = "FlyPad";
/// The app's old name.
const OLD_NAME: &str = "fdspace";

/// `%LOCALAPPDATA%\FlyPad`; `None` if Windows doesn't say where that is.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| inside(Path::new(&base)))
}

/// The folder with the old name gets the new one the first time. If that fails (something open in it), it stays
/// in use where it is: the profile backups can't go missing.
fn inside(base: &Path) -> PathBuf {
    let (new, old) = (base.join(NAME), base.join(OLD_NAME));
    if !new.exists() && old.is_dir() && std::fs::rename(&old, &new).is_err() && !new.exists() {
        return old;
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adopts_the_old_folder_once() {
        let base = std::env::temp_dir().join(format!("flypad-teste-pasta-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        assert_eq!(inside(&base), base.join(NAME), "new installation");

        std::fs::create_dir_all(base.join(OLD_NAME).join("copias")).unwrap();
        std::fs::write(base.join(OLD_NAME).join("copias").join("a.bin"), "x").unwrap();
        assert_eq!(inside(&base), base.join(NAME));
        assert_eq!(std::fs::read(base.join(NAME).join("copias").join("a.bin")).unwrap(), b"x");
        assert!(!base.join(OLD_NAME).exists());

        // An old one that shows up again doesn't take the new one's place.
        std::fs::create_dir_all(base.join(OLD_NAME)).unwrap();
        assert_eq!(inside(&base), base.join(NAME));
        assert!(base.join(NAME).join("copias").join("a.bin").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
