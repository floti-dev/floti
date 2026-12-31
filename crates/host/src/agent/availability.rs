//! Whether an agent backend can run on this host now: one answer that setup,
//! doctor, the launchers' installed list, `agents_available`, a child's start
//! and a person's launch all read, so none of them disagrees with another.
//!
//! It reads only what Floti already reads: the executable the backend runs
//! (the one the user chose where they chose one, else the one the backend
//! finds), and the backend's own sign-in check, which decides from the
//! agent's status command or from an artefact existing and never opens a
//! credential, asked only once its own first-run setup is known to be
//! finished. It is read when asked and never kept, so an agent installed or
//! signed in after the host started is seen on the next read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use floti_protocol::channels::workspace::ExecutableSource;
use floti_protocol::{BackendId, Knowable};

use super::{AgentBackend, SignIn, TooOld};

/// Whether a backend can run here now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// Its executable is there and it is signed in, or it has nothing to
    /// sign in to.
    Ready,
    /// Its executable is there and its own check says nobody is signed in.
    SignedOut,
    /// Its executable is there and its own first-run setup is not finished,
    /// so it would stop on a screen of its own
    /// ([`AgentBackend::unfinished_setup`]).
    NotSetUp,
    /// Its executable is there and older than any Floti can run
    /// ([`AgentBackend::too_old`]).
    TooOld,
    /// Its executable is not there: the one the user chose has gone, or the
    /// backend finds none.
    Missing,
    /// Its executable is there and whether it is signed in could not be
    /// told.
    Unknown,
}

impl Availability {
    /// Whether a start that names no backend may take it: Ready, or Unknown
    /// after every Ready one. No other is.
    pub fn runnable(self) -> bool {
        matches!(self, Self::Ready | Self::Unknown)
    }

    /// The word `agents_available` gives for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::SignedOut => "signed-out",
            Self::NotSetUp => "not-set-up",
            Self::TooOld => "too-old",
            Self::Missing => "missing",
            Self::Unknown => "unknown",
        }
    }
}

/// What reading a backend's availability found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendAvailability {
    pub state: Availability,
    /// The executable a launch runs and where it came from, or `None` when
    /// it is missing or the backend has no executable to find.
    pub executable: Option<(PathBuf, ExecutableSource)>,
    /// The executable the user chose, when it is no longer there.
    pub chosen_gone: Option<String>,
    /// The backend's own sign-in answer, or `None` for a backend with no
    /// sign-in check.
    pub sign_in: Option<SignIn>,
    /// The line that signs the agent in, such as `codex login`.
    pub sign_in_command: Option<String>,
    /// The command that finishes the agent's own first-run setup, while it
    /// is not finished.
    pub setup_command: Option<String>,
    /// Its version, where it is too old to run.
    pub too_old: Option<TooOld>,
}

impl BackendAvailability {
    /// Why `backend` (whose name is `name`) cannot be chosen, as one sentence
    /// ending at "so": `None` when it is Ready or Unknown.
    pub fn reason(&self, name: &str) -> Option<String> {
        match self.state {
            Availability::Ready | Availability::Unknown => None,
            Availability::Missing => Some(match &self.chosen_gone {
                Some(chosen) => {
                    format!("The {name} program chosen for this host, {chosen}, is no longer there")
                }
                None => format!("{name} is not installed on this host"),
            }),
            Availability::TooOld => Some(match &self.too_old {
                Some(old) => format!(
                    "{name} {} on this host is too old for Floti, which needs {} or later (run {} there to upgrade)",
                    old.version, old.needs, old.update
                ),
                None => format!("{name} is too old for Floti on this host"),
            }),
            Availability::NotSetUp => Some(format!(
                "{name} is not set up on this host (run {} once there)",
                self.setup_command.as_deref().unwrap_or("it")
            )),
            Availability::SignedOut => Some(match &self.sign_in_command {
                Some(command) => {
                    format!("{name} is not signed in on this host (run {command} there to sign in)")
                }
                None => format!("{name} is not signed in on this host"),
            }),
        }
    }
}

/// The executable a launch of `backend` runs, with `chosen` the one the user
/// picked for it: the chosen one where it is still there, else the one the
/// backend finds. A chosen one that has gone is not replaced by the one
/// found, because a launch runs what the user chose; it is the second value.
/// `None` for the first value when there is no executable there, or the
/// backend has none to find.
pub fn executable_of(
    backend: &dyn AgentBackend,
    chosen: Option<&str>,
) -> (Option<(PathBuf, ExecutableSource)>, Option<String>) {
    let Some(executable) = backend.executable() else {
        return (None, None);
    };
    match chosen.map(str::trim).filter(|path| !path.is_empty()) {
        Some(chosen) if Path::new(chosen).is_file() => (
            Some((PathBuf::from(chosen), ExecutableSource::Setting)),
            None,
        ),
        Some(chosen) => (None, Some(chosen.to_owned())),
        None => (
            executable
                .discovered()
                .map(|path| (path, ExecutableSource::Discovered)),
            None,
        ),
    }
}

/// Whether `backend` can run here now, with `chosen` the executable the user
/// picked for it, if any.
///
/// A backend with no executable to find (the user's shell, a command line)
/// is there. One that is there is TooOld where Floti cannot run its version,
/// and NotSetUp while its own first-run setup is not finished; else Ready when
/// its sign-in check says yes or it has no sign-in check, SignedOut when the
/// check says no, and Unknown when the check could not tell. A backend that is
/// missing, too old or not set up is not asked whether it is signed in: the
/// check may be a process of its own.
pub fn availability(backend: &dyn AgentBackend, chosen: Option<&str>) -> BackendAvailability {
    let (executable, chosen_gone) = executable_of(backend, chosen);
    let present = backend.executable().is_none() || executable.is_some();
    let check = backend.sign_in();
    let too_old = present.then(|| backend.too_old(true)).flatten();
    let runs = present && too_old.is_none();
    let setup_command = runs
        .then(|| backend.unfinished_setup())
        .flatten()
        .map(str::to_owned);
    let sign_in = (runs && setup_command.is_none())
        .then(|| check.map(super::SignInCheck::signed_in))
        .flatten();
    let state = if !present {
        Availability::Missing
    } else if too_old.is_some() {
        Availability::TooOld
    } else if setup_command.is_some() {
        Availability::NotSetUp
    } else {
        match sign_in.as_ref().map(|answer| &answer.signed_in) {
            None | Some(Knowable::Known(true)) => Availability::Ready,
            Some(Knowable::Known(false)) => Availability::SignedOut,
            Some(Knowable::Unknown) => Availability::Unknown,
        }
    };
    BackendAvailability {
        state,
        executable,
        chosen_gone,
        sign_in,
        sign_in_command: check.map(|check| check.sign_in_command().to_owned()),
        setup_command,
        too_old,
    }
}

/// Whether `backend` can run here as far as the disk tells, with `chosen`
/// the executable the user picked for it: Missing when its executable is not
/// there, TooOld where its program has said that it is, NotSetUp while its own
/// first-run setup is not finished, else Ready.
/// No agent CLI is run, not even its sign-in check, so a listing that opens
/// a launcher answers at once; a start reads [`availability`], sign-in
/// included, when it runs.
pub fn presence(backend: &dyn AgentBackend, chosen: Option<&str>) -> Availability {
    let present = backend.executable().is_none() || executable_of(backend, chosen).0.is_some();
    if !present {
        Availability::Missing
    } else if backend.too_old(false).is_some() {
        Availability::TooOld
    } else if backend.unfinished_setup().is_some() {
        Availability::NotSetUp
    } else {
        Availability::Ready
    }
}

/// Availability read once per backend for the length of one question (one
/// `agents_available`, one start), so a backend asked about by several
/// agents runs its sign-in check once. Made fresh for each question, so
/// nothing outlives it.
pub struct Looking<'a> {
    chosen: &'a BTreeMap<BackendId, String>,
    seen: Mutex<Vec<(BackendId, BackendAvailability)>>,
}

impl<'a> Looking<'a> {
    /// A question asked with `chosen`, the executables the user picked.
    pub fn new(chosen: &'a BTreeMap<BackendId, String>) -> Self {
        Self {
            chosen,
            seen: Mutex::new(Vec::new()),
        }
    }

    /// `backend`'s availability, read the first time it is asked for.
    pub fn of(&self, backend: &dyn AgentBackend) -> BackendAvailability {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, found)) = seen.iter().find(|(id, _)| id == backend.id()) {
            return found.clone();
        }
        let found = availability(backend, self.chosen.get(backend.id()).map(String::as_str));
        seen.push((backend.id().clone(), found.clone()));
        found
    }
}

#[cfg(test)]
mod tests;
