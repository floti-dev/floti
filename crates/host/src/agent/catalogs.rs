//! An agent's catalog of models and its version, read off the caller's
//! thread and kept per executable and the file it runs. Codex's (`codex
//! debug models`) and Antigravity's (`agy models`) are kept here, each
//! parsed by its own [`Listing`].
//!
//! The host's welcome lists an agent's models, and the host must answer its
//! first client however long the agent's catalog command takes or whether it
//! ever answers. So a read is started on a thread of its own, the welcome
//! takes whatever has been read by then (waiting a short while for a read in
//! flight), and a launch, which has to know the chosen model's levels, waits
//! for the read within its bound. A read that timed out is asked again once
//! [`RETRY_AFTER`] has passed, so an agent that was slow once, offline, or
//! busy setting itself up, is not taken for one without a catalog until the
//! host restarts.
//!
//! A read that answered is kept for the version the agent's `--version`
//! reported when it was made, and for the identity of the file the
//! executable runs ([`FileIdentity`]: its size and times, read from the
//! disk). An update in place (`npm i -g @openai/codex`, `agy update`) keeps
//! the executable's path and rewrites that file, so a kept catalog whose file
//! changed has its version asked again before it is used: the same version
//! keeps it, another one reads the catalog afresh. While the file is
//! unchanged nothing is run, so opening a launcher starts no process. A
//! version reported anywhere else in the host ([`Catalogs::reported`]) drops
//! a catalog kept for another. A catalog read for one version is never
//! served once another has been seen.
//!
//! An agent whose catalog also depends on files of its own says when one
//! changed ([`Catalogs::outdate`]): the catalog is then read again whatever
//! its version, and the one kept is served until it has been.
//!
//! The version a launch checks against the tested range is kept the same
//! way ([`Catalogs::version`]): for the executable a launch runs, the one
//! [`crate::agent::availability`] names, and the identity of the file it
//! runs. Whatever asks `--version` (a catalog read, setup, doctor, a launch)
//! records the answer here, so launch warnings, setup, doctor and the model
//! choices follow an update or a downgrade in place together, with no host
//! restart, and nothing is run while the file is unchanged.

use std::ffi::OsString;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use floti_protocol::channels::sessions::EffortLevel;

use crate::agent::ask::{self, Asked};
use crate::agent::kept_version::KeptVersion;
use crate::platform::launcher::FileIdentity;

/// How long after a read that timed out the catalog is asked for again.
pub const RETRY_AFTER: Duration = Duration::from_secs(60);

/// How long past its bound a read may take: the time a tree ended at its
/// bound takes to let go of its output.
const AFTER_BOUND: Duration = Duration::from_secs(5);

/// One agent's catalog: the command that prints it and how its output is
/// read.
pub trait Listing: Clone + PartialEq + std::fmt::Debug + Send + Sync + 'static {
    /// The arguments that make the agent print its catalog, such as
    /// `["models"]`.
    const ARGS: &'static [&'static str];

    /// The catalog the agent printed on its standard output, or `None` for
    /// output that holds none.
    fn parse(output: &str) -> Option<Self>;

    /// Whether a program that said `version` is asked for its catalog at all.
    fn listed_by(version: Option<&str>) -> bool {
        let _ = version;
        true
    }
}

/// Every level of `lists` (each model's levels, lowest first), lowest
/// first: each list's levels in its order, a level one list has that an
/// earlier one lacks placed after the level it follows there.
pub fn merged_levels<'a>(lists: impl IntoIterator<Item = &'a [EffortLevel]>) -> Vec<EffortLevel> {
    let mut merged: Vec<EffortLevel> = Vec::new();
    for levels in lists {
        let mut at = 0;
        for level in levels {
            match merged.iter().position(|kept| kept == level) {
                Some(found) => at = found + 1,
                None => {
                    merged.insert(at, level.clone());
                    at += 1;
                }
            }
        }
    }
    merged
}

/// Why a launch of `agent`'s `model` (or of its own default model, for
/// `None`) cannot be given `effort`, when the model's levels `takes` lack
/// it: a sentence naming both, and what the model does take.
pub fn refusal(
    agent: &str,
    model: Option<&str>,
    effort: &EffortLevel,
    takes: &[EffortLevel],
) -> Option<String> {
    if takes.contains(effort) {
        return None;
    }
    let levels = if takes.is_empty() {
        "none".to_owned()
    } else {
        takes
            .iter()
            .map(EffortLevel::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(match model {
        Some(model) => format!(
            "{agent}'s model {model} has no effort level {effort}: it takes {levels}. Choose one of those, or another model."
        ),
        None => format!(
            "{agent} has no effort level {effort} on any model it lists: they take {levels}. Choose one of those."
        ),
    })
}

/// A catalog the agent answered, and the version it was read for.
#[derive(Debug, Clone)]
struct Kept<Catalog> {
    /// What the agent's `--version` printed when it was read or last checked;
    /// `None` when it printed nothing Floti could compare.
    version: Option<String>,
    /// The catalog it printed, or `None` for one that printed none Floti
    /// reads (one that failed, such as agy offline, among them).
    catalog: Option<Catalog>,
    /// The file the executable ran when its version was last asked; `None`
    /// when it could not be read, and the version is asked every time.
    identity: Option<FileIdentity>,
    /// Something else it was read from has changed since: the next read
    /// reads it again, the same version or not.
    outdated: bool,
}

/// Where the read of one executable's catalog stands.
#[derive(Debug, Clone)]
enum Reading<Catalog> {
    /// Asked, and not answered yet. `checking` is a kept catalog whose
    /// version is being asked again: it is served meanwhile, since no other
    /// version has been seen, and dropped the moment one is.
    InFlight { checking: Option<Kept<Catalog>> },
    /// Answered.
    Read(Kept<Catalog>),
    /// Not answered within the bound, or the agent would not start, at this
    /// moment.
    Unanswered(Instant),
}

impl<Catalog> Reading<Catalog> {
    /// The catalog a client is given now.
    fn served(&self) -> Option<&Catalog> {
        match self {
            Self::Read(kept)
            | Self::InFlight {
                checking: Some(kept),
            } => kept.catalog.as_ref(),
            Self::InFlight { checking: None } | Self::Unanswered(_) => None,
        }
    }
}

/// Who is told that a catalog was read.
#[derive(Default)]
struct Told(Mutex<Option<super::ChoicesRead>>);

impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Told")
    }
}

/// The catalog of the executable read last.
#[derive(Debug)]
pub struct Catalogs<Catalog: Listing> {
    state: Mutex<Option<(OsString, Reading<Catalog>)>>,
    /// The version the executable asked last reported, for the file it ran.
    said: KeptVersion,
    changed: Condvar,
    told: Told,
    /// Who is told of every read that ends.
    ended: Told,
    /// How long one read may take before the agent's tree is ended.
    within: Duration,
    /// How long after a read that went unanswered it is asked again.
    retry_after: Duration,
}

impl<Catalog: Listing> Catalogs<Catalog> {
    /// Reads asked `within` their bound, and asked again `retry_after` one
    /// went unanswered ([`ask::ASK_WITHIN`] and [`RETRY_AFTER`] for a host).
    pub fn new(within: Duration, retry_after: Duration) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(None),
            said: KeptVersion::new(),
            changed: Condvar::new(),
            told: Told::default(),
            ended: Told::default(),
            within,
            retry_after,
        })
    }

    /// Starts reading `executable`'s catalog on a thread of its own, with
    /// `env` added to its environment, unless it is in flight, was read for
    /// the file it runs now (`identity`), or failed less than
    /// [`RETRY_AFTER`] ago. A kept catalog whose file changed is checked
    /// against the version the agent reports now, and read again only when
    /// that differs.
    pub fn read_ahead(
        self: &Arc<Self>,
        executable: &OsString,
        identity: Option<FileIdentity>,
        env: Vec<(OsString, OsString)>,
    ) {
        self.read_ahead_with(executable, &[], identity, env);
    }

    /// [`Catalogs::read_ahead`], with `leading` before every question's own
    /// arguments: the script a program runs, for an agent started as one
    /// (a fake, under Node).
    pub fn read_ahead_with(
        self: &Arc<Self>,
        executable: &OsString,
        leading: &[OsString],
        identity: Option<FileIdentity>,
        env: Vec<(OsString, OsString)>,
    ) {
        let checking = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let (due, checking) = match state.as_ref() {
                Some((for_executable, reading)) if for_executable == executable => match reading {
                    Reading::InFlight { .. } => (false, None),
                    Reading::Read(kept) => (
                        identity.is_none() || kept.identity != identity || kept.outdated,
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
        let leading = leading.to_vec();
        std::thread::spawn(move || {
            let reading = catalogs.read_now(&executable, &leading, identity, &env, checking);
            catalogs.settle(&executable, reading);
        });
    }

    /// Asks the agent its version, then, unless `checking` was read for that
    /// version, its catalog.
    fn read_now(
        &self,
        executable: &OsString,
        leading: &[OsString],
        identity: Option<FileIdentity>,
        env: &[(OsString, OsString)],
        checking: Option<Kept<Catalog>>,
    ) -> Reading<Catalog> {
        let version = match ask::ask(
            executable,
            &asking(leading, &["--version"]),
            env,
            self.within,
        ) {
            Asked::Answered(answer) => {
                let said = answer
                    .succeeded
                    .then(|| answer.stdout.trim().to_owned())
                    .filter(|said| !said.is_empty());
                if let Some(said) = &said {
                    self.said.record(executable, identity.clone(), said);
                }
                said
            }
            // An agent too slow to say its version keeps the catalog it has,
            // with the identity it was read for, so the next read asks
            // again; one without a catalog is read regardless.
            Asked::TimedOut | Asked::NotStarted => match checking {
                Some(kept) => return Reading::Read(kept),
                None => None,
            },
        };
        if let Some(kept) = checking {
            if version.is_none() || kept.version != version {
                // Another version: the catalog kept for the last one is not
                // served while this one's is read.
                self.drop_checked(executable);
            } else if !kept.outdated {
                return Reading::Read(Kept { identity, ..kept });
            }
        }
        if !Catalog::listed_by(version.as_deref()) {
            return Reading::Read(Kept {
                version,
                catalog: None,
                identity,
                outdated: false,
            });
        }
        match ask::ask(
            executable,
            &asking(leading, Catalog::ARGS),
            env,
            self.within,
        ) {
            Asked::Answered(answer) => Reading::Read(Kept {
                version,
                catalog: answer
                    .succeeded
                    .then(|| Catalog::parse(&answer.stdout))
                    .flatten(),
                identity,
                outdated: false,
            }),
            Asked::TimedOut | Asked::NotStarted => Reading::Unanswered(Instant::now()),
        }
    }

    /// Has `executable`'s catalog read again by the next read, whatever its
    /// version, serving the one kept until then. Whether it will be: not
    /// while a read is in flight, which may have begun before the change.
    pub fn outdate(&self, executable: &OsString) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match state.as_mut() {
            Some((for_executable, Reading::InFlight { .. })) if for_executable == executable => {
                false
            }
            Some((for_executable, Reading::Read(kept))) if for_executable == executable => {
                kept.outdated = true;
                true
            }
            _ => true,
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

    /// Has `told` called, on the thread that read, each time a read ends with
    /// another catalog than was served until then. The last one given is.
    pub fn tell(&self, told: super::ChoicesRead) {
        *self.told.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(told);
    }

    /// Has `ended` called, on the thread that read, as each read ends and
    /// while it still counts as in flight: for a caller that notes what a
    /// read left behind it. The last one given is.
    pub fn after_each_read(&self, ended: super::ChoicesRead) {
        *self.ended.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(ended);
    }

    /// Whether the last read of `executable`, of a version that is asked,
    /// came to no catalog.
    pub fn printed_none(&self, executable: &OsString) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        matches!(
            state.as_ref(),
            Some((for_executable, Reading::Read(kept)))
                if for_executable == executable
                    && kept.catalog.is_none()
                    && Catalog::listed_by(kept.version.as_deref())
        )
    }

    /// Records what the read of `executable` came to, unless another
    /// executable has been read since.
    fn settle(&self, executable: &OsString, reading: Reading<Catalog>) {
        let mut is_other = false;
        let ended = self.ended.0.lock().unwrap_or_else(PoisonError::into_inner);
        let ended = ended.clone();
        if let Some(ended) = ended {
            ended();
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_executable, kept)) = state.as_mut()
            && for_executable == executable
            && matches!(kept, Reading::InFlight { .. })
        {
            is_other = kept.served() != reading.served();
            *kept = reading;
        }
        drop(state);
        self.changed.notify_all();
        if is_other {
            let told = self.told.0.lock().unwrap_or_else(PoisonError::into_inner);
            let told = told.clone();
            if let Some(told) = told {
                told();
            }
        }
    }

    /// Records that `executable`, running the file `identity` names,
    /// reported `version` (what its `--version` printed), asked anywhere
    /// in the host: it is what [`Catalogs::version`] answers while that file
    /// is unchanged, and a catalog kept for another version is dropped, so
    /// the next read reads it afresh. A read in flight is left to find the
    /// version itself.
    pub fn reported(&self, executable: &OsString, identity: Option<FileIdentity>, version: &str) {
        self.said.record(executable, identity, version);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_executable, Reading::Read(kept))) = state.as_ref()
            && for_executable == executable
            && kept.version.as_deref() != Some(version.trim())
        {
            *state = None;
            self.changed.notify_all();
        }
    }

    /// What `executable` says its version is (its `--version`, trimmed),
    /// with `env` added to its environment: the answer kept while the file
    /// it runs (`identity`) is unchanged, else asked now within the bound
    /// and kept. `None` when it would not start, did not answer within the
    /// bound, failed or printed nothing; none of that is kept, and the next
    /// call asks again.
    pub fn version(
        &self,
        executable: &OsString,
        identity: Option<FileIdentity>,
        env: &[(OsString, OsString)],
    ) -> Option<String> {
        self.version_with(executable, &[], identity, env)
    }

    /// [`Catalogs::version`], with `leading` before `--version`.
    pub fn version_with(
        &self,
        executable: &OsString,
        leading: &[OsString],
        identity: Option<FileIdentity>,
        env: &[(OsString, OsString)],
    ) -> Option<String> {
        let said = self.said.get_or_ask(executable, identity.clone(), || {
            ask::ask(
                executable,
                &asking(leading, &["--version"]),
                env,
                self.within,
            )
            .answer()
            .filter(|answer| answer.succeeded)
            .map(|answer| answer.stdout)
        })?;
        self.reported(executable, identity, &said);
        Some(said)
    }

    /// `executable`'s catalog as far as it has been read, without waiting:
    /// `None` while it is read for the first time or for a new version,
    /// unanswered, never asked or printed none.
    pub fn known(&self, executable: &OsString) -> Option<Catalog> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match state.as_ref() {
            Some((for_executable, reading)) if for_executable == executable => {
                reading.served().cloned()
            }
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

    /// `executable`'s catalog, read now if it is not known or the file it
    /// runs changed, waiting for the read within its bound.
    pub fn read(
        self: &Arc<Self>,
        executable: &OsString,
        identity: Option<FileIdentity>,
        env: Vec<(OsString, OsString)>,
    ) -> Option<Catalog> {
        self.read_with(executable, &[], identity, env)
    }

    /// [`Catalogs::read`], with `leading` before every question's own
    /// arguments.
    pub fn read_with(
        self: &Arc<Self>,
        executable: &OsString,
        leading: &[OsString],
        identity: Option<FileIdentity>,
        env: Vec<(OsString, OsString)>,
    ) -> Option<Catalog> {
        self.read_ahead_with(executable, leading, identity, env);
        // A read asks twice, the version and the catalog, each ending its
        // tree at its bound; the rest is the time a tree ended takes to let
        // go of its output.
        self.wait(executable, 2 * self.within + AFTER_BOUND);
        self.known(executable)
    }
}

/// `leading`, then `args`: one question's arguments.
fn asking(leading: &[OsString], args: &[&str]) -> Vec<OsString> {
    leading
        .iter()
        .cloned()
        .chain(args.iter().map(OsString::from))
        .collect()
}
