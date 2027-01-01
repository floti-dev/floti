//! Running sessions: a program in a pty, its screen, and the clients
//! attached to it.
//!
//! A session's pty is held one of two ways. Run here, the program is in a
//! pty of this process, tied to its life, with two threads: one reads the pty
//! and hands every byte to the screen and to each attached client, under the
//! same lock an attach takes, so a client attaching gets the screen as of one
//! byte and the live output from the next, with nothing missing or repeated;
//! the other waits for the program to exit, then releases the pty, lets the
//! output drain, records the exit, tells the clients and drops the screen.
//! That is how the session keeper runs every program it holds.
//!
//! Run in the keeper, which is how the host runs them, the program's pty and
//! tree are the keeper's ([`crate::keeper`]), and outlive this process. The
//! keeper sends every byte the program writes, which reaches the screen and
//! the clients here the same way, and says when the program has ended; what
//! is typed, a resize and an ending go to the keeper.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::TerminalFollow;
use floti_protocol::message::{TerminalFillKind, TerminalPosition};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;

use super::env::{login_launch_env, session_env};
use super::ledger::{NewSessionRow, SessionId, SessionLedger, SessionOrigin};
use super::person::{Input, Sent, only_answers};
use super::report::{BlockedKind, Heard, ProgramStatus, ReportState, ReportedStatus};
use super::screen::{Screen, TermSize};
use super::sizes::Sizes;
use super::track::Track;
use super::turn_signs::TurnSigns;
use crate::agent::LaunchSpec;
use crate::agent::launch_folder::{read_report, remove_launch_folder, write_report};
use crate::keeper::{Held, HeldKind, Keeper, KeeperLink, KeptTerminal, Label, OpenedAs, StartPty};
use crate::platform::login_env::LoginEnv;
use crate::platform::process_tree::{Ending, ProcessTree};
use crate::{Error, Result};

/// How long a program has to end after it is asked politely, before its
/// whole tree is ended. Today's app gives the same.
pub const GRACE: Duration = Duration::from_millis(1500);

/// What a closed session's grace thread does: waits up to [`GRACE`] for the
/// program to exit (`exited_within`), and ends its tree outright (`force`)
/// when it has not. Apart from the waiting, so a test can step it.
pub(super) fn end_after_grace(exited_within: impl FnOnce(Duration) -> bool, force: impl FnOnce()) {
    if !exited_within(GRACE) {
        force();
    }
}

/// How long the output of a program that has exited may keep arriving
/// before the session is reported ended without the rest. A child that kept
/// the terminal open would otherwise hold the session open.
const DRAIN: Duration = Duration::from_secs(2);

/// How many of the last lines of text on a screen are handed on when its
/// session ends: what a command child's parent is told with its exit.
pub const LAST_LINES: usize = 40;

const READ_CHUNK: usize = 64 * 1024;

/// A request for the cursor's position (DSR 6), and the answer for an empty
/// screen.
const CURSOR_REQUEST: &[u8] = b"\x1b[6n";
const CURSOR_AT_START: &[u8] = b"\x1b[1;1R";

/// What a session whose keeper died is recorded as having ended with: the
/// host never learned how it ended.
const LOST_EXIT: SessionExit = SessionExit {
    code: 1,
    signal: None,
};

enum Opening {
    /// Too little output yet to tell whether it opens with the request.
    Pending,
    /// Settled; what is left is ordinary output.
    Done,
}

/// One client of the host, as the server numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientId(pub u64);

/// What an attached client is sent, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionOutput {
    /// Bytes the program wrote, exactly as the pty gave them.
    Data(Arc<[u8]>),
    /// The session now has this size: a client typed at another size.
    Resized(TermSize),
    /// From here on this client's terminal answers the program's queries, or
    /// no longer does. Only a client that follows the session is told.
    Answers(bool),
    /// The program exited. Nothing follows.
    Exited(SessionExit),
}

/// How a session's program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionExit {
    pub code: u32,
    /// The signal that ended it, where the OS reports one.
    pub signal: Option<String>,
}

/// What a client attaching to a session gets.
#[derive(Debug)]
pub struct Attachment {
    /// Bytes that draw the session's current screen in an empty terminal of
    /// `size`.
    pub redraw: Vec<u8>,
    /// The session's size when the screen was drawn.
    pub size: TermSize,
    /// Everything after the screen.
    pub output: UnboundedReceiver<SessionOutput>,
    /// What a client that follows the session is told beside it.
    pub view: Option<View>,
    /// Which attachment of the session it is, for [`Session::reattach`] and
    /// [`Session::detach_from`].
    pub number: u64,
}

/// What a client that follows a session is told as it attaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Where the terminal is once the redraw is applied.
    pub position: TerminalPosition,
    /// What the redraw is.
    pub fill: TerminalFillKind,
    /// The whole redraw as of `position`, when the redraw is the visible
    /// screen alone.
    pub history: Option<Vec<u8>>,
    /// Whether this client's terminal answers the program's queries.
    pub answers: bool,
}

/// How a client attaches.
#[derive(Debug, Clone, Default)]
pub struct Attaching {
    /// To watch only ([`Session::watch`]).
    pub watching: bool,
    /// It is a phone, which answers the program's queries only when told to,
    /// and is told to only when no computer is attached to type.
    pub phone: bool,
    /// It follows the session, and from where.
    pub follow: Option<TerminalFollow>,
}

/// A session to start.
#[derive(Debug, Clone)]
pub struct StartSession {
    /// What to run, from the session's agent backend.
    pub spec: LaunchSpec,
    /// The session's name.
    pub name: String,
    /// The starting client's terminal size.
    pub size: TermSize,
    /// The client that started it, whose size it has until another types.
    pub client: Option<ClientId>,
    /// The agent's own id for the conversation, when the launch chose one.
    pub conversation_id: Option<String>,
    /// The agent backend that composed `spec`, recorded in the row.
    pub backend: BackendId,
    /// Where the launch came from, recorded in the row.
    pub origin: SessionOrigin,
    /// The fingerprint of the device that started it, kept with it in the
    /// keeper so a host that took it back knows whose quit ends it.
    pub opened_by: Option<String>,
    /// How a plain terminal was opened, kept with it the same way.
    pub opened_as: Option<OpenedAs>,
}

/// The sessions running on this host.
#[derive(Clone)]
pub struct SessionHost {
    shared: Arc<Shared>,
}

struct Shared {
    inherited_env: Vec<(OsString, OsString)>,
    /// The user's login shell's variables, which every launch carries once
    /// [`SessionHost::use_login_env`] has named them.
    login_env: OnceLock<LoginEnv>,
    ledger: Arc<dyn SessionLedger>,
    spawner: Spawner,
    sessions: Mutex<BTreeMap<SessionId, Arc<Session>>>,
    /// Told whenever a session's reported status changes.
    status_watchers: Mutex<Vec<StatusWatcher>>,
    /// Told whenever a program changes its terminal's title.
    title_watcher: OnceLock<StatusWatcher>,
}

type StatusWatcher = Box<dyn Fn() + Send + Sync>;

impl Shared {
    fn status_changed(&self) {
        for watcher in lock(&self.status_watchers).iter() {
            watcher();
        }
    }
}

/// Where a host's programs run.
enum Spawner {
    /// In ptys of this process, each tree ended through `tree` and tied to
    /// this process's life.
    Here(Arc<dyn ProcessTree + Send + Sync>),
    /// In the session keeper, labelled as `kind`.
    Keeper { keeper: Arc<Keeper>, kind: HeldKind },
}

impl SessionHost {
    /// A host whose sessions run in this process, inherit `inherited_env`
    /// (the host's own environment, less what [`session_env`] removes),
    /// record themselves in `ledger` and are ended through `tree`.
    pub fn new(
        inherited_env: Vec<(OsString, OsString)>,
        ledger: Arc<dyn SessionLedger>,
        tree: Arc<dyn ProcessTree + Send + Sync>,
    ) -> Self {
        Self::with(inherited_env, ledger, Spawner::Here(tree))
    }

    /// A host whose sessions run in `keeper`, labelled as `kind`, and record
    /// themselves in `ledger`. Their environment is the keeper's own, which
    /// is the one `keeper` was made with.
    pub fn kept(ledger: Arc<dyn SessionLedger>, keeper: Arc<Keeper>, kind: HeldKind) -> Self {
        Self::with(Vec::new(), ledger, Spawner::Keeper { keeper, kind })
    }

    fn with(
        inherited_env: Vec<(OsString, OsString)>,
        ledger: Arc<dyn SessionLedger>,
        spawner: Spawner,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                inherited_env,
                login_env: OnceLock::new(),
                ledger,
                spawner,
                sessions: Mutex::new(BTreeMap::new()),
                status_watchers: Mutex::new(Vec::new()),
                title_watcher: OnceLock::new(),
            }),
        }
    }

    /// Every program started from now on carries `login`'s variables
    /// ahead of its launch's own ([`login_launch_env`]), wherever it runs: a
    /// start waits while they are being read, never past their bound, and
    /// nothing else waits for them. Asking again changes nothing.
    pub fn use_login_env(&self, login: LoginEnv) {
        let _ = self.shared.login_env.set(login);
    }

    /// `request` with the login shell's variables in its launch's.
    fn with_login_env(&self, mut request: StartSession) -> StartSession {
        if let Some(login) = self.shared.login_env.get().and_then(LoginEnv::wait) {
            let extra = std::mem::take(&mut request.spec.env);
            request.spec.env = login_launch_env(Some(&login), extra);
        }
        request
    }

    /// Calls `watcher` each time a session's reported status changes, from
    /// the thread that read the report. It must not block.
    pub fn on_status_change(&self, watcher: impl Fn() + Send + Sync + 'static) {
        lock(&self.shared.status_watchers).push(Box::new(watcher));
    }

    /// Calls `watcher` each time a program changes its terminal's title, as
    /// [`Self::on_status_change`] does. Only the first given is kept.
    pub fn on_title_change(&self, watcher: impl Fn() + Send + Sync + 'static) {
        let _ = self.shared.title_watcher.set(Box::new(watcher));
    }

    /// Tells the status watchers that something a session's status read is
    /// judged against has moved though no program reported anything, such as
    /// a child's report to its parent, which its card shows.
    pub fn status_moved(&self) {
        self.shared.status_changed();
    }

    /// Starts a session: its program in a new pty in its folder, its row
    /// written once it has spawned.
    pub fn start(&self, request: StartSession) -> Result<Arc<Session>> {
        let request = self.with_login_env(request);
        match &self.shared.spawner {
            Spawner::Here(tree) => self
                .start_here(request, Arc::clone(tree), None)
                .map(|(session, _)| session),
            Spawner::Keeper { keeper, kind } => self.start_kept(request, keeper, *kind),
        }
    }

    /// Starts a session here with `client` attached from its first byte, so
    /// that client is sent everything the program writes and no screen.
    pub fn start_attached(
        &self,
        request: StartSession,
        client: ClientId,
    ) -> Result<(Arc<Session>, Attachment)> {
        let Spawner::Here(tree) = &self.shared.spawner else {
            return Err(Error::Refused(
                "Sessions held by the session keeper are attached through it.".to_owned(),
            ));
        };
        let request = self.with_login_env(request);
        let (session, attachment) = self.start_here(request, Arc::clone(tree), Some(client))?;
        let attachment = attachment.ok_or_else(|| {
            Error::Refused(format!("Session {} could not be attached.", session.id))
        })?;
        Ok((session, attachment))
    }

    /// Takes back a program the keeper held when this host started: a
    /// session, or a plain terminal, running under the id its label gives,
    /// with the screen the keeper drew and its output from then on. Its status
    /// is the keeper's, which read on while no host was there, or for a keeper
    /// that tells none the one the last host kept.
    pub fn adopt(&self, held: Held, label: &Label) -> Result<Arc<Session>> {
        let Spawner::Keeper { keeper, .. } = &self.shared.spawner else {
            return Err(Error::Refused(
                "Only sessions run in the session keeper are taken back.".to_owned(),
            ));
        };
        let link = keeper.link()?;
        let mut screen = Screen::new(held.size);
        screen.feed(&held.redraw);
        screen.set_title(held.title.as_deref());
        let status = held
            .status
            .or_else(|| read_report(label.launch_folder.as_deref()?));
        let session = Arc::new(Session {
            id: SessionId(label.id),
            pid: held.pid,
            name: label.name.clone(),
            host: Arc::downgrade(&self.shared),
            ender: Ender::Kept {
                link: Arc::clone(&link),
                handle: held.handle,
            },
            launch_folder: label.launch_folder.clone(),
            last_words: OnceLock::new(),
            state: Mutex::new(State {
                screen: Some(screen),
                clients: BTreeMap::new(),
                size: held.size,
                sizes: Sizes::started(None, held.size),
                exit: None,
                status: ProgramStatus::from_kept(status, now_ms()),
                opening: None,
                track: Track::new(),
                attached: 0,
            }),
            ended: Condvar::new(),
            typed: watch::Sender::new(0),
            touched: Mutex::default(),
            person_typed: AtomicU64::new(0),
            wrote: AtomicU64::new(0),
            given_turn: AtomicU64::new(0),
            turn_signs: TurnSigns::default(),
            ending: AtomicBool::new(false),
            pty: Mutex::new(Some(Pty::Kept {
                link: Arc::clone(&link),
                handle: held.handle,
            })),
        });
        lock(&self.shared.sessions).insert(session.id, Arc::clone(&session));
        link.route(held.handle, kept_terminal(&session));
        Ok(session)
    }

    fn start_here(
        &self,
        request: StartSession,
        tree: Arc<dyn ProcessTree + Send + Sync>,
        attach: Option<ClientId>,
    ) -> Result<(Arc<Session>, Option<Attachment>)> {
        let StartSession {
            spec,
            name,
            size,
            client,
            conversation_id,
            backend,
            origin,
            opened_by: _,
            opened_as: _,
        } = request;
        let program = spec.program.to_string_lossy().into_owned();
        let launch_folder = spec.launch_folder.clone();

        let pair = native_pty_system()
            .openpty(pty_size(size))
            .map_err(|err| Error::io("open a pty", io::Error::other(err)))?;
        let mut command = CommandBuilder::new(&spec.program);
        command.args(&spec.args);
        command.cwd(&spec.cwd);
        command.env_clear();
        for (key, value) in session_env(
            self.shared.inherited_env.iter().cloned(),
            spec.env.iter().cloned(),
        ) {
            command.env(key, value);
        }
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|err| Error::io(format!("start {program}"), io::Error::other(err)))?;
        // The program holds the terminal's other end now; the host keeps only
        // its own, so the output ends when the program's side closes.
        drop(pair.slave);
        let master = pair.master;
        let pid = child.process_id().unwrap_or(0);
        let tied = TiedTree::new(Arc::clone(&tree), pid);

        let opened = master
            .try_clone_reader()
            .and_then(|reader| Ok((reader, master.take_writer()?)))
            .map_err(|err| Error::io("open the session's pty", io::Error::other(err)));
        let (reader, writer) = match opened {
            Ok(ends) => ends,
            Err(err) => {
                let _ = child.kill();
                return Err(err);
            }
        };

        let row = new_row(&spec, name.clone(), conversation_id, backend, origin);
        let id = match self.shared.ledger.started(&row) {
            Ok(id) => id,
            Err(err) => {
                let _ = tree.end_tree(pid, Ending::Forced);
                let _ = child.kill();
                return Err(err);
            }
        };

        let session = Arc::new(Session {
            id,
            pid,
            name,
            host: Arc::downgrade(&self.shared),
            ender: Ender::Here(Arc::clone(&tree)),
            launch_folder,
            last_words: OnceLock::new(),
            state: Mutex::new(State {
                screen: Some(Screen::new(size)),
                clients: BTreeMap::new(),
                size,
                sizes: Sizes::started(client, size),
                exit: None,
                status: ProgramStatus::default(),
                opening: Some(Vec::new()),
                track: Track::new(),
                attached: 0,
            }),
            ended: Condvar::new(),
            typed: watch::Sender::new(0),
            touched: Mutex::default(),
            person_typed: AtomicU64::new(0),
            wrote: AtomicU64::new(0),
            given_turn: AtomicU64::new(0),
            turn_signs: TurnSigns::default(),
            ending: AtomicBool::new(false),
            pty: Mutex::new(Some(Pty::Here { master, writer })),
        });
        // Before the output thread starts: a client attached here misses
        // nothing the program writes.
        let attachment = match attach {
            Some(client) => Some(session.attach(client, size)?),
            None => None,
        };
        lock(&self.shared.sessions).insert(id, Arc::clone(&session));

        let (drained_tx, drained) = mpsc::channel();
        let output = Arc::clone(&session);
        spawn_thread(format!("session {id} output"), move || {
            output.read_output(reader);
            let _ = drained_tx.send(());
        })?;
        let waiting = Arc::clone(&session);
        spawn_thread(format!("session {id} exit"), move || {
            let waited = child.wait();
            drop(tied);
            let exit = match waited {
                Ok(status) => SessionExit {
                    code: status.exit_code(),
                    signal: status.signal().map(str::to_owned),
                },
                Err(_) => SessionExit {
                    code: 1,
                    signal: None,
                },
            };
            waiting.finish(exit, Some(&drained), Finish::Exited);
        })?;
        Ok((session, attachment))
    }

    /// Starts a session in the keeper: the keeper spawns it, then its row is
    /// written and the keeper is told what it is.
    fn start_kept(
        &self,
        request: StartSession,
        keeper: &Keeper,
        kind: HeldKind,
    ) -> Result<Arc<Session>> {
        let StartSession {
            spec,
            name,
            size,
            client,
            conversation_id,
            backend,
            origin,
            opened_by,
            opened_as,
        } = request;
        let link = keeper.link()?;
        let (handle, pid) = link.start(StartPty {
            program: spec.program.clone(),
            args: spec.args.clone(),
            cwd: spec.cwd.clone(),
            env: spec.env.clone(),
            size,
        })?;
        let row = new_row(&spec, name.clone(), conversation_id, backend, origin);
        let id = match self.shared.ledger.started(&row) {
            Ok(id) => id,
            Err(err) => {
                link.discard(handle);
                return Err(err);
            }
        };
        // A keeper that has gone takes the program with it, which routing it
        // below then reports as lost.
        if let Err(err) = link.label(
            handle,
            Label {
                kind,
                id: id.0,
                name: name.clone(),
                cwd: spec.cwd.clone(),
                launch_folder: spec.launch_folder.clone(),
                opened_by,
                opened_as,
            },
        ) {
            log_line!("floti host: {err}");
        }
        let session = Arc::new(Session {
            id,
            pid,
            name,
            host: Arc::downgrade(&self.shared),
            ender: Ender::Kept {
                link: Arc::clone(&link),
                handle,
            },
            launch_folder: spec.launch_folder,
            last_words: OnceLock::new(),
            state: Mutex::new(State {
                screen: Some(Screen::new(size)),
                clients: BTreeMap::new(),
                size,
                sizes: Sizes::started(client, size),
                exit: None,
                status: ProgramStatus::default(),
                // The keeper answers a request that opens the output.
                opening: None,
                track: Track::new(),
                attached: 0,
            }),
            ended: Condvar::new(),
            typed: watch::Sender::new(0),
            touched: Mutex::default(),
            person_typed: AtomicU64::new(0),
            wrote: AtomicU64::new(0),
            given_turn: AtomicU64::new(0),
            turn_signs: TurnSigns::default(),
            ending: AtomicBool::new(false),
            pty: Mutex::new(Some(Pty::Kept {
                link: Arc::clone(&link),
                handle,
            })),
        });
        lock(&self.shared.sessions).insert(id, Arc::clone(&session));
        link.route(handle, kept_terminal(&session));
        Ok(session)
    }

    /// The session `id`, while it runs.
    pub fn get(&self, id: SessionId) -> Option<Arc<Session>> {
        lock(&self.shared.sessions).get(&id).cloned()
    }

    /// Every running session, oldest first.
    pub fn list(&self) -> Vec<Arc<Session>> {
        lock(&self.shared.sessions).values().cloned().collect()
    }
}

/// The row a new session's spawn writes.
fn new_row(
    spec: &LaunchSpec,
    name: String,
    conversation_id: Option<String>,
    backend: BackendId,
    origin: SessionOrigin,
) -> NewSessionRow {
    // A command child's row names the shell its line ran through ahead of the
    // arguments, so a client can say which one the user's shell was; every
    // other session's argv is its arguments alone.
    let program = origin
        .parent
        .as_ref()
        .is_some_and(|parent| parent.command.is_some())
        .then(|| spec.program.to_string_lossy().into_owned());
    NewSessionRow {
        name,
        cwd: spec.cwd.clone(),
        argv: program
            .into_iter()
            .chain(
                spec.args
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned()),
            )
            .collect(),
        conversation_id,
        backend,
        origin,
    }
}

fn kept_terminal(session: &Arc<Session>) -> Weak<dyn KeptTerminal> {
    let terminal: Arc<dyn KeptTerminal> = Arc::clone(session) as Arc<dyn KeptTerminal>;
    Arc::downgrade(&terminal)
}

/// A program the host started, its tree tied to the host's life
/// ([`ProcessTree::tie_tree`]) until this is dropped: once the program has
/// been reaped, or its start has failed.
struct TiedTree {
    tree: Arc<dyn ProcessTree + Send + Sync>,
    pid: u32,
}

impl TiedTree {
    fn new(tree: Arc<dyn ProcessTree + Send + Sync>, pid: u32) -> Self {
        tree.tie_tree(pid);
        Self { tree, pid }
    }
}

impl Drop for TiedTree {
    fn drop(&mut self) {
        self.tree.untie_tree(self.pid);
    }
}

/// What was sent into a session for as long as it has run in this host: by a
/// person from any client, keys and the mouse alike, and by anyone. Unlike
/// [`Session::person_typed_after`], nothing spends it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Touched {
    /// How many times a person did.
    pub count: u64,
    /// The last time a person did, in milliseconds since the epoch.
    pub at_ms: Option<u64>,
    /// The last time anyone did, what the host types itself included.
    pub input_at_ms: Option<u64>,
}

/// Whether what the host types for a queued message may follow what a person
/// has typed since the session's last turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Anybody,
    /// Not what they typed after this moment, in milliseconds since the epoch
    /// ([`Session::person_typed_after`]).
    NobodyAfter(u64),
}

/// One running session.
pub struct Session {
    id: SessionId,
    pid: u32,
    name: String,
    /// The sessions it is one of, which it leaves when it ends.
    host: Weak<Shared>,
    /// How its tree is ended.
    ender: Ender,
    /// The launch's own folder, removed when the session ends.
    launch_folder: Option<PathBuf>,
    /// What Floti says below its program's last output, where Floti ended it
    /// for a reason of its own ([`Session::close_saying`]).
    last_words: OnceLock<String>,
    state: Mutex<State>,
    ended: Condvar,
    /// Counts the times a client has typed into it, so a wait on news can end
    /// at once when a person does.
    typed: watch::Sender<u64>,
    /// What a person has sent into it. Set holding `pty` only.
    touched: Mutex<Touched>,
    /// When a client last typed into it since its last turn ended, in
    /// milliseconds since the epoch, or 0 when none has
    /// ([`Session::person_typed_after`]). Only [`Session::input`] sets it.
    person_typed: AtomicU64,
    /// When its program last wrote, in milliseconds since the epoch, or 0.
    wrote: AtomicU64,
    /// When the host began typing a parent's message into it, in milliseconds
    /// since the epoch, until the turn that message gave it has ended; 0 when
    /// none is in hand ([`Session::given_a_turn`]).
    given_turn: AtomicU64,
    /// What the passes have seen of its turns ([`Session::turn_signs`]).
    turn_signs: TurnSigns,
    /// Its end has begun ([`Session::takes_messages`]).
    ending: AtomicBool,
    /// Taken when the session is closed or its program exits. Lock order:
    /// `state`, then `pty`.
    pty: Mutex<Option<Pty>>,
}

/// Who ends a session's tree.
enum Ender {
    /// This process, through the OS.
    Here(Arc<dyn ProcessTree + Send + Sync>),
    /// The keeper that holds it.
    Kept { link: Arc<KeeperLink>, handle: u64 },
}

/// A session's way to its terminal.
enum Pty {
    Here {
        master: Box<dyn MasterPty + Send>,
        writer: Box<dyn Write + Send>,
    },
    Kept {
        link: Arc<KeeperLink>,
        handle: u64,
    },
}

impl Pty {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::Here { writer, .. } => writer.write_all(bytes).and_then(|()| writer.flush()),
            Self::Kept { link, handle } => link.input(*handle, bytes),
        }
    }

    fn resize(&self, size: TermSize) -> io::Result<()> {
        match self {
            Self::Here { master, .. } => master.resize(pty_size(size)).map_err(io::Error::other),
            Self::Kept { link, handle } => link.resize(*handle, size),
        }
    }
}

/// How a session came to an end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Finish {
    /// Its program exited.
    Exited,
    /// Its keeper died, taking it along, and how it ended is not known.
    Lost,
}

struct State {
    /// Dropped when the program exits.
    screen: Option<Screen>,
    clients: BTreeMap<ClientId, Attached>,
    size: TermSize,
    /// Which client's size it has, and whose it returns to.
    sizes: Sizes,
    exit: Option<SessionExit>,
    /// What the program last reported about itself; cleared when it exits.
    status: ProgramStatus,
    /// The output so far, until it is known whether it opens with a cursor
    /// position request ([`Session::opening_request`]).
    opening: Option<Vec<u8>>,
    /// Where its output stands, for the clients that follow it.
    track: Track,
    /// Counts the clients attached, to tell which was first.
    attached: u64,
}

struct Attached {
    /// Its attachment's ([`Attachment::number`]).
    number: u64,
    output: UnboundedSender<SessionOutput>,
    /// Attached to watch: its input and the size its terminal reports reach
    /// nothing. It may still ask for one ([`Session::take_size`]).
    watching: bool,
    phone: bool,
    /// How it follows the session, less where from.
    follow: Option<TerminalFollow>,
    /// Which to attach it was, of the clients attached now: one that turns
    /// from watching to typing comes after those that type already.
    order: u64,
    /// When a person last typed through it, on the same count as `order`, of
    /// a computer that does not follow the session; 0 for never.
    typed: u64,
    /// Whether its terminal is the one that answers the program's queries.
    answers: bool,
    /// What it sends, judged as it comes.
    input: Input,
}

impl Attached {
    /// Whether its terminal answers the program though another's does: a
    /// computer attached to type that does not follow the session is never
    /// told which, so what it answers goes no further.
    fn answers_unasked(&self) -> bool {
        !self.watching && !self.phone && self.follow.is_none() && !self.answers
    }
}

/// The one client whose terminal answers what the program asks of its
/// terminal: two answers would be read as keys typed. Only one attached to
/// type can answer. A computer comes before a phone, and the first attached
/// before the others. A client that does not follow is never told, so a
/// computer that does not answers by itself, as each does, and comes before
/// all, the one a person typed on last first ([`Attached::answers_unasked`]
/// stops the others); a phone that does not answers nothing, and is passed
/// over.
fn answerer(clients: &BTreeMap<ClientId, Attached>) -> Option<ClientId> {
    clients
        .iter()
        .filter(|(_, client)| !client.watching && (!client.phone || client.follow.is_some()))
        .min_by_key(|(_, client)| {
            (
                client.phone,
                client.follow.is_some(),
                Reverse(client.typed),
                client.order,
            )
        })
        .map(|(id, _)| *id)
}

/// Settles which client answers, telling those that follow and find it
/// changed, but for `attaching`, whose attachment says it.
fn settle_answerer(clients: &mut BTreeMap<ClientId, Attached>, attaching: Option<ClientId>) {
    let named = answerer(clients);
    for (id, client) in clients {
        let answers = named == Some(*id);
        if client.answers != answers {
            client.answers = answers;
            if client.follow.is_some() && attaching != Some(*id) {
                // One that has stopped listening is let go of by the next
                // output.
                let _ = client.output.send(SessionOutput::Answers(answers));
            }
        }
    }
}

impl Session {
    pub fn id(&self) -> SessionId {
        self.id
    }

    /// The program's process id.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The launch's own folder, where `floti hook` writes the session's
    /// status, when it has one.
    pub fn launch_folder(&self) -> Option<&std::path::Path> {
        self.launch_folder.as_deref()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The title its program gave the terminal, while it runs.
    pub fn title(&self) -> Option<String> {
        lock(&self.state).screen.as_ref().and_then(Screen::title)
    }

    /// Moves whenever its program writes or its size changes.
    pub fn written(&self) -> u64 {
        lock(&self.state).track.offset()
    }

    /// Whether what `client`'s terminal answers the program with reaches it.
    #[cfg(test)]
    pub(super) fn takes_answers_of(&self, client: ClientId) -> bool {
        let state = lock(&self.state);
        let attached = state.clients.get(&client);
        attached.is_some_and(|attached| attached.answers && !attached.answers_unasked())
    }

    /// The size of the session's pty and screen.
    pub fn size(&self) -> TermSize {
        lock(&self.state).size
    }

    /// How the program ended, once it has.
    pub fn exit(&self) -> Option<SessionExit> {
        lock(&self.state).exit.clone()
    }

    /// The status its program last reported (OSC 7501), while it runs and
    /// until it clears it. A session taken back after a host restart has the
    /// one it had, where a keeper or the last host kept it.
    pub fn reported_status(&self) -> Option<ReportedStatus> {
        lock(&self.state).status.current().cloned()
    }

    /// [`Self::reported_status`] with [`ProgramStatus::heard`] as of it.
    pub fn report_heard(&self) -> (Option<ReportedStatus>, Heard) {
        let state = lock(&self.state);
        (state.status.current().cloned(), state.status.heard())
    }

    /// Lets go what a program in a plain terminal reported, that program
    /// having ended while its shell runs on ([`ProgramStatus::forget`]).
    pub fn forget_report(&self, heard: Heard) {
        lock(&self.state).status.forget(heard);
    }

    /// Whether the session has let go of its pty and its screen.
    pub fn released(&self) -> bool {
        lock(&self.state).screen.is_none() && lock(&self.pty).is_none()
    }

    /// Attaches `client`, whose terminal is `size`: it is sent the current
    /// screen, then everything after it. Attaching again replaces the
    /// earlier attachment. Attaching does not resize the session; typing
    /// does, and so does a terminal reporting its size before anyone has
    /// typed ([`Session::resize`]).
    pub fn attach(&self, client: ClientId, size: TermSize) -> Result<Attachment> {
        self.attach_sized(client, size, Attaching::default())
    }

    /// Attaches `client` to watch only: it is sent the current screen and
    /// everything after it, at the session's own size, and nothing it sends
    /// reaches the program. Its keys are dropped, it never becomes the one
    /// that typed last, and a size it reports changes nothing; only one it
    /// asks for does ([`Session::take_size`]). Attaching `client` any other
    /// way replaces this, as attaching again always does.
    pub fn watch(&self, client: ClientId) -> Result<Attachment> {
        self.attach_as(
            client,
            Attaching {
                watching: true,
                ..Attaching::default()
            },
        )
    }

    /// Attaches `client` in the way `how` says, at the session's own size.
    ///
    /// One that follows is sent what it missed in place of the screen when it
    /// says where it stood and that is all known, and otherwise the screen,
    /// with its history after it when it asks for that.
    pub fn attach_as(&self, client: ClientId, how: Attaching) -> Result<Attachment> {
        let size = self.size();
        self.attach_sized(client, size, how)
    }

    /// Attaches `client` afresh the way it is attached now: a watcher stays
    /// one, anyone else is attached to type. For a stream that fell behind
    /// and is caught up. `None`, changing nothing, once attachment `number`
    /// has been replaced: what the session sends is the newer one's.
    pub fn reattach(&self, client: ClientId, number: u64) -> Result<Option<Attachment>> {
        let how = {
            let state = lock(&self.state);
            if state.screen.is_none() {
                return Err(self.has_ended());
            }
            let Some(attached) = state
                .clients
                .get(&client)
                .filter(|attached| attached.number == number)
            else {
                return Ok(None);
            };
            Attaching {
                watching: attached.watching,
                phone: attached.phone,
                follow: attached.follow.clone(),
            }
        };
        self.attach_as(client, how).map(Some)
    }

    fn attach_sized(&self, client: ClientId, size: TermSize, how: Attaching) -> Result<Attachment> {
        let Attaching {
            watching,
            phone,
            follow,
        } = how;
        let mut state = lock(&self.state);
        if state.screen.is_none() {
            return Err(self.has_ended());
        }
        if watching {
            // One that typed and only watches now has no terminal here.
            state.sizes.detach(client);
            self.settle_size(&mut state)?;
        } else {
            state.sizes.attach(client, size);
        }
        let state = &mut *state;
        let Some(screen) = state.screen.as_mut() else {
            return Err(self.has_ended());
        };
        let missed = follow
            .as_ref()
            .and_then(|follow| follow.from.as_ref())
            .and_then(|from| state.track.since(from));
        let screen_first = follow.as_ref().is_some_and(|follow| follow.screen_first);
        let (fill, redraw, history) = match missed {
            Some(missed) => (TerminalFillKind::Missed, missed, None),
            None => match screen_first.then(|| screen.redraw_screen()).flatten() {
                Some(visible) => (TerminalFillKind::Screen, visible, Some(screen.redraw())),
                None => (TerminalFillKind::Whole, screen.redraw(), None),
            },
        };
        state.attached += 1;
        let (order, typed) = state
            .clients
            .get(&client)
            .filter(|attached| attached.watching == watching)
            .map_or((state.attached, 0), |attached| {
                (attached.order, attached.typed)
            });
        let (output, receiver) = unbounded_channel();
        let follows = follow.is_some();
        let number = state.attached;
        state.clients.insert(
            client,
            Attached {
                number,
                output,
                watching,
                phone,
                // Where it stood is said once, as it attaches.
                follow: follow.map(|follow| TerminalFollow {
                    from: None,
                    ..follow
                }),
                order,
                typed: if follows { 0 } else { typed },
                answers: false,
                input: Input::default(),
            },
        );
        settle_answerer(&mut state.clients, Some(client));
        let view = follows.then(|| {
            state.track.keep();
            View {
                position: state.track.position(),
                fill,
                history,
                answers: state
                    .clients
                    .get(&client)
                    .is_some_and(|attached| attached.answers),
            }
        });
        Ok(Attachment {
            redraw,
            size: state.size,
            output: receiver,
            view,
            number,
        })
    }

    /// Detaches `client`. The session runs on. A client that typed last and
    /// leaves is no longer the one whose size the session keeps: it returns
    /// to the size of the client that has it next. A window that reconnects is
    /// a new client, and where no other attached has typed, its size is
    /// applied before it types. A size `client` asked for stands until its
    /// connection ends ([`Session::client_left`]), since it may be opening its
    /// stream again.
    pub fn detach(&self, client: ClientId) {
        let mut state = lock(&self.state);
        state.clients.remove(&client);
        settle_answerer(&mut state.clients, None);
        state.sizes.detach(client);
        self.settle_size_or_log(&mut state);
    }

    /// [`Self::detach`] for the end of attachment `number` of `client`'s:
    /// nothing once a newer one has replaced it.
    pub fn detach_from(&self, client: ClientId, number: u64) {
        let current = lock(&self.state)
            .clients
            .get(&client)
            .is_some_and(|attached| attached.number == number);
        if current {
            self.detach(client);
        }
    }

    /// `client`'s connection ended: it is detached, and a size it asked for
    /// is given back.
    pub fn client_left(&self, client: ClientId) {
        let mut state = lock(&self.state);
        state.clients.remove(&client);
        settle_answerer(&mut state.clients, None);
        state.sizes.leave(client);
        self.settle_size_or_log(&mut state);
    }

    /// The session takes `size` for `client`, which may only be watching and
    /// need not have typed, until it gives it back ([`Session::give_size`]),
    /// its connection ends or a person types through another client. Asked
    /// again, it takes the new size. It is the size of that client's own
    /// terminal here too. Nothing is typed into the program. `others` are the
    /// other connections of `client`'s device, whose say in the size ends.
    pub fn take_size(&self, client: ClientId, size: TermSize, others: &[ClientId]) -> Result<()> {
        let mut state = lock(&self.state);
        if state.exit.is_some() {
            return Err(self.has_ended());
        }
        state.sizes.ask(client, size, others);
        self.settle_size(&mut state)
    }

    /// Ends what `client` asked for with [`Session::take_size`]: the session
    /// returns to the size of the client that has it otherwise, or keeps the
    /// one it has when there is none. The say of `others`, the other
    /// connections of `client`'s device, ends with it.
    pub fn give_size(&self, client: ClientId, others: &[ClientId]) -> Result<()> {
        let mut state = lock(&self.state);
        state.sizes.give_back(client, others);
        self.settle_size(&mut state)
    }

    /// `client`'s terminal is now `size`. The session takes it when that
    /// client is the one that typed last, or when nobody has typed yet: a
    /// session no client started (a child an agent started, one taken back
    /// from the keeper) has no size of a client's, and the terminal that
    /// reports one first is the one its program is laid out for. While
    /// another client has asked for the session's size, it is only noted, for
    /// when the session returns to it.
    pub fn resize(&self, client: ClientId, size: TermSize) -> Result<()> {
        let mut state = lock(&self.state);
        if state
            .clients
            .get(&client)
            .is_some_and(|attached| attached.watching)
        {
            return Ok(());
        }
        if state.sizes.report(client, size) {
            self.apply_size(&mut state, size)?;
        }
        Ok(())
    }

    /// Sends the keys `client` typed to the program, first giving the
    /// session that client's size. What its terminal answers the program with
    /// by itself leaves a size another client asked for as it is, and a
    /// phone's takes no size at all: looking at a session on a phone never
    /// resizes it. A second computer's answer to the program is left out
    /// ([`Attached::answers_unasked`]).
    pub fn input(&self, client: ClientId, bytes: &[u8]) -> Result<()> {
        self.input_through(client, None, bytes)
    }

    /// [`Self::input`], through attachment `number` of `client`'s: nothing
    /// once a newer one has replaced it, which may type where it only watched,
    /// and nothing after that newer one has gone either.
    pub fn input_from(&self, client: ClientId, number: u64, bytes: &[u8]) -> Result<()> {
        self.input_through(client, Some(number), bytes)
    }

    fn input_through(&self, client: ClientId, number: Option<u64>, bytes: &[u8]) -> Result<()> {
        let Sent { person, mouse, .. } = {
            let mut state = lock(&self.state);
            let attached = state.clients.get_mut(&client);
            let current = attached.as_ref().map(|attached| attached.number);
            if number.is_some() && number != current {
                return match state.exit {
                    Some(_) => Err(self.has_ended()),
                    None => Ok(()),
                };
            }
            let (dropped, phone, sent) = match attached {
                Some(attached) => (
                    attached.watching || (only_answers(bytes) && attached.answers_unasked()),
                    attached.phone,
                    attached.input.judge(bytes),
                ),
                None => (false, false, Input::default().judge(bytes)),
            };
            if sent.person {
                self.person_typed.store(now_ms().max(1), Ordering::SeqCst);
            }
            if state.exit.is_some() {
                return Err(self.has_ended());
            }
            if dropped {
                return Ok(());
            }
            // Before it is written, so that what it starts starts after.
            if bytes.iter().any(|byte| matches!(byte, b'\r' | b'\n')) {
                state.status.entered(now_ms());
            }
            // What may yet be a phone's answer takes no size before it is
            // known to be a key.
            let counts = !phone || (sent.person && !sent.unsure);
            if counts && state.sizes.typed(client, sent.person) {
                self.settle_size(&mut state)?;
            }
            let state = &mut *state;
            if sent.person
                && !phone
                && let Some(attached) = state.clients.get_mut(&client)
                && attached.follow.is_none()
            {
                state.attached += 1;
                attached.typed = state.attached;
                settle_answerer(&mut state.clients, None);
            }
            sent
        };
        let mut pty = lock(&self.pty);
        let pty = pty.as_mut().ok_or_else(|| self.has_ended())?;
        let written = pty.write(bytes);
        if person || mouse {
            // Timed once it is in, and counted even where it may not be.
            let mut touched = lock(&self.touched);
            touched.count += 1;
            touched.at_ms = Some(now_ms());
            touched.input_at_ms = touched.at_ms;
        }
        written.map_err(|err| Error::io(format!("type into session {}", self.id), err))?;
        if person {
            self.typed.send_modify(|typed| *typed += 1);
        }
        Ok(())
    }

    /// Sends `bytes` to the program as a parent's turn for it, which no
    /// client types: the session keeps the size it has, and it does not count
    /// as a person typing ([`Session::typing`]), so a wait of the child's own
    /// is not cut short by what its parent sent. Only the delivery of queued
    /// messages and the stop key a client asks for
    /// (`server/hosted/children/send.rs`) call it.
    ///
    /// Whether it was sent: with [`Over::NobodyAfter`] it is not once a person
    /// has typed after its moment, and nothing of theirs comes between that
    /// look and the bytes.
    pub fn type_for_parent(&self, bytes: &[u8], over: Over) -> Result<bool> {
        if lock(&self.state).exit.is_some() {
            return Err(self.has_ended());
        }
        let mut pty = lock(&self.pty);
        let pty = pty.as_mut().ok_or_else(|| self.has_ended())?;
        // `input` marks a person's keys before it waits for the pty.
        if let Over::NobodyAfter(at) = over
            && self.person_typed_after(at)
        {
            return Ok(false);
        }
        let written = pty.write(bytes);
        lock(&self.touched).input_at_ms = Some(now_ms());
        if let Err(err) = written {
            // A terminal that takes no more is one that is ending.
            self.begin_ending();
            return Err(Error::io(format!("type into session {}", self.id), err));
        }
        Ok(true)
    }

    /// Whether a person has typed into the session after `at_ms` (milliseconds
    /// since the epoch, 0 for ever) and since its last turn ended
    /// ([`Session::turn_ended`], [`Session::rested_since`]): what a client's
    /// terminal answers its program with is not typing. A queued message waits
    /// while this holds, because a person's keys come first and may be half a
    /// line in the prompt. It is set by [`Session::input`], for the bytes a
    /// client sent, and nowhere else.
    pub fn person_typed_after(&self, at_ms: u64) -> bool {
        self.person_typed.load(Ordering::SeqCst) > at_ms
    }

    /// When its program last wrote anything, in milliseconds since the epoch,
    /// or 0 when it has not.
    pub fn wrote_at(&self) -> u64 {
        self.wrote.load(Ordering::SeqCst)
    }

    /// What a person has sent into the session, keys and the mouse alike, and
    /// when anyone last did.
    pub fn touched(&self) -> Touched {
        *lock(&self.touched)
    }

    /// Presses `key`, which answers the agent's open prompt for a client,
    /// unless a person has sent anything since [`Session::touched`] counted
    /// `touches`: their keys or their mouse may have moved or answered the
    /// prompt. Whether it was pressed. Nothing of a person's comes between
    /// the look and the press. It is not a person's typing, and leaves the
    /// size as it is.
    pub fn press_untouched(&self, key: &[u8], touches: u64) -> Result<bool> {
        if lock(&self.state).exit.is_some() {
            return Err(self.has_ended());
        }
        let mut pty = lock(&self.pty);
        let pty = pty.as_mut().ok_or_else(|| self.has_ended())?;
        // `input` counts what it sends while it holds the pty.
        if self.touched().count != touches {
            return Ok(false);
        }
        let written = pty.write(key);
        lock(&self.touched).input_at_ms = Some(now_ms());
        written.map_err(|err| Error::io(format!("type into session {}", self.id), err))?;
        Ok(true)
    }

    /// A parent's message is about to be typed into the session: until the
    /// turn it gives has ended, the next one waits ([`Session::given_a_turn`]).
    /// The mark it set, for [`Session::lapse_given_turn`].
    pub fn give_a_turn(&self) -> u64 {
        let at = now_ms().max(1);
        self.given_turn.store(at, Ordering::SeqCst);
        at
    }

    /// The turn the message marked `at` gave is taken as over though nothing
    /// saw it end, unless a later message has been given since or its end was
    /// seen. Whether it was still in hand.
    pub fn lapse_given_turn(&self, at: u64) -> bool {
        self.given_turn
            .compare_exchange(at, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// Whether a parent's message was typed into the session and the turn it
    /// gave has not ended since.
    pub fn given_a_turn(&self) -> bool {
        self.given_turn.load(Ordering::SeqCst) != 0
    }

    /// The mark [`Session::give_a_turn`] set for the turn in hand, or 0 when
    /// none is: a later message's mark, or 0 once that turn ended or lapsed.
    pub fn given_mark(&self) -> u64 {
        self.given_turn.load(Ordering::SeqCst)
    }

    /// What the activity reader's passes have seen of its turns, from its
    /// agent's own signals.
    pub fn turn_signs(&self) -> &TurnSigns {
        &self.turn_signs
    }

    /// The session's turn has ended: what a person typed before it is spent,
    /// and so is the turn a parent's message gave it, unless its rest began
    /// (`since_ms`, where that is known) before the message was entered: then
    /// the turn that ended is the one before it. Whether either was in hand.
    pub fn turn_ended(&self, since_ms: Option<u64>) -> bool {
        let typed = self.person_typed.swap(0, Ordering::SeqCst);
        let at = self.given_turn.load(Ordering::SeqCst);
        let given = at != 0 && since_ms.is_none_or(|since| since > at) && self.lapse_given_turn(at);
        typed != 0 || given
    }

    /// The session has been at rest at its own prompt since `since_ms`
    /// (milliseconds since the epoch): idle, or handed back with a background
    /// task still running. When that is after the last time a person
    /// typed, a turn began and ended since, however briefly: what they typed
    /// is spent. A pass that never saw the session working still learns this
    /// from the time its status began. A key typed after `since_ms` is not spent; one in
    /// the same millisecond is, since the program cannot have answered it
    /// sooner than it began its rest. The turn a parent's message gave is
    /// spent by a rest that began after the message was begun, and not by
    /// one in the same millisecond, which the message cannot have started.
    /// Whether either was spent.
    pub fn rested_since(&self, since_ms: u64) -> bool {
        let spend = |mark: &AtomicU64, spent: fn(u64, u64) -> bool| {
            let at = mark.load(Ordering::SeqCst);
            at != 0
                && spent(since_ms, at)
                && mark
                    .compare_exchange(at, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
        };
        let typed = spend(&self.person_typed, |rest, at| rest >= at);
        let given = spend(&self.given_turn, |rest, at| rest > at);
        typed || given
    }

    /// Changes each time a person types into the session through a client.
    /// What a client's terminal sends by itself (a focus change, a mouse
    /// report, an answer to its program's query) is not typing and never
    /// moves it: a terminal with focus reporting on sends one each time its
    /// panel gains or loses focus. Neither does what the host types
    /// itself (a prompt at launch) or a parent's turn, which go in another
    /// way.
    pub fn typing(&self) -> watch::Receiver<u64> {
        self.typed.subscribe()
    }

    /// Whether a message may still be given to it: not from the moment its end
    /// begins, which is before its program has exited and its end is recorded.
    pub fn takes_messages(&self) -> bool {
        !self.ending.load(Ordering::SeqCst) && self.exit().is_none() && lock(&self.pty).is_some()
    }

    /// Its end begins: it is given no message any more, though its turn may be
    /// stopped before its program is asked to end.
    pub fn begin_ending(&self) {
        self.ending.store(true, Ordering::SeqCst);
    }

    /// Asks the program to end, as closing a terminal does: its tree is asked
    /// politely and its terminal is closed, and whatever is still running
    /// after [`GRACE`] is ended outright. A session in the keeper is closed
    /// there, so the grace runs out even if this host does not.
    pub fn close(self: &Arc<Self>) {
        if self.exit().is_some() {
            return;
        }
        self.mark_ending();
        match &self.ender {
            Ender::Here(tree) => {
                let _ = tree.end_tree(self.pid, Ending::Polite);
                drop(lock(&self.pty).take());
                let session = Arc::clone(self);
                let _ = spawn_thread(format!("session {} grace", self.id), move || {
                    end_after_grace(
                        |grace| session.wait_exit(grace).is_some(),
                        || {
                            if let Ender::Here(tree) = &session.ender {
                                let _ = tree.end_tree(session.pid, Ending::Forced);
                            }
                        },
                    );
                });
            }
            Ender::Kept { link, handle } => {
                link.close(*handle);
                drop(lock(&self.pty).take());
            }
        }
    }

    /// [`Self::close`], with `words` as the last lines of its terminal: why
    /// Floti ended a session that nobody asked it to.
    pub fn close_saying(self: &Arc<Self>, words: String) {
        let _ = self.last_words.set(words);
        self.close();
    }

    /// Ends the program and everything it started, now, as stopping the
    /// host does. The tree is ended before the terminal is closed, while it
    /// is still whole: once the program has gone its children are no longer
    /// found under it.
    pub fn end_now(&self) -> Result<()> {
        if self.exit().is_some() {
            return Ok(());
        }
        self.mark_ending();
        let ended = match &self.ender {
            Ender::Here(tree) => tree.end_tree(self.pid, Ending::Forced),
            Ender::Kept { link, handle } => {
                link.end_now(*handle);
                Ok(())
            }
        };
        drop(lock(&self.pty).take());
        ended
    }

    /// Writes down, before the program is touched, that the host is the one
    /// ending it: an exit that follows is then the host's doing, and an exit
    /// nobody asked for is the program finishing on its own.
    fn mark_ending(&self) {
        self.begin_ending();
        if let Some(shared) = self.host.upgrade() {
            shared.ledger.ending(self.id);
        }
    }

    /// Waits up to `timeout` for the program to exit and the session to be
    /// reported ended.
    pub fn wait_exit(&self, timeout: Duration) -> Option<SessionExit> {
        let deadline = Instant::now() + timeout;
        let mut state = lock(&self.state);
        loop {
            if let Some(exit) = &state.exit {
                return Some(exit.clone());
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            state = self
                .ended
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Whether it holds any of its output for clients that were away.
    #[cfg(test)]
    pub(crate) fn keeps_output(&self) -> bool {
        lock(&self.state).track.keeps()
    }

    /// The size the pty itself reports, for a pty of this process.
    #[cfg(test)]
    pub(crate) fn pty_size(&self) -> Option<TermSize> {
        let pty = lock(&self.pty);
        let Some(Pty::Here { master, .. }) = pty.as_ref() else {
            return None;
        };
        let size = master.get_size().ok()?;
        Some(TermSize::new(size.cols, size.rows))
    }

    /// The screen's text as plain lines, the screen's own and up to `above`
    /// lines of scrollback above them, without the empty rows under the last
    /// line there is. `None` once the session has ended and its screen is
    /// gone. This is what a parent reads of its child; nothing here reads
    /// the text for meaning.
    pub(crate) fn screen_text(&self, above: usize) -> Option<Vec<String>> {
        let state = lock(&self.state);
        let screen = state.screen.as_ref()?;
        let mut lines = screen.text(above);
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        Some(lines)
    }

    /// Runs `f` on the session's screen while it has one.
    #[cfg(test)]
    pub(crate) fn with_screen<R>(&self, f: impl FnOnce(&mut Screen) -> R) -> Option<R> {
        lock(&self.state).screen.as_mut().map(f)
    }

    /// Gives the session the size its clients' say comes to.
    fn settle_size(&self, state: &mut State) -> Result<()> {
        match state.sizes.decided() {
            Some(size) => self.apply_size(state, size),
            None => Ok(()),
        }
    }

    /// [`Self::settle_size`] for a client that is gone, whom no failure can
    /// be told.
    fn settle_size_or_log(&self, state: &mut State) {
        if let Err(err) = self.settle_size(state) {
            log_line!("floti host: {err}");
        }
    }

    fn apply_size(&self, state: &mut State, size: TermSize) -> Result<()> {
        if state.size == size {
            return Ok(());
        }
        if let Some(pty) = lock(&self.pty).as_ref() {
            pty.resize(size)
                .map_err(|err| Error::io(format!("resize session {}", self.id), err))?;
        }
        if let Some(screen) = state.screen.as_mut() {
            screen.resize(size);
        }
        state.size = size;
        broadcast(state, SessionOutput::Resized(size));
        Ok(())
    }

    fn read_output(&self, mut reader: Box<dyn Read + Send>) {
        let mut buf = vec![0; READ_CHUNK];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => self.output(&buf[..n]),
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                // A closed pty reads as an error on some systems: the end.
                Err(_) => return,
            }
        }
    }

    fn output(&self, bytes: &[u8]) {
        self.wrote.store(now_ms(), Ordering::SeqCst);
        let mut state = lock(&self.state);
        let bytes = match state.opening.take() {
            None => bytes.to_vec(),
            Some(mut opening) => {
                opening.extend_from_slice(bytes);
                match self.opening_request(&mut opening) {
                    Opening::Pending => {
                        state.opening = Some(opening);
                        return;
                    }
                    Opening::Done => opening,
                }
            }
        };
        if bytes.is_empty() {
            return;
        }
        let Some(screen) = state.screen.as_mut() else {
            return;
        };
        screen.feed(&bytes);
        let retitled = screen.title_changed();
        // Read only: the bytes the clients get are the ones the screen got.
        let before = state.status.current().map(word_of);
        let reported = state.status.feed(&bytes, now_ms());
        let status = state.status.current();
        // Kept once per change of state, not for every report of progress.
        let to_keep = (status.map(word_of) != before).then(|| status.cloned());
        broadcast(&mut state, SessionOutput::Data(Arc::from(bytes)));
        drop(state);
        if let Some(status) = to_keep
            && let Some(folder) = &self.launch_folder
            && let Err(err) = write_report(folder, status.as_ref())
        {
            log_line!("floti host: a session's status could not be kept: {err}");
        }
        if (reported || retitled)
            && let Some(shared) = self.host.upgrade()
        {
            if reported {
                shared.status_changed();
            }
            if retitled && let Some(watcher) = shared.title_watcher.get() {
                watcher();
            }
        }
    }

    /// Answers a cursor position request that opens the output, and takes it
    /// out of `opening`.
    ///
    /// A Windows pseudoconsole asks where the cursor is before it runs the
    /// program, and runs nothing until it is told. A session has to start
    /// with no client attached, so the host answers from its screen, which
    /// is empty: the top left. A request that comes later is the program's
    /// own and reaches the clients like any other output; so does one that
    /// opens a program's output where no pseudoconsole is involved, answered
    /// here just as a new terminal would.
    fn opening_request(&self, opening: &mut Vec<u8>) -> Opening {
        if opening.len() < CURSOR_REQUEST.len() && CURSOR_REQUEST.starts_with(opening) {
            return Opening::Pending;
        }
        if opening.starts_with(CURSOR_REQUEST) {
            opening.drain(..CURSOR_REQUEST.len());
            if let Some(pty) = lock(&self.pty).as_mut() {
                let _ = pty.write(CURSOR_AT_START);
            }
        }
        Opening::Done
    }

    /// The program has ended: the pty is released and its output drained,
    /// the end recorded, the clients told, the screen dropped and the
    /// launch's own folder removed. Once only.
    fn finish(&self, exit: SessionExit, drained: Option<&mpsc::Receiver<()>>, how: Finish) {
        if self.exit().is_some() {
            return;
        }
        // Closing the pty ends the output on every OS, including a Windows
        // pseudoconsole, which keeps it open after its program has gone.
        drop(lock(&self.pty).take());
        if let Some(drained) = drained {
            let _ = drained.recv_timeout(DRAIN);
        }

        // On the terminal's main screen, which the program may have left.
        if let Some(words) = self.last_words.get() {
            self.output(format!("\x1b[?1049l\x1b[?25h\r\n{words}\r\n").as_bytes());
        }

        // The screen goes with the program; what it last said is handed on
        // first.
        if let Some(shared) = self.host.upgrade() {
            let last_lines = lock(&self.state)
                .screen
                .as_ref()
                .map(|screen| screen.last_lines(LAST_LINES));
            if let Some(last_lines) = last_lines {
                shared.ledger.screen_ended(self.id, last_lines);
            }
        }

        // Unlisted first: recording the end tells the clients, and one that
        // lists again on hearing it must not find the session still there.
        if let Some(shared) = self.host.upgrade() {
            lock(&shared.sessions).remove(&self.id);
            let recorded = match how {
                Finish::Exited => shared.ledger.finished(self.id, &exit),
                Finish::Lost => shared.ledger.lost(self.id),
            };
            if let Err(err) = recorded {
                log_line!("floti host: {err}");
            }
        }

        {
            let mut state = lock(&self.state);
            if let Some(opening) = state.opening.take().filter(|bytes| !bytes.is_empty()) {
                broadcast(&mut state, SessionOutput::Data(Arc::from(opening)));
            }
            state.screen = None;
            state.status = ProgramStatus::default();
            state.track.let_go();
            state.exit = Some(exit.clone());
            broadcast(&mut state, SessionOutput::Exited(exit));
            state.clients.clear();
            self.ended.notify_all();
        }
        // The launch's files, the agent tool token among them, go with it.
        if let Some(folder) = &self.launch_folder {
            if let Some(shared) = self.host.upgrade() {
                shared.ledger.launch_over(folder);
            }
            if let Err(err) = remove_launch_folder(folder) {
                log_line!("floti host: {err}");
            }
        }
    }

    fn has_ended(&self) -> Error {
        Error::Refused(format!("Session {} has ended.", self.id))
    }
}

impl KeptTerminal for Session {
    fn output(&self, bytes: &[u8]) {
        Session::output(self, bytes);
    }

    fn exited(&self, exit: SessionExit) {
        self.finish(exit, None, Finish::Exited);
    }

    fn lost(&self) {
        self.finish(LOST_EXIT, None, Finish::Lost);
    }
}

/// What a status says, without what may change while it says it.
fn word_of(status: &ReportedStatus) -> (ReportState, Option<BlockedKind>) {
    (status.report.state, status.report.kind)
}

/// Sends `output` to every attached client and moves the terminal's position
/// past it, letting go of any client that has stopped listening: another
/// answers the program then, if it was the one.
fn broadcast(state: &mut State, output: SessionOutput) {
    state.track.pass(&output);
    let before = state.clients.len();
    state
        .clients
        .retain(|_, attached| attached.output.send(output.clone()).is_ok());
    if state.clients.len() != before {
        settle_answerer(&mut state.clients, None);
    }
}

fn pty_size(size: TermSize) -> PtySize {
    PtySize {
        rows: size.rows,
        cols: size.cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn spawn_thread(name: String, run: impl FnOnce() + Send + 'static) -> Result<()> {
    thread::Builder::new()
        .name(name)
        .spawn(run)
        .map(drop)
        .map_err(|err| Error::io("start a session thread", err))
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
