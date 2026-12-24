//! The licenses of FlyPad and of everything inside it, which have to go along with the program.

use std::path::Path;
use std::process::Command;

static TEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/licenses.txt"));

/// Shows them in Notepad, from a file in the app's folder.
pub fn open() {
    let Some(folder) = fd_control::data_dir() else { return };
    let file = folder.join("licenses.txt");
    let notepad = std::env::var_os("SystemRoot").map(|windows| Path::new(&windows).join("System32\\notepad.exe"));
    if std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, TEXT)).is_ok() {
        let _ = Command::new(notepad.unwrap_or_else(|| "notepad.exe".into())).arg(file).spawn();
    }
}
