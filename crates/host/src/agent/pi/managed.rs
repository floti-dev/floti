//! What the installer at pi.dev leaves on Windows: a `pi.cmd` that picks the
//! release to run each time it is started.
//!
//! The install is a folder of its own, `install` in Pi's folder:
//! `managed-install.json` says what it is and which `pi.cmd` starts it,
//! `current-version` names the release in use, and each is under
//! `releases/<version>`. `pi update` adds a release and changes
//! `current-version`, and leaves `pi.cmd` as it is. Floti runs that release's
//! script with Node itself, on the installer's own Node where it has one, so
//! no argument passes through `cmd.exe`. The variable the `pi.cmd` sets
//! ([`ROOT_ENV`]) is set too, as `pi update` goes by it.
//!
//! On macOS and Linux the installer leaves a script that runs as it is.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::platform::launcher::batch;

/// Names the install to the Pi it runs.
pub const ROOT_ENV: &str = "PI_MANAGED_INSTALL_ROOT";

/// The folder of an install in Pi's own.
pub const FOLDER: &str = "install";

/// What says that a folder is one, and which file starts it.
const MARKER: &str = "managed-install.json";

/// The program of a release, under its folder.
const SCRIPT: &str = "node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js";

/// The most read of either file.
const AT_MOST: u64 = 64 * 1024;

/// An install, at the release it runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Managed {
    pub root: PathBuf,
    /// The release's script.
    pub script: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Marker {
    kind: String,
    schema_version: u64,
    layout: String,
    entrypoint: Entrypoint,
}

#[derive(Deserialize)]
struct Entrypoint {
    path: PathBuf,
}

impl Managed {
    /// The install among `roots` that the batch file `executable` starts, or
    /// `None` where it starts none that can be read.
    pub fn started_by(executable: &Path, roots: &[PathBuf]) -> Option<Self> {
        if !batch::is_batch_file(executable) {
            return None;
        }
        roots.iter().find_map(|root| {
            let marker: Marker = serde_json::from_str(&read(&root.join(MARKER))?).ok()?;
            let known = marker.kind == "pi-managed-install"
                && marker.schema_version == 1
                && marker.layout == "releases-v1";
            if !known || !is_same(&marker.entrypoint.path, executable) {
                return None;
            }
            let version = read(&root.join("current-version"))?;
            let version = version.trim();
            let script = root
                .join("releases")
                .join(is_version(version).then_some(version)?)
                .join(SCRIPT);
            script.is_file().then(|| Self {
                root: root.clone(),
                script,
            })
        })
    }
}

fn read(file: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(AT_MOST)
        .read_to_string(&mut text)
        .ok()?;
    Some(text.trim_start_matches('\u{feff}').to_owned())
}

/// Whether `text` is a version, and so the name of one folder.
fn is_version(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

fn is_same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{FakePi, TestDirs};

    #[test]
    fn the_release_in_use_is_run_and_the_next_one_once_pi_updated() {
        let dirs = TestDirs::new();
        let (fake, root) = FakePi::install_managed(&dirs);
        let runs = |executable: &Path| {
            Managed::started_by(executable, &[dirs.folder("elsewhere"), root.clone()])
                .map(|found| found.script)
        };
        let of = |version: &str| root.join("releases").join(version).join(SCRIPT);
        assert_eq!(runs(fake.program()), Some(of("1.12.0")));

        let next = of("1.12.1");
        std::fs::create_dir_all(next.parent().unwrap()).unwrap();
        std::fs::write(&next, "").unwrap();
        std::fs::write(root.join("current-version"), "1.12.1\r\n").unwrap();
        assert_eq!(runs(fake.program()), Some(next));

        // A `pi.cmd` that is somebody else's, and a version that is no folder's name.
        let other = dirs.folder("mine").join("pi.cmd");
        std::fs::write(&other, "").unwrap();
        assert_eq!(runs(&other), None);
        for version in ["../1.12.1", "", "1.12.2"] {
            std::fs::write(root.join("current-version"), version).unwrap();
            assert_eq!(runs(fake.program()), None, "{version}");
        }
    }
}
