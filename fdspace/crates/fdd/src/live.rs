//! Live settings typed in `fdd`'s terminal while it runs.
//!
//! Commands (one per line, then Enter):
//! - `h 0.8`  haptics strength in the vibration (0 = off);
//! - `c 60`   strength of the shot's kick, 0-255 (0 = off);
//! - `cm 100` how long the kick lasts, in ms;
//! - `?`      shows the current values.
//!
//! The values live in the engine's [`Tuning`] (`fd-dsmode`); this only interprets the text.
//! [`apply`] is pure logic.

use fd_dsmode::Tuning;
use std::io::BufRead;
use std::sync::Arc;

/// Interprets a typed line and applies it. Returns the message to show.
pub fn apply(tuning: &Tuning, line: &str) -> Result<String, String> {
    let mut words = line.split_whitespace();
    let Some(cmd) = words.next() else { return Ok(String::new()) };
    let value = words.next();
    match (cmd, value) {
        ("?", _) => {}
        ("h", Some(v)) => {
            let gain: f32 = v.replace(',', ".").parse().map_err(|_| format!("'{v}' is not a number"))?;
            tuning.set_haptics_gain(gain)?;
        }
        ("c", Some(v)) => {
            let level: u8 = v.parse().map_err(|_| "the kick goes from 0 to 255".to_string())?;
            tuning.set_kick_level(level);
        }
        ("cm", Some(v)) => {
            let ms: u32 = v.parse().map_err(|_| format!("'{v}' is not a number"))?;
            tuning.set_kick_ms(ms)?;
        }
        _ => return Err("commands: h <haptics strength>, c <kick strength>, cm <kick ms>, ?".into()),
    }
    Ok(tuning.summary())
}

/// Reads commands from the terminal on its own thread until the program ends.
pub fn spawn_console(tuning: Arc<Tuning>) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            match apply(&tuning, &line) {
                Ok(msg) if !msg.is_empty() => println!("[live] {msg}"),
                Ok(_) => {}
                Err(e) => println!("[live] {e}"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_change_values() {
        let t = Tuning::new(0.5, 0, 80);
        assert!(t.kick().is_none());
        apply(&t, "h 0,8").unwrap();
        assert_eq!(t.haptics_gain(), 0.8);
        apply(&t, "c 60").unwrap();
        apply(&t, "cm 120").unwrap();
        let k = t.kick().unwrap();
        assert_eq!((k.level, k.duration.as_millis()), (60, 120));
        apply(&t, "c 0").unwrap();
        assert!(t.kick().is_none());
    }

    #[test]
    fn bad_input_keeps_values() {
        let t = Tuning::new(0.5, 40, 80);
        assert!(apply(&t, "h abc").is_err());
        assert!(apply(&t, "h 9").is_err());
        assert!(apply(&t, "c 300").is_err());
        assert!(apply(&t, "xyz").is_err());
        assert_eq!(t.haptics_gain(), 0.5);
        assert_eq!(t.kick().unwrap().level, 40);
    }
}
