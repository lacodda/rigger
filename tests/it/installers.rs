//! The installers themselves, on a machine made up for them.

use std::path::Path;
use std::process::Command;

use crate::common::put_program;

/// A rigger that is here already, such as the one the window carries, is put
/// in place with nobody asked for a release.
#[test]
fn a_program_at_hand_is_put_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let name = if cfg!(windows) { "rigger.exe" } else { "rigger" };
    let carried = dir.path().join(name);
    put_program(Path::new(env!("CARGO_BIN_EXE_rigger")), &carried);
    let place = dir.path().join("place");
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools");
    let mut install = if cfg!(windows) {
        let mut install = Command::new("powershell");
        install
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(tools.join("install.ps1"));
        install.env_remove("PSModulePath");
        install
    } else {
        let mut install = Command::new("sh");
        install.arg(tools.join("install.sh"));
        install
    };
    let out = install
        .env("RIGGER_FROM", &carried)
        .env("RIGGER_INSTALL_DIR", &place)
        .env("RIGGER_NO_PATH", "1")
        .env("RIGGER_RELEASES", "http://127.0.0.1:9/nobody-is-asked")
        .env_remove("RIGGER_VERSION")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let said = Command::new(place.join(name)).arg("--version").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), concat!("rigger ", env!("CARGO_PKG_VERSION")));
    assert!(carried.is_file(), "the one carried stays where it is");
}
