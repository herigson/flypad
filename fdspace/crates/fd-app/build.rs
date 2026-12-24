//! Puts the icon, the name and the version in flypad.exe.

use std::env::var;

fn main() {
    println!("cargo:rerun-if-changed=flypad.rc");
    println!("cargo:rerun-if-changed=assets/flypad.ico");
    let [major, minor, patch] = ["MAJOR", "MINOR", "PATCH"].map(|part| var(format!("CARGO_PKG_VERSION_{part}")).unwrap());
    let version = [
        format!("VERSION_NUMBERS={major},{minor},{patch},0"),
        format!("VERSION_TEXT=\"{major}.{minor}.{patch}\""),
    ];
    embed_resource::compile_for("flypad.rc", ["flypad"], version).manifest_required().unwrap();
}
