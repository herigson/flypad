//! Puts in flypad.exe its icon, name and version, and two files that each release gets from the workflow:
//!
//! - `FLYPAD_DRIVER_SETUP`: usbip-win2's official installer. Without it, the app says how to get the driver.
//! - `FLYPAD_LICENSES`: the licenses of everything inside (tools/licenses.ps1). Without it, only FlyPad's own.

use std::env::var;
use std::fs;

fn main() {
    let out = var("OUT_DIR").unwrap();
    let given = |name: &str| {
        println!("cargo:rerun-if-env-changed={name}");
        let path = var(name).ok().filter(|path| !path.is_empty())?;
        println!("cargo:rerun-if-changed={path}");
        Some(path)
    };
    let driver = given("FLYPAD_DRIVER_SETUP").map_or("None".into(), |path| format!("Some(include_bytes!({path:?}))"));
    fs::write(format!("{out}/driver.rs"), driver).unwrap();
    let licenses = given("FLYPAD_LICENSES").unwrap_or_else(|| "../../../LICENSE".into());
    fs::copy(licenses, format!("{out}/licenses.txt")).unwrap();

    println!("cargo:rerun-if-changed=flypad.rc");
    println!("cargo:rerun-if-changed=assets/flypad.ico");
    let [major, minor, patch] = ["MAJOR", "MINOR", "PATCH"].map(|part| var(format!("CARGO_PKG_VERSION_{part}")).unwrap());
    let version = [
        format!("VERSION_NUMBERS={major},{minor},{patch},0"),
        format!("VERSION_TEXT=\"{major}.{minor}.{patch}\""),
    ];
    embed_resource::compile_for("flypad.rc", ["flypad"], version).manifest_required().unwrap();
}
