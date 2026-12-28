//! Plain terminals: a shell in a folder, not a session. It runs in a pty like
//! a session, keeps its screen and outlives its clients the same way, but it
//! has no row, no history and no notification: its ledger only numbers it and
//! says when it ended.
//!
//! A folder has one shell that every open of it reattaches to, unless an open
//! asks for a shell of its own.
//!
//! A terminal runs the shell its open names; else the one the host's settings
//! choose (`terminalShell`, [`Terminals::use_shell`]); else the first shell
//! this machine has.
//!
//! What is said of each in the list every client may have
//! ([`Terminals::describe`]) is kept here, less its title, which its screen
//! has, and with the keeper, for the host after this one.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{
    DetectedShell, PlainTerminal, PtermOpenRequest, PtermOpened, TerminalOpener,
};
use tokio::sync::{broadcast, watch};

use super::activity::terminal_report;
use super::report::Heard;
use super::shells::{detect_shells, shell_args};
use super::{
    ClientId, NewSessionRow, Session, SessionExit, SessionHost, SessionId, SessionLedger,
    StartSession, TermSize,
};
use crate::Result;
use crate::agent::LaunchSpec;
use crate::keeper::{Held, HeldKind, Keeper, Label, OpenedAs};
use crate::platform::login_env::LoginEnv;
use crate::platform::process_tree::ProcessTree;

/// A plain terminal whose shell ended, with its exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalExit {
    pub id: SessionId,
    pub code: u32,
}

/// What the list says of a terminal that its session does not hold.
struct About {
    folder: String,
    started_at_ms: Option<u64>,
    opened_by: Option<TerminalOpener>,
}

/// A running terminal as the list has it, with what is needed to look at what
/// runs in it.
#[derive(Debug, Clone)]
pub struct Described {
    /// Its `running` is not looked at here, and its `report` is the last one
    /// read, whether or not the program that made it still runs.
    pub terminal: PlainTerminal,
    /// The shell's process.
    pub pid: u32,
    /// Moves whenever something is written to the terminal
    /// ([`Session::written`]).
    pub written: u64,
    /// Moves whenever a program in it reports
    /// ([`ProgramStatus::heard`](super::ProgramStatus::heard)).
    pub heard: Heard,
}

/// What the keeper keeps of a terminal opened at `at_ms` by `device`: the
/// device whose quit ends it, which is none for a phone's, and how it was
/// opened.
fn kept_of(device: &TerminalOpener, at_ms: u64) -> (Option<String>, OpenedAs) {
    (
        (!device.phone).then(|| device.fingerprint.clone()),
        OpenedAs {
            at_ms,
            fingerprint: device.fingerprint.clone(),
            device: device.name.clone(),
            phone: device.phone,
        },
    )
}

/// Numbers plain terminals and tells who listens when one ends. Nothing is
/// written anywhere.
struct TerminalLedger {
    next: AtomicI64,
    exits: broadcast::Sender<TerminalExit>,
    /// Marked whenever what [`Terminals::describe`] answers has changed.
    changed: watch::Sender<()>,
}

impl SessionLedger for TerminalLedger {
    fn started(&self, _: &NewSessionRow) -> Result<SessionId> {
        Ok(SessionId(self.next.fetch_add(1, Ordering::SeqCst)))
    }

    fn finished(&self, id: SessionId, exit: &SessionExit) -> Result<()> {
        // Nobody listening is not a failure.
        let _ = self.exits.send(TerminalExit {
            id,
            code: exit.code,
        });
        self.changed.send_replace(());
        Ok(())
    }
}

/// A program the host runs in a plain terminal of its own, for a person to
/// watch and answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownCommand {
    /// What the terminal is called.
    pub name: String,
    pub program: OsString,
    pub args: Vec<OsString>,
    /// Added to what every terminal has.
    pub env: Vec<(OsString, OsString)>,
    pub folder: PathBuf,
    pub size: TermSize,
}

/// The plain terminals the host runs.
pub struct Terminals {
    host: SessionHost,
    numbering: Arc<TerminalLedger>,
    exits: broadcast::Sender<TerminalExit>,
    env: Vec<(OsString, OsString)>,
    /// Each folder's own shell, by its lower-cased path.
    by_folder: Mutex<HashMap<String, SessionId>>,
    about: Mutex<HashMap<SessionId, About>>,
    shells: OnceLock<Vec<DetectedShell>>,
    /// The shell the host's settings choose, or none to take the first found.
    chosen: Mutex<Option<String>>,
}

impl Terminals {
    /// Terminals whose shells inherit `env` and are ended through `tree`.
    pub fn new(env: Vec<(OsString, OsString)>, tree: Arc<dyn ProcessTree + Send + Sync>) -> Self {
        let inherited = env.clone();
        Self::with(env, move |ledger| SessionHost::new(inherited, ledger, tree))
    }

    /// Terminals whose shells run in `keeper`, which `env` was given to.
    pub fn kept(env: Vec<(OsString, OsString)>, keeper: Arc<Keeper>) -> Self {
        Self::with(env, |ledger| {
            SessionHost::kept(ledger, keeper, HeldKind::Terminal)
        })
    }

    fn with(
        env: Vec<(OsString, OsString)>,
        host: impl FnOnce(Arc<dyn SessionLedger>) -> SessionHost,
    ) -> Self {
        let (exits, _) = broadcast::channel(256);
        let ledger = Arc::new(TerminalLedger {
            next: AtomicI64::new(1),
            exits: exits.clone(),
            changed: watch::Sender::new(()),
        });
        let numbering = Arc::clone(&ledger);
        let host = host(ledger);
        let changed = numbering.changed.clone();
        host.on_title_change(move || {
            changed.send_replace(());
        });
        let changed = numbering.changed.clone();
        host.on_status_change(move || {
            changed.send_replace(());
        });
        Self {
            host,
            numbering,
            exits,
            env,
            by_folder: Mutex::new(HashMap::new()),
            about: Mutex::new(HashMap::new()),
            shells: OnceLock::new(),
            chosen: Mutex::new(None),
        }
    }

    /// Every shell opened from now on carries `login`'s variables
    /// ([`SessionHost::use_login_env`]).
    pub fn use_login_env(&self, login: LoginEnv) {
        self.host.use_login_env(login);
    }

    /// Opens a terminal whose open names no shell in `shell` from now on, or
    /// in the first shell found when it is `None` or blank. A shell already
    /// running goes on as it is.
    pub fn use_shell(&self, shell: Option<String>) {
        *lock(&self.chosen) = shell.filter(|shell| !shell.trim().is_empty());
    }

    /// Takes back a shell the keeper held when the host started, under the
    /// number it had, which new terminals' numbers continue past. It is its
    /// folder's own shell unless the folder has one already.
    ///
    /// What a program in it reported stays behind: nothing says whether what
    /// runs in it now is what reported.
    pub fn adopt(&self, held: Held, label: &Label) -> Result<Arc<Session>> {
        let held = Held {
            status: None,
            ..held
        };
        self.numbering
            .next
            .fetch_max(label.id.saturating_add(1), Ordering::SeqCst);
        let session = self.host.adopt(held, label)?;
        lock(&self.by_folder)
            .entry(label.cwd.to_string_lossy().to_lowercase())
            .or_insert(session.id());
        let opened = label.opened_as.as_ref();
        self.tell_of(
            &session,
            About {
                folder: label.cwd.to_string_lossy().into_owned(),
                started_at_ms: opened.map(|opened| opened.at_ms),
                opened_by: opened.map(|opened| TerminalOpener {
                    fingerprint: opened.fingerprint.clone(),
                    name: opened.device.clone(),
                    phone: opened.phone,
                }),
            },
        );
        Ok(session)
    }

    fn tell_of(&self, session: &Session, about: About) {
        lock(&self.about).insert(session.id(), about);
        self.numbering.changed.send_replace(());
    }

    /// Marked whenever what [`Self::describe`] answers has changed, but for
    /// what is written.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.numbering.changed.subscribe()
    }

    /// Every terminal still running, oldest first.
    pub fn describe(&self) -> Vec<Described> {
        // Held over the listing: a terminal is told of once it is listed, so
        // none told of since can be taken for one that has ended.
        let mut about = lock(&self.about);
        let running = self.host.list();
        about.retain(|id, _| running.iter().any(|session| session.id() == *id));
        running
            .iter()
            .filter_map(|session| {
                let about = about.get(&session.id())?;
                let (reported, heard) = session.report_heard();
                Some(Described {
                    terminal: PlainTerminal {
                        id: u64::try_from(session.id().0).ok()?,
                        folder: about.folder.clone(),
                        shell: session.name().to_owned(),
                        title: session.title(),
                        running: None,
                        started_at_ms: about.started_at_ms,
                        opened_by: about.opened_by.clone(),
                        report: reported.as_ref().and_then(terminal_report),
                    },
                    pid: session.pid(),
                    written: session.written(),
                    heard,
                })
            })
            .collect()
    }

    /// Terminals ending from now on.
    pub fn exits(&self) -> broadcast::Receiver<TerminalExit> {
        self.exits.subscribe()
    }

    /// The shells this machine has, found once: the answer is a fact about
    /// what is installed, not about anything the host does.
    pub fn shells(&self) -> Vec<DetectedShell> {
        self.shells.get_or_init(|| detect_shells(&self.env)).clone()
    }

    /// Terminal `id`, while its shell runs.
    pub fn get(&self, id: u64) -> Option<Arc<Session>> {
        i64::try_from(id)
            .ok()
            .and_then(|id| self.host.get(SessionId(id)))
    }

    /// Terminal `id`, by the number its ledger gave it, while its shell runs.
    pub fn find(&self, id: SessionId) -> Option<Arc<Session>> {
        self.host.get(id)
    }

    /// Every terminal still running.
    pub fn list(&self) -> Vec<Arc<Session>> {
        self.host.list()
    }

    /// Opens a shell in `request.path` for `client`, or reattaches to the
    /// folder's own. A shell that will not start gives way to the others this
    /// machine has, and the answer says which ran and why. A new shell is
    /// kept as opened by the device `opened_by`.
    pub fn open(
        &self,
        client: ClientId,
        request: PtermOpenRequest,
        opened_by: Option<TerminalOpener>,
    ) -> std::result::Result<PtermOpened, String> {
        let folder = PathBuf::from(&request.path);
        if !folder.is_dir() {
            return Err(format!("{} is not a folder on this host.", request.path));
        }
        let key = request.path.to_lowercase();
        if !request.separate {
            let existing = lock(&self.by_folder)
                .get(&key)
                .and_then(|id| self.host.get(*id));
            if let Some(session) = existing {
                return Ok(PtermOpened {
                    id: u64::try_from(session.id().0).unwrap_or(0),
                    shell: session.name().to_owned(),
                    requested: None,
                    problem: None,
                });
            }
        }

        let wanted = request
            .shell
            .clone()
            .filter(|shell| !shell.trim().is_empty())
            .or_else(|| lock(&self.chosen).clone())
            .unwrap_or_else(|| self.default_shell());
        let size = TermSize::new(request.cols, request.rows);
        let spawn = |shell: &str| {
            let program = PathBuf::from(shell);
            let command = ShownCommand {
                // A terminal goes by the shell it runs.
                name: shell.to_owned(),
                args: shell_args(&program),
                program: program.into_os_string(),
                env: Vec::new(),
                folder: folder.clone(),
                size,
            };
            self.start(command, client, opened_by.clone())
        };
        let (session, shell, requested, problem) = match spawn(&wanted) {
            Ok(session) => (session, wanted, None, None),
            Err(first) => {
                let mut tried = Err(first.to_string());
                for other in self.alternatives_to(&wanted) {
                    if let Ok(session) = spawn(&other) {
                        tried = Ok((session, other));
                        break;
                    }
                }
                match tried {
                    Ok((session, other)) => {
                        let problem =
                            format!("{wanted} would not start ({first}), so {other} runs instead.");
                        (session, other, Some(wanted), Some(problem))
                    }
                    Err(why) => {
                        return Err(format!("No shell would start in {}: {why}", request.path));
                    }
                }
            }
        };
        if !request.separate {
            lock(&self.by_folder).insert(key, session.id());
        }
        Ok(PtermOpened {
            id: u64::try_from(session.id().0).unwrap_or(0),
            shell,
            requested,
            problem,
        })
    }

    /// Ends terminal `id`'s shell and everything it started. A terminal that
    /// has already ended is closed already.
    pub fn close(&self, id: u64) {
        if let Some(session) = self.get(id) {
            session.close();
        }
    }

    /// `client`'s view of terminal `id` is now this size.
    pub fn resize(
        &self,
        client: ClientId,
        id: u64,
        size: TermSize,
    ) -> std::result::Result<(), String> {
        self.get(id)
            .ok_or_else(|| format!("Terminal {id} is not open on this host."))?
            .resize(client, size)
            .map_err(|err| err.to_string())
    }

    /// Ends every terminal now, as stopping the host does.
    pub fn end_all(&self) {
        for session in self.host.list() {
            if let Err(err) = session.end_now() {
                log_line!("floti host: {err}");
            }
        }
    }

    /// Runs `command` in a terminal of its own for `client`, kept as opened by
    /// the device `opened_by`. It is no folder's own shell.
    pub fn start(
        &self,
        command: ShownCommand,
        client: ClientId,
        opened_by: Option<TerminalOpener>,
    ) -> Result<Arc<Session>> {
        let folder = command.folder.to_string_lossy().into_owned();
        let started_at_ms = now_ms();
        let (ended_by, opened_as) = opened_by
            .as_ref()
            .map(|device| kept_of(device, started_at_ms))
            .map_or((None, None), |(ended_by, how)| (ended_by, Some(how)));
        let session = self.host.start(StartSession {
            spec: LaunchSpec {
                args: command.args,
                program: command.program,
                cwd: command.folder,
                env: command.env,
                conversation_id: None,
                launch_folder: None,
            },
            name: command.name,
            size: command.size,
            client: Some(client),
            conversation_id: None,
            backend: BackendId::new("shell"),
            origin: Default::default(),
            opened_by: ended_by,
            opened_as,
        })?;
        self.tell_of(
            &session,
            About {
                folder,
                started_at_ms: Some(started_at_ms),
                opened_by,
            },
        );
        Ok(session)
    }

    /// The first shell found, or the user's own when none was.
    fn default_shell(&self) -> String {
        self.shells()
            .first()
            .map(|shell| shell.path.clone())
            .unwrap_or_else(|| self.fallback_shell())
    }

    /// `%COMSPEC%` where it is set, otherwise `$SHELL`, otherwise `/bin/sh`.
    fn fallback_shell(&self) -> String {
        ["COMSPEC", "SHELL"]
            .into_iter()
            .find_map(|name| {
                self.env
                    .iter()
                    .find(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
                    .map(|(_, value)| PathBuf::from(value))
                    .filter(|path| path.is_absolute())
            })
            .map_or_else(
                || "/bin/sh".to_owned(),
                |path| path.to_string_lossy().into_owned(),
            )
    }

    /// Every other shell to try, in detection order, when `wanted` will not
    /// start.
    fn alternatives_to(&self, wanted: &str) -> Vec<String> {
        let mut seen = vec![wanted.to_lowercase()];
        let mut others = Vec::new();
        for candidate in self
            .shells()
            .into_iter()
            .map(|shell| shell.path)
            .chain([self.fallback_shell()])
        {
            if seen.contains(&candidate.to_lowercase()) {
                continue;
            }
            seen.push(candidate.to_lowercase());
            others.push(candidate);
        }
        others
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::platform::process_tree;
    use crate::testkit::{PATIENCE, TestDirs};

    const A: ClientId = ClientId(1);

    fn terminals() -> Terminals {
        Terminals::new(
            std::env::vars_os().collect(),
            Arc::new(process_tree::Native),
        )
    }

    fn open(terminals: &Terminals, folder: &Path, separate: bool) -> PtermOpened {
        terminals
            .open(
                A,
                PtermOpenRequest {
                    path: folder.to_string_lossy().into_owned(),
                    cols: 80,
                    rows: 24,
                    shell: None,
                    separate,
                },
                None,
            )
            .expect("open a terminal")
    }

    #[test]
    fn a_resize_from_the_client_that_opened_it_lands_on_the_terminals_pty() {
        let dirs = TestDirs::new();
        let terminals = terminals();
        let opened = open(&terminals, &dirs.folder("a project"), false);
        terminals
            .resize(A, opened.id, TermSize::new(132, 41))
            .unwrap();
        let session = terminals.get(opened.id).unwrap();
        assert_eq!(session.pty_size(), Some(TermSize::new(132, 41)));
        assert_eq!(session.size(), TermSize::new(132, 41));
        terminals.end_all();
        assert!(
            session.wait_exit(PATIENCE).is_some(),
            "the terminal's shell did not end within {PATIENCE:?}"
        );
    }

    #[test]
    fn only_a_computers_terminal_is_kept_as_one_that_a_quit_ends() {
        let device = |phone| TerminalOpener {
            fingerprint: "SHA256:a device".to_owned(),
            name: "a device".to_owned(),
            phone,
        };
        let (ended_by, how) = kept_of(&device(false), 5);
        assert_eq!(ended_by.as_deref(), Some("SHA256:a device"));
        assert!(!how.phone);
        // A keeper that does not know how it was opened keeps the first alone.
        let (ended_by, how) = kept_of(&device(true), 5);
        assert_eq!(ended_by, None);
        assert_eq!(
            (how.fingerprint.as_str(), how.phone, how.at_ms),
            ("SHA256:a device", true, 5)
        );
    }

    #[test]
    fn each_terminal_is_told_of_from_its_start_to_its_end() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a project");
        let terminals = terminals();
        let changes = terminals.changes();
        assert!(terminals.describe().is_empty());
        let phone = TerminalOpener {
            fingerprint: "SHA256:a phone".to_owned(),
            name: "Pixel".to_owned(),
            phone: true,
        };
        let opened = terminals
            .open(
                A,
                PtermOpenRequest {
                    path: folder.to_string_lossy().into_owned(),
                    cols: 80,
                    rows: 24,
                    shell: None,
                    separate: false,
                },
                Some(phone.clone()),
            )
            .expect("open a terminal");
        assert!(changes.has_changed().unwrap());
        let described = terminals.describe();
        let [told] = described.as_slice() else {
            panic!("one terminal runs: {described:?}");
        };
        let session = terminals.get(opened.id).unwrap();
        assert_eq!(told.pid, session.pid());
        assert_eq!(told.terminal.id, opened.id);
        assert_eq!(told.terminal.folder, folder.to_string_lossy());
        assert_eq!(told.terminal.shell, opened.shell);
        assert_eq!(told.terminal.opened_by, Some(phone));
        assert!(told.terminal.started_at_ms.is_some());

        terminals.end_all();
        assert!(session.wait_exit(PATIENCE).is_some());
        assert!(terminals.describe().is_empty());
    }

    #[test]
    fn a_folder_has_one_shell_unless_a_separate_one_is_asked_for() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a project");
        let terminals = terminals();
        let first = open(&terminals, &folder, false);
        let again = open(&terminals, &folder, false);
        let own = open(&terminals, &folder, true);
        assert_eq!(again.id, first.id);
        assert_ne!(own.id, first.id);
        assert_eq!(terminals.list().len(), 2);
        terminals.end_all();
    }

    #[test]
    fn a_shell_that_will_not_start_gives_way_and_the_answer_says_so() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a project");
        let terminals = terminals();
        let missing = dirs.root().join("no such shell").join("gone.exe");
        let opened = terminals
            .open(
                A,
                PtermOpenRequest {
                    path: folder.to_string_lossy().into_owned(),
                    cols: 80,
                    rows: 24,
                    shell: Some(missing.to_string_lossy().into_owned()),
                    separate: true,
                },
                None,
            )
            .expect("another shell opens");
        assert_eq!(
            opened.requested.as_deref(),
            Some(missing.to_string_lossy().as_ref())
        );
        assert_ne!(opened.shell, missing.to_string_lossy());
        assert!(
            opened
                .problem
                .is_some_and(|problem| problem.contains("runs instead"))
        );
        terminals.end_all();
    }

    #[test]
    fn a_terminal_opens_in_the_chosen_shell_unless_its_open_names_one() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a project");
        let terminals = terminals();
        // A chosen shell that is not there shows in the answer as the one
        // asked for, beside the one that runs instead.
        let chosen = dirs.root().join("chosen shell").join("gone.exe");
        let chosen = chosen.to_string_lossy().into_owned();
        terminals.use_shell(Some(chosen.clone()));
        let first = open(&terminals, &folder, true);
        assert_eq!(first.requested.as_deref(), Some(chosen.as_str()));

        let named = dirs.root().join("named shell").join("gone.exe");
        let named = named.to_string_lossy().into_owned();
        let asked = terminals
            .open(
                A,
                PtermOpenRequest {
                    path: folder.to_string_lossy().into_owned(),
                    cols: 80,
                    rows: 24,
                    shell: Some(named.clone()),
                    separate: true,
                },
                None,
            )
            .expect("another shell opens");
        assert_eq!(asked.requested.as_deref(), Some(named.as_str()));

        // Cleared, or blank, the first shell found runs as asked.
        terminals.use_shell(Some("  ".to_owned()));
        let detected = open(&terminals, &folder, true);
        assert_eq!(detected.requested, None);
        terminals.end_all();
    }

    #[test]
    fn a_folder_that_is_not_there_is_refused_in_a_sentence() {
        let dirs = TestDirs::new();
        let err = terminals()
            .open(
                A,
                PtermOpenRequest {
                    path: dirs.root().join("gone").to_string_lossy().into_owned(),
                    cols: 80,
                    rows: 24,
                    shell: None,
                    separate: false,
                },
                None,
            )
            .unwrap_err();
        assert!(err.ends_with("is not a folder on this host."), "{err}");
    }
}
