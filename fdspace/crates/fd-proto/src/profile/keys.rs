//! The controller's buttons and what each one is mapped to in the profile.
//!
//! A table of 32 entries × 3 bytes `[target, activation, frequency]`
//! (docs/12-profile-format.md):
//! - frequency > 0 → **turbo** (target = output button, activation = hold/toggle);
//! - target 32 → **macro**; 254 → keyboard/mouse or special mapping;
//! - target 255 (or > 32) → the button itself (not remapped);
//! - otherwise → remapped to the button `target`.

/// A button's name from its number in the protocol.
pub fn key_name(id: u8) -> &'static str {
    match id {
        0 => "Up",
        1 => "Right",
        2 => "Down",
        3 => "Left",
        4 => "A",
        5 => "B",
        6 => "Select",
        7 => "X",
        8 => "Y",
        9 => "Start",
        10 => "LB",
        11 => "RB",
        12 => "LT",
        13 => "RT",
        14 => "L3",
        15 => "R3",
        16 => "C",
        17 => "Z",
        18 => "M1",
        19 => "M2",
        20 => "M3",
        21 => "M4",
        22 => "M5",
        23 => "M6",
        24 => "Fn",
        25 => "Turbo",
        27 => "Home",
        28 => "Back",
        32 => "Macro",
        33 => "LT (digital)",
        34 => "RT (digital)",
        160 => "Stick: center",
        161 => "Stick: up",
        162 => "Stick: up-right",
        163 => "Stick: right",
        164 => "Stick: down-right",
        165 => "Stick: down",
        166 => "Stick: down-left",
        167 => "Stick: left",
        168 => "Stick: up-left",
        240 => "Left stick",
        241 => "Right stick",
        242 => "Wheel",
        254 => "Keyboard/mouse",
        255 => "None",
        _ => "?",
    }
}

/// What a button does in the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyMapping {
    /// What it always did (not remapped).
    Same,
    /// Becomes another of the controller's buttons.
    Key(u8),
    /// Turbo: repeats `output` at `frequency`; `activation` 1 = hold, 2 = press to toggle.
    Turbo { output: u8, activation: u8, frequency: u8 },
    /// Fires a macro.
    Macro,
    /// Keyboard/mouse key or special mapping (details outside this table).
    KeyboardOrSpecial,
}

/// Interprets entry `index` of the button table.
pub fn parse_key(index: u8, entry: [u8; 3]) -> KeyMapping {
    let [target, activation, frequency] = entry;
    if target == 32 {
        KeyMapping::Macro
    } else if frequency > 0 && frequency != 0xFF {
        KeyMapping::Turbo { output: target, activation, frequency }
    } else if target == 254 {
        KeyMapping::KeyboardOrSpecial
    } else if target > 32 || target == index {
        KeyMapping::Same
    } else {
        KeyMapping::Key(target)
    }
}

/// What a mapping does, in a few words ("RB", "turbo A (8)", "macro"), or `None` if the
/// button does its own job.
pub fn describe(m: KeyMapping) -> Option<String> {
    match m {
        KeyMapping::Same => None,
        KeyMapping::Key(to) => Some(key_name(to).to_string()),
        KeyMapping::Turbo { output, frequency, .. } => Some(format!("turbo {} ({frequency})", key_name(output))),
        KeyMapping::Macro => Some("macro".into()),
        KeyMapping::KeyboardOrSpecial => Some("keyboard/special".into()),
    }
}

/// Which of the `buttons` are remapped in this profile: "M1 → RB".
pub fn remapped(keys: &[KeyMapping], buttons: &[u8]) -> Vec<String> {
    buttons
        .iter()
        .filter_map(|&k| {
            let what = describe(*keys.get(k as usize)?)?;
            Some(format!("{} → {what}", key_name(k)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remapped_lists_only_changed_keys() {
        let mut keys = vec![KeyMapping::Same; 32];
        keys[18] = KeyMapping::Key(11);
        keys[19] = KeyMapping::Key(10);
        assert_eq!(remapped(&keys, &[0, 18, 19]), vec!["M1 → RB", "M2 → LB"]);
    }

    #[test]
    fn mapping_kinds() {
        assert_eq!(parse_key(4, [0xFF, 0, 0]), KeyMapping::Same);
        assert_eq!(parse_key(4, [4, 0, 0]), KeyMapping::Same);
        assert_eq!(parse_key(18, [4, 0, 0]), KeyMapping::Key(4));
        assert_eq!(parse_key(4, [32, 0, 0]), KeyMapping::Macro);
        assert_eq!(parse_key(4, [4, 1, 12]), KeyMapping::Turbo { output: 4, activation: 1, frequency: 12 });
        assert_eq!(parse_key(4, [254, 0, 0]), KeyMapping::KeyboardOrSpecial);
        assert_eq!(key_name(22), "M5");
    }
}
