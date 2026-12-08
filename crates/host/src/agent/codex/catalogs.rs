//! Codex's catalog, read off the caller's thread and kept per executable.
//!
//! The host's welcome lists Codex's models, and the host must answer its
//! first client however long `codex debug models` takes or whether it ever
//! answers. So a read is started on a thread of its own, the welcome takes
//! whatever has been read by then (waiting a short while for a read in
//! flight), and a launch, which has to know the chosen model's levels, waits
//! for the read within its bound. A read that answered is kept for that
//! executable; one that timed out is asked again once [`RETRY_AFTER`] has
//! passed, so a Codex that was slow once, or busy setting itself up, is not
//! taken for one without a catalog until the host restarts.

use std::ffi::OsString;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::ask::{self, Asked};
use super::models::Catalog;

/// How long after a read that timed out the catalog is asked for again.
pub const RETRY_AFTER: Duration = Duration::from_secs(60);

/// How long past its bound a read may take: the time a tree ended at its
/// bound takes to let go of its output.
const AFTER_BOUND: Duration = Duration::from_secs(5);

/// Where the read of one executable's catalog stands.
#[derive(Debug, Clone)]
enum Reading {
    /// Asked, and not answered yet.
    InFlight,
    /// Answered: the catalog it printed, or `None` for one that printed
    /// none Floti reads.
    Read(Option<Catalog>),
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
}

impl Catalogs {
    /// Reads asked `within` their bound, and asked again `retry_after` one
    /// went unanswered ([`ask::ASK_WITHIN`] and [`RETRY_AFTER`] for a host).
    pub fn new(within: Duration, retry_after: Duration) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(None),
            changed: Condvar::new(),
            within,
            retry_after,
        })
    }

    /// Starts reading `executable`'s catalog on a thread of its own, with
    /// `env` added to its environment, unless it is in flight, has been
    /// read, or failed less than [`RETRY_AFTER`] ago.
    pub fn read_ahead(self: &Arc<Self>, executable: &OsString, env: Vec<(OsString, OsString)>) {
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let due = match state.as_ref() {
                Some((for_executable, reading)) if for_executable == executable => match reading {
                    Reading::InFlight | Reading::Read(_) => false,
                    Reading::Unanswered(at) => at.elapsed() >= self.retry_after,
                },
                _ => true,
            };
            if !due {
                return;
            }
            *state = Some((executable.clone(), Reading::InFlight));
        }
        let catalogs = Arc::clone(self);
        let executable = executable.clone();
        let within = self.within;
        std::thread::spawn(move || {
            let reading = match ask::ask(&executable, &["debug", "models"], &env, within) {
                Asked::Answered(answer) => Reading::Read(
                    answer
                        .succeeded
                        .then(|| Catalog::parse(&answer.stdout))
                        .flatten(),
                ),
                Asked::TimedOut | Asked::NotStarted => Reading::Unanswered(Instant::now()),
            };
            catalogs.settle(&executable, reading);
        });
    }

    /// Records what the read of `executable` came to, unless another
    /// executable has been read since.
    fn settle(&self, executable: &OsString, reading: Reading) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_executable, kept)) = state.as_mut()
            && for_executable == executable
        {
            *kept = reading;
        }
        self.changed.notify_all();
    }

    /// `executable`'s catalog as far as it has been read, without waiting:
    /// `None` while it is in flight, unanswered, never asked or printed none.
    pub fn known(&self, executable: &OsString) -> Option<Catalog> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match state.as_ref() {
            Some((for_executable, Reading::Read(catalog))) if for_executable == executable => {
                catalog.clone()
            }
            _ => None,
        }
    }

    /// Waits up to `within` for a read of `executable` in flight to settle.
    pub fn wait(&self, executable: &OsString, within: Duration) {
        let deadline = Instant::now() + within;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let in_flight = matches!(
                state.as_ref(),
                Some((for_executable, Reading::InFlight)) if for_executable == executable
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

    /// `executable`'s catalog, read now if it is not known, waiting for the
    /// read within its bound.
    pub fn read(
        self: &Arc<Self>,
        executable: &OsString,
        env: Vec<(OsString, OsString)>,
    ) -> Option<Catalog> {
        self.read_ahead(executable, env);
        // The ask ends its tree at its bound; the rest is the time a tree
        // ended takes to let go of its output.
        self.wait(executable, self.within + AFTER_BOUND);
        self.known(executable)
    }
}
