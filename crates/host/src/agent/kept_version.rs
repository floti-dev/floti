//! What an agent's executable says its version is, kept for the executable
//! and the file it runs, one record per backend.
//!
//! Agents update themselves in place (Claude Code's own updater, `npm i -g
//! @openai/codex`), keeping the executable's path. So a version is kept for
//! the executable's [`FileIdentity`] as well as its path: while the file is
//! unchanged the kept answer stands and nothing is run, and once it changes
//! the version is asked again. Whatever asks the executable its version (a
//! launch, setup, doctor) records what it heard here, so a launch's warning,
//! setup and doctor follow an update or a downgrade together without a host
//! restart. A question that went unanswered is not kept.

use std::ffi::{OsStr, OsString};
use std::sync::{Mutex, PoisonError};

use crate::platform::launcher::FileIdentity;

/// What one executable said, while it runs the file it ran then.
#[derive(Debug, Clone)]
struct Said {
    executable: OsString,
    identity: FileIdentity,
    version: String,
}

/// The version the executable asked last reported, for the file it ran.
#[derive(Debug, Default)]
pub struct KeptVersion {
    said: Mutex<Option<Said>>,
}

impl KeptVersion {
    pub fn new() -> Self {
        Self::default()
    }

    /// What `executable` said while it runs the file `identity` names;
    /// `None` when nothing is kept for that file, or there is no identity to
    /// tell a change by.
    pub fn kept(&self, executable: &OsStr, identity: Option<&FileIdentity>) -> Option<String> {
        let identity = identity?;
        let said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        said.as_ref()
            .filter(|said| said.executable == executable && said.identity == *identity)
            .map(|said| said.version.clone())
    }

    /// Keeps `version` (trimmed) as what `executable` says while it runs the
    /// file `identity` names. With no identity nothing is kept, and the
    /// version is asked every time.
    pub fn record(&self, executable: &OsStr, identity: Option<FileIdentity>, version: &str) {
        *self.said.lock().unwrap_or_else(PoisonError::into_inner) = identity.map(|identity| Said {
            executable: executable.to_owned(),
            identity,
            version: version.trim().to_owned(),
        });
    }

    /// The version kept for `executable` running the file `identity` names,
    /// else what `ask` answers now, kept when it answers.
    pub fn get_or_ask(
        &self,
        executable: &OsStr,
        identity: Option<FileIdentity>,
        ask: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        if let Some(kept) = self.kept(executable, identity.as_ref()) {
            return Some(kept);
        }
        let said = ask()?;
        let said = said.trim();
        if said.is_empty() {
            return None;
        }
        self.record(executable, identity, said);
        Some(said.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_kept_for_its_executables_file_and_asked_again_once_it_changes() {
        let dirs = crate::testkit::TestDirs::new();
        let program = dirs.folder("bin").join("agent");
        std::fs::write(&program, "1").unwrap();
        let exe = program.as_os_str();
        let kept = KeptVersion::new();
        let identity = || FileIdentity::of(&program);

        assert_eq!(
            kept.get_or_ask(exe, identity(), || Some("1.0.0\n".into())),
            Some("1.0.0".into())
        );
        assert_eq!(
            kept.get_or_ask(exe, identity(), || panic!("asked with the file unchanged")),
            Some("1.0.0".into())
        );
        assert_eq!(kept.kept(OsStr::new("another"), identity().as_ref()), None);

        std::fs::write(&program, "1.1, rewritten in place").unwrap();
        assert_eq!(
            kept.get_or_ask(exe, identity(), || Some("1.1.0".into())),
            Some("1.1.0".into())
        );

        // Not answered: nothing kept, asked again next time.
        std::fs::write(&program, "1.2, rewritten again").unwrap();
        assert_eq!(kept.get_or_ask(exe, identity(), || None), None);
        assert_eq!(
            kept.get_or_ask(exe, identity(), || Some("1.2.0".into())),
            Some("1.2.0".into())
        );

        // No identity to tell a change by: asked every time.
        let mut asked = 0;
        for _ in 0..2 {
            kept.get_or_ask(exe, None, || {
                asked += 1;
                Some("1.2.0".into())
            });
        }
        assert_eq!(asked, 2);
    }
}
