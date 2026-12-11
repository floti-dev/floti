//! Codex's catalog, read off the caller's thread and kept per executable and
//! the version it reports.
//!
//! The host's welcome lists Codex's models, and the host must answer its
//! first client however long `codex debug models` takes or whether it ever
//! answers. So a read is started on a thread of its own, the welcome takes
//! whatever has been read by then (waiting a short while for a read in
//! flight), and a launch, which has to know the chosen model's levels, waits
//! for the read within its bound. A read that timed out is asked again once
//! [`RETRY_AFTER`] has passed, so a Codex that was slow once, or busy setting
//! itself up, is not taken for one without a catalog until the host restarts.
//!
//! A read that answered is kept for the version `codex --version` reported
//! when it was made. An update in place (`npm i -g @openai/codex`) keeps the
//! executable's path and changes its catalog, so once [`RECHECK_AFTER`] has
//! passed the version is asked again before the kept catalog is used: the
//! same version keeps it, another one reads the catalog afresh. A version
//! reported anywhere else in the host ([`Catalogs::reported`]) drops a
//! catalog kept for another. A catalog read for one version is never served
//! once another has been seen.

use std::ffi::OsString;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::ask::{self, Asked};
use super::models::Catalog;

/// How long after a read that timed out the catalog is asked for again.
pub const RETRY_AFTER: Duration = Duration::from_secs(60);

/// How long a version check stands before a kept catalog is checked again:
/// long enough that the reads of one welcome or one launcher opening share a
/// check, short enough that the first launcher opened after an update finds
/// the new version.
pub const RECHECK_AFTER: Duration = Duration::from_secs(5);

/// How long past its bound a read may take: the time a tree ended at its
/// bound takes to let go of its output.
const AFTER_BOUND: Duration = Duration::from_secs(5);

/// A catalog Codex answered, and the version it was read for.
#[derive(Debug, Clone)]
struct Kept {
    /// What `codex --version` printed when it was read or last checked;
    /// `None` when it printed nothing Floti could compare.
    version: Option<String>,
    /// The catalog it printed, or `None` for one that printed none Floti
    /// reads.
    catalog: Option<Catalog>,
    /// When its version was last asked.
    checked: Instant,
}

/// Where the read of one executable's catalog stands.
#[derive(Debug, Clone)]
enum Reading {
    /// Asked, and not answered yet. `checking` is a kept catalog whose
    /// version is being asked again: it is served meanwhile, since no other
    /// version has been seen, and dropped the moment one is.
    InFlight { checking: Option<Kept> },
    /// Answered.
    Read(Kept),
    /// Not answered within the bound, or Codex would not start, at this
    /// moment.
    Unanswered(Instant),
}

/// The catalog of the executable read last.
#[derive(Debug)]
pub struct Catalogs {
    state: Mutex<Option<(OsString, Reading)>>,
    changed: Condvar,
    /// How long one read may take before Codex's tree is ended.
    within: Duration,
    /// How long after a read that went unanswered it is asked again.
    retry_after: Duration,
    /// How long a kept catalog's version check stands.
    recheck_after: Duration,
}

impl Catalogs {
    /// Reads asked `within` their bound, asked again `retry_after` one went
    /// unanswered, and kept catalogs checked against Codex's version once
    /// `recheck_after` has passed ([`ask::ASK_WITHIN`], [`RETRY_AFTER`] and
    /// [`RECHECK_AFTER`] for a host).
    pub fn new(within: Duration, retry_after: Duration, recheck_after: Duration) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(None),
            changed: Condvar::new(),
            within,
            retry_after,
            recheck_after,
        })
    }

    /// Starts reading `executable`'s catalog on a thread of its own, with
    /// `env` added to its environment, unless it is in flight, was read or
    /// checked less than [`RECHECK_AFTER`] ago, or failed less than
    /// [`RETRY_AFTER`] ago. A kept catalog is checked against the version
    /// Codex reports now, and read again only when that differs.
    pub fn read_ahead(self: &Arc<Self>, executable: &OsString, env: Vec<(OsString, OsString)>) {
        let checking = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let (due, checking) = match state.as_ref() {
                Some((for_executable, reading)) if for_executable == executable => match reading {
                    Reading::InFlight { .. } => (false, None),
                    Reading::Read(kept) => (
                        kept.checked.elapsed() >= self.recheck_after,
                        Some(kept.clone()),
                    ),
                    Reading::Unanswered(at) => (at.elapsed() >= self.retry_after, None),
                },
                _ => (true, None),
            };
            if !due {
                return;
            }
            *state = Some((
                executable.clone(),
                Reading::InFlight {
                    checking: checking.clone(),
                },
            ));
            checking
        };
        let catalogs = Arc::clone(self);
        let executable = executable.clone();
        std::thread::spawn(move || {
            let reading = catalogs.read_now(&executable, &env, checking);
            catalogs.settle(&executable, reading);
        });
    }

    /// Asks Codex its version, then, unless `checking` was read for that
    /// version, its catalog.
    fn read_now(
        &self,
        executable: &OsString,
        env: &[(OsString, OsString)],
        checking: Option<Kept>,
    ) -> Reading {
        let version = match ask::ask(executable, &["--version"], env, self.within) {
            Asked::Answered(answer) => answer
                .succeeded
                .then(|| answer.stdout.trim().to_owned())
                .filter(|said| !said.is_empty()),
            // A Codex too slow to say its version keeps the catalog it has
            // until the next check; one without a catalog is read regardless.
            Asked::TimedOut | Asked::NotStarted => match checking {
                Some(kept) => {
                    return Reading::Read(Kept {
                        checked: Instant::now(),
                        ..kept
                    });
                }
                None => None,
            },
        };
        if let Some(kept) = checking {
            if version.is_some() && kept.version == version {
                return Reading::Read(Kept {
                    checked: Instant::now(),
                    ..kept
                });
            }
            // Another version: the catalog kept for the last one is not
            // served while this one's is read.
            self.drop_checked(executable);
        }
        match ask::ask(executable, &["debug", "models"], env, self.within) {
            Asked::Answered(answer) => Reading::Read(Kept {
                version,
                catalog: answer
                    .succeeded
                    .then(|| Catalog::parse(&answer.stdout))
                    .flatten(),
                checked: Instant::now(),
            }),
            Asked::TimedOut | Asked::NotStarted => Reading::Unanswered(Instant::now()),
        }
    }

    /// Stops serving the catalog a check of `executable` in flight holds.
    fn drop_checked(&self, executable: &OsString) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_executable, Reading::InFlight { checking })) = state.as_mut()
            && for_executable == executable
        {
            *checking = None;
        }
    }

    /// Records what the read of `executable` came to, unless another
    /// executable has been read since.
    fn settle(&self, executable: &OsString, reading: Reading) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_executable, kept)) = state.as_mut()
            && for_executable == executable
            && matches!(kept, Reading::InFlight { .. })
        {
            *kept = reading;
        }
        self.changed.notify_all();
    }

    /// Records that `executable` reported `version` (what `codex --version`
    /// printed), asked anywhere in the host: a catalog kept for another
    /// version is dropped, and the next read reads it afresh. A read in
    /// flight is left to find the version itself.
    pub fn reported(&self, executable: &OsString, version: &str) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_executable, Reading::Read(kept))) = state.as_ref()
            && for_executable == executable
            && kept.version.as_deref() != Some(version.trim())
        {
            *state = None;
            self.changed.notify_all();
        }
    }

    /// `executable`'s catalog as far as it has been read, without waiting:
    /// `None` while it is read for the first time or for a new version,
    /// unanswered, never asked or printed none.
    pub fn known(&self, executable: &OsString) -> Option<Catalog> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match state.as_ref() {
            Some((for_executable, Reading::Read(kept)))
            | Some((
                for_executable,
                Reading::InFlight {
                    checking: Some(kept),
                },
            )) if for_executable == executable => kept.catalog.clone(),
            _ => None,
        }
    }

    /// Waits up to `within` for a read or check of `executable` in flight to
    /// settle.
    pub fn wait(&self, executable: &OsString, within: Duration) {
        let deadline = Instant::now() + within;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let in_flight = matches!(
                state.as_ref(),
                Some((for_executable, Reading::InFlight { .. })) if for_executable == executable
            );
            let left = deadline.saturating_duration_since(Instant::now());
            if !in_flight || left.is_zero() {
                return;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// `executable`'s catalog, read now if it is not known or its version
    /// is due a check, waiting for the read within its bound.
    pub fn read(
        self: &Arc<Self>,
        executable: &OsString,
        env: Vec<(OsString, OsString)>,
    ) -> Option<Catalog> {
        self.read_ahead(executable, env);
        // A read asks twice, the version and the catalog, each ending its
        // tree at its bound; the rest is the time a tree ended takes to let
        // go of its output.
        self.wait(executable, 2 * self.within + AFTER_BOUND);
        self.known(executable)
    }
}
