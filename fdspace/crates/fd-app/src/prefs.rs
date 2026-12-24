//! The app's preferences: language and theme, in `%LOCALAPPDATA%\FlyPad\config.txt` (`key=value`).
//! DualSense Mode is **not** remembered, on purpose: it only turns on when the person says so.

use crate::i18n::Lang;
use crate::theme::ThemeMode;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Prefs {
    pub lang: Lang,
    pub theme: ThemeMode,
}

const THEMES: [(ThemeMode, &str); 3] = [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light"), (ThemeMode::System, "system")];

impl Prefs {
    /// A missing or unknown value stays at the default.
    fn parse(text: &str) -> Prefs {
        let mut prefs = Prefs::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "language" => prefs.lang = Lang::ALL.into_iter().find(|l| l.code() == value).unwrap_or_default(),
                "theme" => prefs.theme = THEMES.iter().find(|(_, name)| *name == value).map(|(mode, _)| *mode).unwrap_or_default(),
                _ => {}
            }
        }
        prefs
    }

    fn to_text(self) -> String {
        let theme = THEMES.iter().find(|(mode, _)| *mode == self.theme).map_or("dark", |(_, name)| name);
        format!("language={}\ntheme={theme}\n", self.lang.code())
    }

    pub fn load() -> Prefs {
        path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Prefs::default, |text| Prefs::parse(&text))
    }

    /// If it can't be stored, the choice only lasts until the app is closed.
    pub fn save(self) {
        let Some(path) = path() else { return };
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, self.to_text()));
        if let Err(e) = written {
            eprintln!("[preferences] could not write {}: {e}", path.display());
        }
    }
}

fn path() -> Option<PathBuf> {
    Some(fd_control::data_dir()?.join("config.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_bad_values() {
        for lang in Lang::ALL {
            for (theme, _) in THEMES {
                let p = Prefs { lang, theme };
                assert_eq!(Prefs::parse(&p.to_text()), p);
            }
        }
        assert_eq!(Prefs::parse("language=xx\nlixo\ntheme=\nds_mode=on"), Prefs::default());
        assert_eq!(Prefs::default().lang, Lang::En);
    }
}
