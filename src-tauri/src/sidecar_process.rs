//! Runs the Python NLP sidecar as a child process of the desktop app. The
//! engine talks to it over HTTP (engine/src/sidecar.rs).
//!
//! Debug builds run `sidecar/main.py` straight out of `sidecar/.venv` so
//! sidecar edits take effect without re-freezing. Release builds run the
//! PyInstaller-frozen sidecar (scripts/build-sidecar.sh) bundled in the app's
//! resources, so the user doesn't need Python installed.

use std::path::Path;
use std::process::{Child, Command};
use std::sync::Mutex;

use engine::sidecar::SIDECAR_PORT;

use crate::resources::Resources;

pub struct SidecarProcess(pub Mutex<Option<Child>>);

#[cfg(debug_assertions)]
fn command(_resource_dir: &Path) -> Command {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sidecar");
    let python = if cfg!(windows) {
        dir.join(".venv/Scripts/python.exe")
    } else {
        dir.join(".venv/bin/python")
    };
    let mut cmd = Command::new(python);
    cmd.arg("main.py").current_dir(dir);
    cmd
}

#[cfg(not(debug_assertions))]
fn command(resource_dir: &Path) -> Command {
    let dir = resource_dir.join("sidecar");
    let exe = if cfg!(windows) {
        "midget-mandarin-sidecar.exe"
    } else {
        "midget-mandarin-sidecar"
    };
    let mut cmd = Command::new(dir.join(exe));
    cmd.current_dir(dir);
    cmd
}

pub fn spawn(resource_dir: &Path, resources: &Resources) -> std::io::Result<Child> {
    command(resource_dir)
        .env("MIDGET_MANDARIN_SIDECAR_PORT", SIDECAR_PORT.to_string())
        .env("MIDGET_MANDARIN_EXIT_WITH_PARENT", "1")
        .env("MIDGET_MANDARIN_IDIOMS", &resources.idioms)
        // The splitter re-joins word fragments that form a CC-CEDICT word.
        .env("MIDGET_MANDARIN_CEDICT", &resources.cedict)
        .spawn()
}
