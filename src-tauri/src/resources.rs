//! Where the desktop app finds its bundled files.
//!
//! Debug builds read them straight from the repo, so a rebuilt dictionary or
//! an edited sidecar takes effect without re-bundling. Release builds read
//! the copies bundled into the app's resources (tauri.conf.json →
//! bundle.resources).

use std::path::{Path, PathBuf};

pub struct Resources {
    pub cedict: PathBuf,
    pub specialist: PathBuf,
    /// The idiom list the sidecar underlines at import.
    pub idioms: PathBuf,
}

impl Resources {
    pub fn locate(resource_dir: &Path) -> Self {
        if cfg!(debug_assertions) {
            let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
            Self {
                cedict: data.join("cedict/cedict.sqlite"),
                specialist: data.join("specialist/specialist.sqlite"),
                idioms: data.join("specialist/idioms.txt"),
            }
        } else {
            Self {
                cedict: resource_dir.join("cedict.sqlite"),
                specialist: resource_dir.join("specialist.sqlite"),
                idioms: resource_dir.join("idioms.txt"),
            }
        }
    }
}
