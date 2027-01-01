//! The sessions the host runs, as its clients' requests reach them: start,
//! the launcher's launch, a profile's launch and a resume from history, then
//! list, rename, close and resize, the restore offer, the plain terminals,
//! and the stop that ends them all.
//!
//! Which device started each running session, and opened each plain
//! terminal, is known here by its fingerprint, from the device each attached
//! client's connection proved. Each program's label in the session keeper
//! carries it too, so a host that takes them back after a crash knows whose
//! they are. A device's deliberate quit ends what it started
//! (`host:quit`), and how many sessions, terminals and clients there are is
//! one watch ([`Occupancy`]) that the host's own exit follows.
//!
//! Every launch is one path ([`Plan`] through `Hosted::run`): a backend, a
//! folder, a name made unique against the running sessions, and a
//! composition the backend turns into its own flags. A start, a launch, a
//! profile's launch, a resume and a restore differ only in where each of
//! those comes from.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channels::common::{ChildReport, LaunchedAs, PermissionMode, SessionRecord};
use floti_protocol::channels::host::{DeviceSession, HostStopReason};
use floti_protocol::channels::local_models::local_model_id;
use floti_protocol::channels::pi_setup::PiTerminal;
use floti_protocol::channels::sessions::{
    AlreadyRunning, CloseSessionRequest, HistorySession, LaunchChoices, LaunchProfileRequest,
    LaunchSessionRequest, LaunchedProfile, LaunchedSession, NotTakenRequest, Profile,
    PtermOpenRequest, PtermOpened, PtermTakeSizeRequest, RenameSessionRequest, RestorableSession,
    RestoreOffer, RestoreSessionsRequest, RestoreSessionsResult, RestoredSession,
    ResumeSessionRequest, ResumedSession, SessionDoing, SessionEnding, SessionResizeRequest,
    SessionTakeSizeRequest, SessionToRestore, SetNotifyRequest, StartSessionRequest,
    TerminalOpener, UnrestoredSession,
};
use floti_protocol::noise::PublicKey;
use floti_protocol::{BackendId, Knowable, WorkspacePart};
use tokio::sync::watch;

use super::agent_tools::HostAgentTools;
use super::desktop_tools::DESKTOP_FAMILY;
use super::features::{ActivityHandle, DesktopRelay};
use super::floti_agents::FAMILY;
use super::records::{self, HostLedger, LostRow, StoppedBy};
use super::session_tools::SESSIONS_FAMILY;
use crate::agent::availability::{Availability, Looking};
use crate::agent::claude_code::{sanitize_session_name, unique_session_name};
use crate::agent::hook::{HookCommand, launch_rules};
use crate::agent::launch_folder::{HookStatus, read_status};
use crate::agent::local::{self, LocalModelGiven, RECORDED_PREFIX, RecordedModel, Reopened};
use crate::agent::rules::LaunchRules;
use crate::agent::shipped_skills;
use crate::agent::transcript::parse_instant;
use crate::agent::{
    AgentBackend, AgentInstructions, Composition, Launch, LaunchFolder, LaunchRequest, LiveRecord,
    Registration, ResumeRequest, StatusOrigin, is_local_model_of,
};
use crate::agent_definitions::{AgentDefinition, is_plain_command};
use crate::agent_tools::{Grant, GrantScope, KeptGrant};
use crate::conversation::Readings;
use crate::keeper::{HeldKind, Keeper};
use crate::local_models::servers;
use crate::platform::launcher::{self, ProgramLauncher as _};
use crate::platform::process_tree::{self, ProcessTree};
use crate::session::env::unless_set;
use crate::session::{
    ClientId, HostedView, LAUNCH_DIR_ENV, ReportedStatus, SESSION_ENV, Session, SessionHost,
    SessionId, SessionOrigin, ShownCommand, StartSession, TermSize, Terminals, allow_starts,
    epoch_ms,
};
use crate::shown_command;
use crate::store::Store;
use crate::workspace::discovery::git::read_git_branch;
use crate::workspace::profiles::choices;
use crate::workspace::worktrees::Made;
use crate::{Error, Result};
use tokio::sync::broadcast::error::RecvError;

mod as_agent;
mod background;
mod children;
mod launch_backend;

use as_agent::Starting;

pub(crate) use children::{
    AgentDid, AgentEntry, AgentsAvailable, ChildEntry, ChildRead, ChildSent, ChildStopped,
    ChildrenListed, Closing, ConversationSource, Holding, LocalModelsUndo, NAME_SHOWN, OwnResumed,
    PeerSent, PeerState, ProfileWish, READY_WITHIN, ReadChild, RunCommand, SendChild, SendPeer,
    StartChild, Starter, TakeBack, WaitCut, WaitEnd, WaitFor, WaitRequest, Waited,
    after_each_launch, deliver_at_each_moment, end_children_at_exit, judged, off_runtime,
    watch_starts,
};
#[cfg(test)]
pub(crate) use children::{BackendState, EventKind, Facts, Hold, LocalModelsAvailable, News};
use children::{Children, ModelWish};

/// How long a launch waits to know whether its model is one of the agent's own.
const LIST_WAIT: Duration = Duration::from_secs(10);

/// What a launch on a local model is refused with where there is no way to any.
const NO_WAY_TO_LOCAL_MODELS: &str = "The way to local models could not be opened. Try again.";

/// How long a stop waits for each session to be reported ended after its
/// tree was ended.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// The variables [`Hosted::use_session_env`] was given.
type SessionEnv = Box<dyn Fn() -> Vec<(OsString, OsString)> + Send + Sync>;

/// One launch, before its name is made unique and its backend composes it.
struct Plan {
    backend: Arc<dyn AgentBackend>,
    /// The folder it runs in.
    folder: PathBuf,
    /// Basis for its name.
    name: String,
    /// The opening prompt of a new conversation, or the next turn of one
    /// reopened.
    prompt: Option<String>,
    composition: Composition,
    /// Whether the model in it was asked for, and is not only what the profile
    /// or the agent gives.
    model_asked: bool,
    /// The conversation to reopen, or `None` for a new one.
    resume: Option<String>,
    /// The agent tool families the launch is given none of, beyond those its
    /// profile turns off: floti-agents for a session a person starts as an
    /// agent that may not start agents.
    families_off: Vec<&'static str>,
    origin: SessionOrigin,
}

/// The host's sessions and what it knows about them beyond the session
/// module: the backends that run them, the restore offer, and the plain
/// terminals. Which backend runs a session is in its row.
pub(crate) struct Hosted {
    sessions: SessionHost,
    terminals: Terminals,
    ledger: Arc<HostLedger>,
    /// Every backend the host can run; the first is the default.
    backends: Vec<Arc<dyn AgentBackend>>,
    /// The conversations read, each once for all that want to know of it.
    readings: Arc<Readings>,
    /// Floti's data folder, which holds each launch's own folder.
    data: PathBuf,
    /// The session keeper that holds every session and plain terminal, or
    /// `None` when they run in this process.
    keeper: Option<Arc<Keeper>>,
    /// Set by the first stop; a host dropped without one stops as it goes.
    stopped: AtomicBool,
    /// The host's agent tools, once it has built them. A launch before then,
    /// or on a host without them, is given none.
    agent_tools: OnceLock<Arc<HostAgentTools>>,
    /// The reader of the backends' records, once the sessions feature has
    /// built it: what a send reads afresh, so it never types into a prompt
    /// the last pass had not yet seen.
    activity: OnceLock<ActivityHandle>,
    /// The way to the user's window, once it is built: what tells them what an
    /// agent did for them.
    desktop: OnceLock<Weak<DesktopRelay>>,
    /// Variables of the host's own that sessions start with, as they are at
    /// each launch, once the feature that has them is built.
    session_env: OnceLock<SessionEnv>,
    /// The names of the variables every session inherits.
    inherited_names: Vec<OsString>,
    /// What starting children for the sessions that ask needs: agents, where
    /// the `floti` executable is, and the one lock that takes starts in turn.
    children: Children,
    /// Who is here: each attached client's device, and the device that
    /// started each running session and opened each plain terminal.
    devices: Mutex<Devices>,
    /// How many WSL distros the host holds awake now.
    held_distros: AtomicUsize,
    /// Whether it is to be reached from anywhere.
    reachable: AtomicBool,
    occupancy: watch::Sender<Occupancy>,
    /// How many times an agent has titled its session. A record's title is
    /// listed with its row, so a title moves the activity a client re-lists
    /// on, as a child's report does.
    title_revision: AtomicU64,
    /// How many times what phones are told of a session has changed.
    notify_revision: AtomicU64,
    /// How many times a stopped child stopped being kept, by a resume or a
    /// person's Remove, for the same reason: a client lists whether a child
    /// is kept with its row.
    kept_revision: AtomicU64,
    /// Taken by every reopening of a conversation (a resume from History or
    /// the launcher, and a restore) from its check that no running session
    /// holds the conversation until the reopened one is recorded, so two
    /// reopenings of one conversation never both start.
    reopening: Mutex<()>,
}

/// How much is keeping the host busy: its running sessions and plain
/// terminals, and the clients attached to it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Occupancy {
    pub sessions: usize,
    pub terminals: usize,
    pub clients: usize,
    /// The WSL distros it holds awake (`wsl:keepAwake`): each keeps a
    /// host inside one running, which a window closing must not end.
    pub distros: usize,
    /// Whether it is to be reached from anywhere (`reachAnywhere`): nobody
    /// could, once it has ended.
    pub reachable: bool,
}

impl Occupancy {
    /// Nothing runs and nobody is attached.
    pub fn is_idle(&self) -> bool {
        *self == Self::default()
    }
}

/// The device behind a connection.
#[derive(Debug, Clone)]
struct Device {
    /// The key the connection proved.
    key: PublicKey,
    /// What the client calls it in its `hello`.
    name: String,
    phone: bool,
}

/// The devices behind what the host is running.
#[derive(Default)]
struct Devices {
    /// Each attached client's device.
    clients: HashMap<ClientId, Device>,
    /// The fingerprint of the device that started each running session.
    sessions: HashMap<SessionId, String>,
    /// The fingerprint of the computer that opened each running plain
    /// terminal, whose quit ends it. One a phone opened has none: it runs
    /// until it is closed or its shell exits.
    terminals: HashMap<SessionId, String>,
}

impl Devices {
    /// The other clients attached of the device `client` is.
    fn others_of(&self, client: ClientId) -> Vec<ClientId> {
        let Some(device) = self.clients.get(&client) else {
            return Vec::new();
        };
        self.clients
            .iter()
            .filter(|(other, theirs)| **other != client && theirs.key == device.key)
            .map(|(other, _)| *other)
            .collect()
    }
}

impl Hosted {
    /// Sessions and plain terminals run in `keeper`, when there is one: what
    /// the keeper the last host left still runs is taken back, under the
    /// ids it had. Every other row the last run left running is lost, and
    /// offered until a client answers.
    pub fn new(
        store: Arc<Mutex<Store>>,
        data: PathBuf,
        backends: Vec<Arc<dyn AgentBackend>>,
        inherited_env: Vec<(OsString, OsString)>,
        keeper: Option<Arc<Keeper>>,
    ) -> Result<Self> {
        if backends.is_empty() {
            return Err(Error::Refused(
                "This host has no program to run sessions with.".to_owned(),
            ));
        }
        let children = Children::new(&inherited_env);
        let inherited_names = inherited_env.iter().map(|(name, _)| name.clone()).collect();
        let ledger = Arc::new(HostLedger::new(store).telling(backends.clone()));
        let session_ledger = Arc::clone(&ledger) as Arc<dyn crate::session::SessionLedger>;
        let (sessions, terminals) = match &keeper {
            Some(keeper) => (
                SessionHost::kept(session_ledger, Arc::clone(keeper), HeldKind::Session),
                Terminals::kept(inherited_env, Arc::clone(keeper)),
            ),
            None => (
                SessionHost::new(
                    inherited_env.clone(),
                    session_ledger,
                    Arc::new(process_tree::Native),
                ),
                Terminals::new(inherited_env, Arc::new(process_tree::Native)),
            ),
        };
        let TakenBack {
            sessions: held,
            opened,
        } = match &keeper {
            Some(keeper) => take_back(keeper, &ledger, &sessions, &terminals)?,
            None => TakenBack::default(),
        };
        let lost = records::reconcile_running(&ledger.store(), &held)?;
        records::give_threads(&ledger.store())?;
        children.commands_lost(&ledger.store(), &lost);
        // A refusal or an error is kept for a parent that still runs, not for
        // one that ended while no host was there to say so.
        children.clear_unowned_notices(&ledger.store());
        // Children the keeper kept running are not news again.
        children.adopt(held.iter().copied());
        children.break_off_begun(&ledger.store())?;
        for session in sessions.list() {
            if let Some(launch) = session.launch_folder() {
                children.remove_unsent_pictures(&ledger.store(), session.id(), launch);
            }
        }
        let mut devices = Devices::default();
        for (kind, id, device) in opened {
            match kind {
                HeldKind::Session if held.contains(&id) => {
                    devices.sessions.insert(id, device);
                }
                HeldKind::Session => {}
                HeldKind::Terminal => {
                    devices.terminals.insert(id, device);
                }
            }
        }
        ledger.offer_lost(lost);
        Ok(Self {
            sessions,
            terminals,
            ledger,
            data,
            backends,
            keeper,
            stopped: AtomicBool::new(false),
            agent_tools: OnceLock::new(),
            activity: OnceLock::new(),
            desktop: OnceLock::new(),
            session_env: OnceLock::new(),
            inherited_names,
            children,
            devices: Mutex::new(devices),
            readings: Arc::default(),
            held_distros: AtomicUsize::new(0),
            reachable: AtomicBool::new(false),
            title_revision: AtomicU64::new(0),
            notify_revision: AtomicU64::new(0),
            kept_revision: AtomicU64::new(0),
            reopening: Mutex::new(()),
            occupancy: watch::Sender::new(Occupancy::default()),
        })
    }

    /// `client` has been welcomed, on a connection that proved `key`, from the
    /// device it calls `name`, a `phone` or a computer.
    pub fn attach_client(&self, client: ClientId, key: PublicKey, name: String, phone: bool) {
        lock(&self.devices)
            .clients
            .insert(client, Device { key, name, phone });
        self.settle();
    }

    /// `client`'s connection has ended.
    pub fn detach_client(&self, client: ClientId) {
        lock(&self.devices).clients.remove(&client);
        self.settle();
    }

    /// The device `client`'s connection proved, while it is attached.
    pub fn device_of(&self, client: ClientId) -> Option<PublicKey> {
        lock(&self.devices)
            .clients
            .get(&client)
            .map(|device| device.key)
    }

    /// The other connections attached now that `client`'s device made.
    fn others_of(&self, client: ClientId) -> Vec<ClientId> {
        lock(&self.devices).others_of(client)
    }

    /// The host now holds `count` WSL distros awake.
    pub fn hold_distros(&self, count: usize) {
        self.held_distros.store(count, Ordering::SeqCst);
        self.settle();
    }

    /// Every session starts with what `env` answers at its launch, from now
    /// on, but for a variable the user has set themselves. Only the first
    /// given is kept.
    pub fn use_session_env(
        &self,
        env: impl Fn() -> Vec<(OsString, OsString)> + Send + Sync + 'static,
    ) {
        let _ = self.session_env.set(Box::new(env));
    }

    /// Whether the host is to be reached from anywhere, which keeps it
    /// running.
    pub fn hold_reachable(&self, reachable: bool) {
        self.reachable.store(reachable, Ordering::SeqCst);
        self.settle();
    }

    /// How busy the host is, now and as it changes.
    pub fn occupancy(&self) -> watch::Receiver<Occupancy> {
        self.occupancy.subscribe()
    }

    /// Counts again what runs and who is attached, forgetting the devices of
    /// sessions and terminals that have ended, and tells the watchers when
    /// the count moved. Called on every start, attach, exit and leave.
    pub fn settle(&self) {
        let sessions = self.sessions.list();
        let terminals = self.terminals.list();
        let clients = {
            let mut devices = lock(&self.devices);
            devices
                .sessions
                .retain(|id, _| sessions.iter().any(|session| session.id() == *id));
            devices
                .terminals
                .retain(|id, _| terminals.iter().any(|terminal| terminal.id() == *id));
            devices.clients.len()
        };
        let now = Occupancy {
            sessions: sessions.len(),
            terminals: terminals.len(),
            clients,
            distros: self.held_distros.load(Ordering::SeqCst),
            reachable: self.reachable.load(Ordering::SeqCst),
        };
        self.occupancy.send_if_modified(|occupancy| {
            let moved = *occupancy != now;
            *occupancy = now;
            moved
        });
    }

    /// The fingerprint of the device that started running session `id`, or
    /// none for a session an agent started, which no device did.
    pub fn starter_of(&self, id: SessionId) -> Option<String> {
        lock(&self.devices).sessions.get(&id).cloned()
    }

    /// The running sessions `device` started, oldest first.
    pub fn started_by(&self, device: &PublicKey) -> Vec<DeviceSession> {
        let mine = opened_by(&lock(&self.devices).sessions, &device.fingerprint());
        self.sessions
            .list()
            .iter()
            .filter(|session| mine.contains(&session.id()))
            .filter_map(|session| {
                let record = self.record(session.id()).ok()?;
                Some(DeviceSession {
                    id: record.id,
                    name: label_of(&record),
                })
            })
            .collect()
    }

    /// `device` is quitting on purpose. With `end`, the plain terminals it
    /// opened end, unless it is a phone, and so do the running sessions it
    /// started, each recorded as exited and its whole tree ended, as a plain
    /// stop ends them. Without it everything runs on, and so does what other
    /// devices started either way. The ids of the sessions ended.
    pub fn quit(&self, device: &PublicKey, end: bool) -> Vec<u64> {
        if !end {
            return Vec::new();
        }
        let device = device.fingerprint();
        let (sessions, terminals) = {
            let devices = lock(&self.devices);
            (
                opened_by(&devices.sessions, &device),
                opened_by(&devices.terminals, &device),
            )
        };
        for terminal in terminals.iter().filter_map(|id| self.terminals.find(*id)) {
            if let Err(err) = terminal.end_now() {
                log_line!("floti host: {err}");
            }
        }
        let running: Vec<Arc<Session>> = sessions
            .iter()
            .filter_map(|id| self.sessions.get(*id))
            .collect();
        let ids: Vec<SessionId> = running.iter().map(|session| session.id()).collect();
        // The person quitting chose to end them.
        if let Err(err) = records::record_stopped(&self.ledger.store(), &ids, StoppedBy::Person) {
            log_line!("floti host: {err}");
        }
        for session in &running {
            if let Err(err) = session.end_now() {
                log_line!("floti host: {err}");
            }
        }
        ids.iter()
            .filter_map(|id| u64::try_from(id.0).ok())
            .collect()
    }

    /// Opens a plain terminal for `client`, or reattaches to its folder's
    /// own; a new one is counted as opened by `client`'s device, whose quit
    /// ends it when that is a computer.
    pub fn open_terminal(
        &self,
        client: ClientId,
        request: PtermOpenRequest,
    ) -> std::result::Result<PtermOpened, String> {
        let opener = self.opener(client);
        let opened = self.terminals.open(client, request, opener.clone())?;
        if let Ok(id) = i64::try_from(opened.id) {
            self.count_terminal(SessionId(id), opener);
        }
        Ok(opened)
    }

    /// Runs `command` in a plain terminal for `client`, counted as
    /// [`Self::open_terminal`]'s are. The terminal, as it is listed.
    pub(crate) fn show_command(
        &self,
        client: ClientId,
        command: ShownCommand,
    ) -> std::result::Result<PiTerminal, String> {
        let opener = self.opener(client);
        let folder = command.folder.to_string_lossy().into_owned();
        let session = self
            .terminals
            .start(command, client, opener.clone())
            .map_err(|err| err.to_string())?;
        self.count_terminal(session.id(), opener);
        let id = u64::try_from(session.id().0).unwrap_or(0);
        let listed = self.terminals.describe();
        let started_at_ms = listed
            .iter()
            .find(|told| told.terminal.id == id)
            .and_then(|told| told.terminal.started_at_ms);
        Ok(PiTerminal {
            id,
            // One that has ended already is not listed.
            started_at_ms: started_at_ms.unwrap_or_else(epoch_ms),
            folder,
        })
    }

    /// [`Self::show_command`] of one of an agent's own commands, with what
    /// resolves once it has ended. Run through `floti`, what a command that
    /// failed said stays to read.
    pub(crate) fn show_to_its_end(
        self: &Arc<Self>,
        client: ClientId,
        mut command: ShownCommand,
    ) -> std::result::Result<(PiTerminal, impl Future<Output = ()> + Send + use<>), String> {
        if let Some(floti) = self.floti_program().filter(|floti| floti.is_file()) {
            let program = std::mem::replace(&mut command.program, floti.into_os_string());
            command
                .args
                .splice(0..0, [shown_command::SUBCOMMAND.into(), program]);
        }
        let mut exits = self.terminals.exits();
        let terminal = self.show_command(client, command)?;
        let hosted = Arc::downgrade(self);
        let id = terminal.id;
        let ended = async move {
            loop {
                match exits.recv().await {
                    Ok(exit) if u64::try_from(exit.id.0) == Ok(id) => break,
                    Ok(_) => {}
                    // Ones missed may have been this one.
                    Err(RecvError::Lagged(_))
                        if hosted
                            .upgrade()
                            .is_some_and(|hosted| hosted.terminals.get(id).is_some()) => {}
                    Err(_) => break,
                }
            }
        };
        Ok((terminal, ended))
    }

    fn opener(&self, client: ClientId) -> Option<TerminalOpener> {
        lock(&self.devices)
            .clients
            .get(&client)
            .map(|device| TerminalOpener {
                fingerprint: device.key.fingerprint(),
                name: device.name.clone(),
                phone: device.phone,
            })
    }

    /// Has the quit of `opener`'s device end terminal `id`, where that is a
    /// computer.
    fn count_terminal(&self, id: SessionId, opener: Option<TerminalOpener>) {
        if let Some(device) = opener
            .filter(|opener| !opener.phone)
            .map(|opener| opener.fingerprint)
            && !self.phone_opened(u64::try_from(id.0).unwrap_or(0))
        {
            lock(&self.devices).terminals.entry(id).or_insert(device);
        }
        self.settle();
    }

    /// Whether running plain terminal `id` was opened from a phone.
    fn phone_opened(&self, id: u64) -> bool {
        self.terminals.describe().iter().any(|told| {
            told.terminal.id == id
                && told
                    .terminal
                    .opened_by
                    .as_ref()
                    .is_some_and(|device| device.phone)
        })
    }

    /// Gives the host the reader of the backends' records. Only the first
    /// given is kept.
    pub(crate) fn use_activity_reader(&self, activity: ActivityHandle) {
        let _ = self.activity.set(activity);
    }

    /// Reads the backends' records now and gives what they say to the waits
    /// and to the marks a send checks. Blocking, so it runs off the runtime.
    pub(crate) async fn read_activity_now(&self) {
        if let Some(activity) = self.activity.get().cloned() {
            let _ = tokio::task::spawn_blocking(move || activity.read_now()).await;
        }
    }

    /// Gives every launch from now on the host's agent tools, and serves
    /// again the sessions taken back from the keeper, at the address and
    /// with the token each was launched with. Only the first given are kept.
    pub fn use_agent_tools(&self, tools: Arc<HostAgentTools>) {
        if self.agent_tools.set(Arc::clone(&tools)).is_err() {
            return;
        }
        let kept: Vec<(SessionId, KeptGrant)> = {
            let store = self.ledger.store();
            self.sessions
                .list()
                .iter()
                .filter_map(
                    |session| match records::kept_agent_tools(&store, session.id()) {
                        Ok(kept) => kept.map(|kept| (session.id(), kept)),
                        Err(err) => {
                            log_line!("floti host: {err}");
                            None
                        }
                    },
                )
                .collect()
        };
        tools.take_back(kept);
        // A session that ended while its token was being taken back loses it.
        tools.ended_unless(|session| self.sessions.get(session).is_some());
    }

    /// A token and the families on for a launch on `backend`, when it takes
    /// agent tools and any family is on, without the families in `excluded`
    /// (the ones the launch's profile turns off), and the way to the local
    /// models where `scope` says so. A listener that cannot bind
    /// is a launch without tools and a warning saying so, not a launch
    /// refused.
    fn grant_agent_tools(
        &self,
        backend: &Arc<dyn AgentBackend>,
        excluded: &[&str],
        scope: GrantScope,
    ) -> (Option<(Arc<HostAgentTools>, Grant)>, Option<String>) {
        let Some(tools) = self.agent_tools.get() else {
            return (None, None);
        };
        let all = match backend.agent_tools() {
            Some(_) => Vec::new(),
            None if scope.direct => tools.tool_families().on,
            None => return (None, None),
        };
        let excluded: Vec<&str> = excluded
            .iter()
            .copied()
            .chain(all.iter().map(String::as_str))
            .collect();
        match tools.grant_scoped(&excluded, scope) {
            Ok(grant) => (grant.map(|grant| (Arc::clone(tools), grant)), None),
            Err(err) => (
                None,
                Some(format!(
                    "This session has none of Floti's agent tools: {err}."
                )),
            ),
        }
    }

    /// What `session` waits for of a local model, and how far that is.
    pub(crate) fn local_model_doing(
        &self,
        session: SessionId,
    ) -> Option<(SessionDoing, Option<u8>)> {
        self.agent_tools.get()?.local_model_doing(session)
    }

    /// `model`, from an agent's records, as people call it: a local model's
    /// name for its id, and any other as it is.
    pub(crate) fn model_shown(&self, model: String) -> String {
        let Some(id) = model.strip_prefix(RECORDED_PREFIX) else {
            return model;
        };
        let tools = self.agent_tools.get();
        let name = tools.and_then(|tools| tools.local_model_name(id));
        name.unwrap_or_else(|| id.to_owned())
    }

    pub fn sessions(&self) -> &SessionHost {
        &self.sessions
    }

    pub fn terminals(&self) -> &Terminals {
        &self.terminals
    }

    pub fn ledger(&self) -> &HostLedger {
        &self.ledger
    }

    /// Every backend the host can run, the default first.
    pub fn backends(&self) -> &[Arc<dyn AgentBackend>] {
        &self.backends
    }

    /// The conversations read, each once for all that want to know of it.
    pub(crate) fn readings(&self) -> &Arc<Readings> {
        &self.readings
    }

    fn find_backend(&self, id: &BackendId) -> Option<&Arc<dyn AgentBackend>> {
        self.backends.iter().find(|backend| backend.id() == id)
    }

    /// The project a scan found at `cwd`, if any: what a session the host
    /// composes itself there is recorded under. A cache it cannot read is
    /// no project, so the session still starts.
    pub fn known_project(&self, cwd: &str) -> Option<String> {
        crate::store::projects::known_project(self.ledger.store().connection(), cwd)
            .ok()
            .flatten()
    }

    /// The backend a launch runs on: the one it names, else its profile's,
    /// else the host's order ([`launch_backend::launch_backend`]), which
    /// reads the default agent CLI and the executables chosen from the
    /// host's settings, and each backend's availability, as they are now.
    pub(crate) fn backend(
        &self,
        named: Option<&BackendId>,
        profile: Option<&Profile>,
    ) -> std::result::Result<Arc<dyn AgentBackend>, String> {
        let profile = profile.and_then(|profile| profile.backend.as_ref());
        // A backend named settles it, with no settings to read.
        if named.is_some() || profile.is_some() {
            return launch_backend::launch_backend(
                &self.backends,
                named,
                profile,
                &BackendId::claude_code(),
                |_| Availability::Ready,
            );
        }
        let settings = self.settings_now();
        let looking = Looking::new(&settings.backend_paths);
        launch_backend::launch_backend(
            &self.backends,
            None,
            None,
            &settings.default_backend,
            |backend| looking.of(backend).state,
        )
    }

    /// The backends this host has now, in its order: each whose executable
    /// is there (the one the user chose where they chose one, else the one
    /// it finds), and each with none to find. Read from the disk alone: no
    /// agent CLI is run, for its version, its sign-in or anything else.
    pub(crate) fn found_backends(&self) -> Vec<BackendId> {
        let settings = self.settings_now();
        self.backends
            .iter()
            .filter(|backend| {
                crate::agent::availability::presence(
                    backend.as_ref(),
                    settings.backend_paths.get(backend.id()).map(String::as_str),
                ) != Availability::Missing
            })
            .map(|backend| backend.id().clone())
            .collect()
    }

    /// The backend a launch that names nothing would take, in the host's
    /// order, as far as the disk tells ([`presence`](crate::agent::availability::presence)):
    /// what a listing names as `startsOn`. No agent CLI is run, so a default
    /// that is signed out is still named here; the start itself reads its
    /// sign-in and takes the next one that is ready.
    pub(crate) fn listed_start(&self) -> Option<BackendId> {
        let settings = self.settings_now();
        launch_backend::launch_backend(
            &self.backends,
            None,
            None,
            &settings.default_backend,
            |backend| {
                crate::agent::availability::presence(
                    backend,
                    settings.backend_paths.get(backend.id()).map(String::as_str),
                )
            },
        )
        .ok()
        .map(|backend| backend.id().clone())
    }

    /// The host's settings as they are now, or the defaults where they
    /// cannot be read: what a launch reads the default agent CLI and the
    /// executables the user chose from.
    fn settings_now(&self) -> floti_protocol::channels::workspace::HostSettings {
        crate::workspace::settings::read(self.ledger.store().connection())
            .unwrap_or_else(|_| crate::workspace::settings::defaults())
    }

    fn named_backend(&self, id: &BackendId) -> std::result::Result<Arc<dyn AgentBackend>, String> {
        self.find_backend(id)
            .cloned()
            .ok_or_else(|| format!("This host has no program {id}."))
    }

    /// Session `id`'s row.
    pub fn record(&self, id: SessionId) -> Result<SessionRecord> {
        let mut record = records::read_record(&self.ledger.store(), id)?;
        record.last_report = self.last_report_of(id).map(ChildReport::from);
        Ok(record)
    }

    /// The family of the session of row `id`, itself first: the one at its top
    /// and every session under that one, as far as they are running or kept.
    pub fn family_of(&self, id: u64) -> Vec<u64> {
        let parents: Vec<(u64, Option<u64>)> = self
            .list()
            .unwrap_or_default()
            .into_iter()
            .map(|record| (record.id, record.parent_id))
            .collect();
        family_in(&parents, id)
    }

    /// The rows of the sessions running now, oldest first, then the stopped
    /// children their running parents kept, which every client draws under
    /// them.
    pub fn list(&self) -> std::result::Result<Vec<SessionRecord>, String> {
        let running: Vec<SessionId> = self
            .sessions
            .list()
            .iter()
            .map(|session| session.id())
            .collect();
        let kept = records::kept_children_of(&self.ledger.store(), &running)
            .map_err(|err| err.to_string())?;
        running
            .iter()
            .chain(&kept)
            .map(|id| self.record(*id).map_err(|err| err.to_string()))
            .collect()
    }

    /// How each session in `ids` ended, from its row: exited (by itself or
    /// stopped), lost with the host that ran it, or still running. A session
    /// with no row here is left out, and so is one whose row cannot be read.
    pub fn endings(&self, ids: &[u64]) -> Vec<SessionEnding> {
        ids.iter()
            .filter_map(|id| session_id(*id))
            .filter_map(|id| records::read_record(&self.ledger.store(), id).ok())
            .map(|record| SessionEnding::from(&record))
            .collect()
    }

    /// How many sessions run now, and the link version of the keeper they
    /// run in (none while the host holds no keeper): what a `restartAsk` is
    /// answered with.
    pub fn restart_counts(&self) -> (u32, Option<u32>) {
        let sessions = u32::try_from(self.sessions.list().len()).unwrap_or(u32::MAX);
        let link = self
            .keeper
            .as_ref()
            .and_then(|keeper| keeper.running_link_version());
        (sessions, link)
    }

    /// What each running session is called, except `except`'s: the names a
    /// new name or a rename is made unique against.
    fn taken_labels(&self, except: Option<SessionId>) -> Vec<String> {
        self.sessions
            .list()
            .iter()
            .filter(|session| Some(session.id()) != except)
            .filter_map(|session| self.record(session.id()).ok())
            .map(|record| label_of(&record))
            .collect()
    }

    fn profile(&self, id: u64) -> std::result::Result<Profile, String> {
        records::read_profile(&self.ledger.store(), id)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "That profile no longer exists.".to_owned())
    }

    /// A start: a folder and a backend, with a composition that starts from
    /// the profile named, if any, and takes each choice the request makes
    /// over the profile's. The folder is always the request's.
    pub fn start(
        &self,
        client: ClientId,
        request: StartSessionRequest,
    ) -> std::result::Result<LaunchedSession, String> {
        let profile = request.profile_id.map(|id| self.profile(id)).transpose()?;
        let backend = self.backend(request.backend.as_ref(), profile.as_ref())?;
        let mut composition = composition_of(profile.as_ref(), backend.id());
        if let Some(overlays) = request.overlays {
            composition.overlays = paths(&overlays);
        }
        if let Some(folders) = request.extra_folders {
            composition.extra_folders = paths(&folders);
        }
        if request.model.is_some() {
            composition.model = non_empty(request.model);
        }
        if request.effort.is_some() {
            composition.effort = request.effort;
        }
        if request.agent.is_some() {
            composition.agent = non_empty(request.agent);
        }
        if request.permission_mode.is_some() {
            composition.permission_mode = request.permission_mode;
        }
        let prompt = non_empty(
            request
                .opening_prompt
                .or_else(|| profile.as_ref().and_then(|p| p.opening_prompt.clone())),
        );
        let folder = PathBuf::from(&request.cwd);
        self.run(
            Plan {
                name: non_empty(request.name).unwrap_or_else(|| folder_name(&folder)),
                origin: SessionOrigin {
                    project_path: request.project_path,
                    profile_id: request.profile_id.and_then(|id| i64::try_from(id).ok()),
                    permission_mode: composition
                        .permission_mode
                        .map(records::permission_mode_name),
                    ..SessionOrigin::default()
                },
                backend,
                folder,
                prompt,
                composition,
                model_asked: false,
                resume: None,
                families_off: Vec::new(),
            },
            TermSize::new(request.cols, request.rows),
            Some(client),
        )
    }

    /// The launcher's launch: a folder, a saved profile's composition or
    /// none, the launcher's own permission mode (none passes no flag,
    /// whatever the profile says), and optionally the agent to start it as,
    /// what the launcher chose of model and effort, and a conversation from
    /// history to reopen, which runs in the folder history recorded and on
    /// the backend that recorded it.
    ///
    /// An agent is composed as a child's is ([`as_agent`]), from its file as
    /// it reads now, and a new session of an agent that works in a worktree
    /// starts in one of its own. When the launcher says what it chose
    /// (`chosen`), the profile, the permission mode, the model and the effort
    /// are all the request's own; when it does not, the agent's profile and
    /// permission fill those the request leaves out, as they do for a child.
    pub fn launch(
        &self,
        client: ClientId,
        request: LaunchSessionRequest,
    ) -> std::result::Result<LaunchedSession, String> {
        let _reopening = request.resume.is_some().then(|| lock(&self.reopening));
        let history = request
            .resume
            .as_deref()
            .map(|id| self.resumable(id))
            .transpose()?;
        if let Some(history) = &history
            && let Some(running) = self.running_with(&history.session_id)?
        {
            return Err(format!(
                "This conversation is already running as \"{}\".",
                label_of(&running)
            ));
        }
        let starting = if history.is_some() {
            Starting::Resume
        } else {
            Starting::Launch
        };
        let agent = non_empty(request.agent.clone())
            .map(|name| self.person_agent(&name, starting))
            .transpose()?;
        let chose = request.chosen.is_some();
        // An agent file with a command line runs as a plain session: its command
        // through the user's shell, with nothing composed it cannot take.
        let command = agent.as_ref().and_then(AgentDefinition::command_line);
        // Nor a profile: its file cannot name one (it is refused when read),
        // and a launch cannot give it one either.
        if let (Some(agent), Some(_), Some(_)) = (&agent, command, request.profile_id) {
            return Err(format!(
                "{} runs a command, so it takes no profile. {}",
                agent.name,
                starting.instead()
            ));
        }
        let profile = match (request.profile_id, &agent) {
            (Some(id), _) => Some(self.profile(id)?),
            (None, Some(agent)) if !chose => self
                .agents_profile(agent)
                .map_err(|problem| format!("{problem} {}", starting.instead()))?,
            (None, _) => None,
        };
        let mode = match &agent {
            Some(agent) if !chose => request.permission_mode.or(agent.permission),
            _ => request.permission_mode,
        };
        if let (Some(agent), Some(_), Some(_)) = (&agent, command, &history) {
            return Err(format!(
                "{} runs a command, so it has no conversation to resume. {}",
                agent.name,
                starting.instead()
            ));
        }
        let backend = match (&history, &agent) {
            (None, Some(agent)) if command.is_some() => {
                Self::command_agent_backend(agent, command.unwrap_or_default())
                    .map_err(|problem| format!("{problem} {}", starting.instead()))?
            }
            (Some(history), Some(agent)) => {
                // A conversation reopens on the backend that recorded it,
                // which the agent has to allow, as a start's choice is held.
                self.agent_allows(agent, &history.backend, mode, starting)?;
                self.named_backend(&history.backend)?
            }
            (Some(history), None) => self.named_backend(&history.backend)?,
            (None, Some(agent)) => self.backend_for(
                agent,
                request.backend.as_ref().map(BackendId::as_str),
                mode,
                Starter::Person,
                ModelWish {
                    asked: request
                        .chosen
                        .as_ref()
                        .and_then(|chosen| chosen.model.as_deref()),
                    profile: profile.as_ref(),
                },
            )?,
            (None, None) => self.backend(request.backend.as_ref(), profile.as_ref())?,
        };
        let (mut composition, families_off, agent_file) = match &agent {
            Some(agent) if command.is_some() => (
                command_composition(agent, mode),
                Vec::new(),
                self.agent_file(agent),
            ),
            Some(agent) => {
                let as_agent = self
                    .as_agent(agent, backend.as_ref(), profile.as_ref(), mode)
                    .map_err(|reason| format!("{reason}. {}", starting.instead()))?;
                (as_agent.composition, as_agent.families_off, as_agent.file)
            }
            None => {
                let mut composition = composition_of(profile.as_ref(), backend.id());
                composition.permission_mode = mode;
                (composition, Vec::new(), None)
            }
        };
        let mut model_asked = false;
        let not_taken = request.chosen.and_then(|chosen| {
            model_asked = non_empty(chosen.model.clone()).is_some();
            narrow_chosen(&mut composition, chosen, backend.as_ref(), &self.backends)
        });
        let (folder, name, prompt) = match &history {
            Some(history) => (PathBuf::from(&history.project), history_name(history), None),
            None => {
                let folder = PathBuf::from(&request.cwd);
                let name = non_empty(request.name).unwrap_or_else(|| folder_name(&folder));
                let prompt = non_empty(profile.as_ref().and_then(|p| p.opening_prompt.clone()));
                (folder, name, prompt)
            }
        };
        // A new session of an agent that works in a worktree gets one named
        // after it; a resumed one is in the folder its conversation ran in.
        let made = match &agent {
            Some(agent) if agent.worktree && history.is_none() => {
                Some(self.person_worktree(agent, &folder, &name)?)
            }
            _ => None,
        };
        let mut launched = self.run(
            Plan {
                origin: SessionOrigin {
                    project_path: history
                        .as_ref()
                        .map(|history| history.project.clone())
                        .or(request.project_path),
                    profile_id: profile
                        .as_ref()
                        .and_then(|profile| i64::try_from(profile.id).ok()),
                    permission_mode: mode.map(records::permission_mode_name),
                    agent: agent.as_ref().map(|agent| agent.name.clone()),
                    launched: Some(LaunchedAs {
                        agent_file,
                        worktree: made.is_some(),
                        ..LaunchedAs::default()
                    }),
                    ..SessionOrigin::default()
                },
                resume: history.map(|history| history.session_id),
                backend,
                folder: made.as_ref().map_or(folder, |made| made.folder.clone()),
                name,
                prompt,
                composition,
                model_asked,
                families_off,
            },
            TermSize::new(request.cols, request.rows),
            Some(client),
        );
        if let Ok(launched) = &mut launched {
            launched.warnings.extend(not_taken);
        }
        // A worktree made for a session that never started holds no work.
        if launched.is_err()
            && let Some(Err(err)) = made.as_ref().map(Made::discard)
        {
            log_line!("floti host: {err}");
        }
        launched
    }

    /// A profile's own launch: at its root, named after it, in its own
    /// permission mode, with its opening prompt, on its own backend. A
    /// profile that names none is Claude Code's, as a session row with no
    /// backend is.
    pub fn launch_profile(
        &self,
        client: ClientId,
        request: LaunchProfileRequest,
    ) -> std::result::Result<LaunchedProfile, String> {
        let profile = self.profile(request.profile_id)?;
        let backend = self.backend(None, Some(&profile))?;
        let composition = composition_of(Some(&profile), backend.id());
        let launched = self.run(
            Plan {
                backend,
                folder: PathBuf::from(&profile.root),
                name: profile.name.clone(),
                prompt: non_empty(profile.opening_prompt.clone()),
                origin: SessionOrigin {
                    project_path: None,
                    profile_id: i64::try_from(profile.id).ok(),
                    permission_mode: composition
                        .permission_mode
                        .map(records::permission_mode_name),
                    ..SessionOrigin::default()
                },
                composition,
                model_asked: false,
                resume: None,
                families_off: Vec::new(),
            },
            TermSize::new(request.cols, request.rows),
            Some(client),
        )?;
        Ok(LaunchedProfile {
            session: launched.session,
            profile,
            overlays: launched.overlays,
            composed_instructions: launched.composed_instructions,
            warnings: launched.warnings,
        })
    }

    /// The parts of a workspace a launch on `request.backend`, composed with
    /// profile `request.profile_id`'s overlays, would not give its session:
    /// what that launch's `not_taken` would name, asked before it is made.
    ///
    /// # Errors
    ///
    /// A sentence when the host has no such backend, or the profile is gone.
    pub fn not_taken(
        &self,
        request: &NotTakenRequest,
    ) -> std::result::Result<Vec<WorkspacePart>, String> {
        let backend = self.named_backend(&request.backend)?;
        let profile = request.profile_id.map(|id| self.profile(id)).transpose()?;
        let composition = composition_of(profile.as_ref(), backend.id());
        Ok(crate::agent::parts_not_taken(
            &backend.workspace(),
            &composition.overlays,
        ))
    }

    /// Reopens a conversation from history as it was had: in the folder
    /// history recorded, on the backend that recorded it, with no profile
    /// and no permission mode. The launcher is where one is reopened with a
    /// composition. A conversation reopened as the agent it was started as
    /// is composed as that agent again, from its file as it reads now (its
    /// body, model, effort, tool rules and profile), and keeps the permission
    /// mode its newest session ran with, so a resume never runs in a mode
    /// nobody chose for it: a child's conversation keeps the mode its parent
    /// held it to. The agent has to allow the conversation's backend.
    ///
    /// A request that names the ended session it goes on from brings that one
    /// back as it was launched, from its row ([`Hosted::reopen`]).
    ///
    /// A conversation a running session already holds is not started a
    /// second time: the answer names that session (`already_running`), for
    /// the client to show instead.
    pub fn resume(
        &self,
        client: ClientId,
        request: ResumeSessionRequest,
    ) -> std::result::Result<ResumedSession, String> {
        let _reopening = lock(&self.reopening);
        let ended = request
            .session
            .map(|session| self.ended_row(session))
            .transpose()?;
        let conversation = ended
            .as_ref()
            .and_then(|row| row.conversation_id.as_ref())
            .unwrap_or(&request.session_id);
        let history = self.resumable(conversation)?;
        if let Some(running) = self.running_with(&history.session_id)? {
            return Ok(ResumedSession {
                session: running,
                history,
                already_running: true,
                warnings: Vec::new(),
            });
        }
        if let Some(row) = ended {
            let launched = self.reopen(
                &row,
                &SessionToRestore {
                    id: request.session.unwrap_or_default(),
                    cols: request.cols,
                    rows: request.rows,
                    without_agent: false,
                    without_profile: false,
                },
                "Resume it from History to have it back without its profile.",
                client,
            )?;
            return Ok(ResumedSession {
                session: launched.session,
                history,
                already_running: false,
                warnings: launched.warnings,
            });
        }
        let agent = non_empty(request.agent)
            .map(|name| self.person_agent(&name, Starting::Resume))
            .transpose()?;
        let launched = self.reopen_conversation(
            Reopening {
                history: &history,
                mode: agent.as_ref().and(history.permission_mode),
                agent,
                starting: Starting::Resume,
                started_by: None,
            },
            TermSize::new(request.cols, request.rows),
            Some(client),
        )?;
        Ok(ResumedSession {
            session: launched.session,
            history,
            already_running: false,
            warnings: launched.warnings,
        })
    }

    /// Starts a session in the conversation `reopening` names, once it is
    /// known to be there and in no session that runs: in the folder history
    /// recorded, on the backend that recorded it, composed as the agent named,
    /// from its file as it reads now, in the mode given.
    fn reopen_conversation(
        &self,
        reopening: Reopening<'_>,
        size: TermSize,
        client: Option<ClientId>,
    ) -> std::result::Result<LaunchedSession, String> {
        let Reopening {
            history,
            agent,
            mode,
            starting,
            started_by,
        } = reopening;
        let backend = self.named_backend(&history.backend)?;
        let (composition, families_off, profile, agent_file) = match &agent {
            Some(agent) => {
                self.agent_allows(agent, &history.backend, mode, starting)?;
                let profile = self
                    .agents_profile(agent)
                    .map_err(|problem| format!("{problem} {}", starting.instead()))?;
                let as_agent = self
                    .as_agent(agent, backend.as_ref(), profile.as_ref(), mode)
                    .map_err(|reason| format!("{reason}. {}", starting.instead()))?;
                (
                    as_agent.composition,
                    as_agent.families_off,
                    profile,
                    as_agent.file,
                )
            }
            None => {
                let composition = Composition {
                    permission_mode: mode,
                    ..Composition::default()
                };
                (composition, Vec::new(), None, None)
            }
        };
        let name = history_name(history);
        self.run(
            Plan {
                backend,
                folder: PathBuf::from(&history.project),
                name,
                prompt: None,
                composition,
                model_asked: false,
                resume: Some(history.session_id.clone()),
                families_off,
                origin: SessionOrigin {
                    project_path: Some(history.project.clone()),
                    profile_id: profile
                        .as_ref()
                        .and_then(|profile| i64::try_from(profile.id).ok()),
                    permission_mode: mode.map(records::permission_mode_name),
                    agent: agent.map(|agent| agent.name),
                    launched: Some(LaunchedAs {
                        agent_file,
                        ..LaunchedAs::default()
                    }),
                    started_by,
                    ..SessionOrigin::default()
                },
            },
            size,
            client,
        )
    }

    /// The row of `session`, which a request to bring it back names.
    fn ended_row(&self, session: u64) -> std::result::Result<LostRow, String> {
        let unknown = || "That session is not one that ended.".to_owned();
        records::ended_row(
            &self.ledger.store(),
            session_id(session).ok_or_else(unknown)?,
        )
        .map_err(|err| err.to_string())?
        .ok_or_else(unknown)
    }

    /// The code `record`'s agent crashed with, when that is the user's to see
    /// to and not its parent's.
    pub(crate) fn users_crash(
        &self,
        record: &SessionRecord,
    ) -> std::result::Result<Option<i32>, String> {
        records::users_crash(&self.ledger.store(), record).map_err(|err| err.to_string())
    }

    /// The sessions whose agent crashed, that are the user's to see to and
    /// that were not resumed since (`session:crashed`).
    pub fn crashed(&self) -> std::result::Result<Vec<SessionRecord>, String> {
        records::crashed_sessions(&self.ledger.store()).map_err(|err| err.to_string())
    }

    /// The running session whose row holds `conversation` now, if any: the
    /// one a reopening of that conversation shows instead of starting a
    /// second process on it.
    pub(crate) fn running_with(
        &self,
        conversation: &str,
    ) -> std::result::Result<Option<SessionRecord>, String> {
        let rows = records::running_in_conversation(&self.ledger.store(), conversation)
            .map_err(|err| err.to_string())?;
        let held: Vec<SessionId> = self
            .sessions
            .list()
            .iter()
            .map(|session| session.id())
            .collect();
        rows.into_iter()
            .find(|id| held.contains(id))
            .map(|id| self.record(id).map_err(|err| err.to_string()))
            .transpose()
    }

    /// The checks a conversation to reopen has to pass, made here rather
    /// than trusted from the client: an agent asked to resume a conversation
    /// it cannot find fails in a fresh terminal, and a sentence is better.
    fn resumable(&self, conversation_id: &str) -> std::result::Result<HistorySession, String> {
        let history = records::read_history_session(&self.ledger.store(), conversation_id)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "That session is no longer in History.".to_owned())?;
        let agent = self.find_backend(&history.backend).map_or_else(
            || history.backend.to_string(),
            |backend| backend.name().to_owned(),
        );
        if history.project == crate::history::index::UNKNOWN_FOLDER {
            return Err(format!(
                "Floti does not know which folder this {agent} conversation ran in, so it cannot be resumed."
            ));
        }
        if !history.project_exists || !Path::new(&history.project).is_dir() {
            return Err(format!(
                "{} is no longer on disk. {agent} can only resume this conversation in the folder it ran in.",
                history.project
            ));
        }
        // The backend says, by the conversation's id: the path the index
        // saved is where its record was at the last pass, and an agent may
        // have moved or compressed it since (Codex compresses older
        // rollouts in place). A backend with no history of its own has only
        // that path to go by.
        let held = match self
            .find_backend(&history.backend)
            .and_then(|backend| backend.history())
        {
            Some(source) => source.holds(&history.session_id).map_err(|err| {
                format!(
                    "Floti could not look for this conversation in {agent}'s folder, so it was not resumed: {err}"
                )
            })?,
            None => history
                .transcript_file
                .as_deref()
                .is_some_and(|file| Path::new(file).is_file()),
        };
        if !held {
            return Err(format!(
                "{agent} deleted this conversation, so it cannot be resumed. What you typed is still in History."
            ));
        }
        Ok(history)
    }

    /// Every launch: the name made unique against the running sessions, the
    /// backend's composition in a launch folder of its own, and the session
    /// started at the client's size.
    fn run(
        &self,
        plan: Plan,
        size: TermSize,
        client: Option<ClientId>,
    ) -> std::result::Result<LaunchedSession, String> {
        let Plan {
            backend,
            folder,
            name,
            prompt,
            mut composition,
            model_asked,
            resume,
            families_off,
            mut origin,
        } = plan;
        let mut warnings = Vec::new();
        self.choose_model_to_run(
            backend.as_ref(),
            &mut composition,
            resume.as_deref(),
            model_asked,
            &mut warnings,
        )?;
        let on_local_model = composition.local_model.is_some();
        if let Some(refusal) =
            crate::agent::local_model_refused(backend.as_ref(), composition.model.as_deref())
        {
            return Err(refusal);
        }
        if !folder.is_dir() {
            return Err(format!(
                "{} is not a folder on this host.",
                folder.display()
            ));
        }
        // Before the spawn, so the row holds the branch the session started
        // on whatever it checks out afterwards.
        origin.branch = read_git_branch(&folder);
        let taken = self.taken_labels(None);
        let name = unique_session_name(&name, taken.iter().map(String::as_str));
        // A child is given the line its parent's Remote Control name makes; a
        // session a person launches from a profile with Remote Control on runs
        // it under its own name. An agent without Remote Control runs without.
        origin.remote_control_name = if backend.remote_control() {
            origin.remote_control_name.take().or_else(|| {
                (origin.parent.is_none() && self.profile_remote_control(origin.profile_id))
                    .then(|| name.clone())
            })
        } else {
            None
        };
        composition
            .remote_control
            .clone_from(&origin.remote_control_name);
        // Granted before the backend composes the launch, which writes the
        // token into the launch's own folder.
        let mut excluded = self.families_off_for(origin.profile_id);
        excluded.extend(families_off);
        let scope = GrantScope {
            reports_to_parent: origin.parent.is_some(),
            // One that can change to them is given the way whatever it runs on.
            direct: on_local_model || (backend.local_models() && backend.crosses_to_local_models()),
        };
        let (grant, tools_warning) = self.grant_agent_tools(&backend, &excluded, scope);
        composition.agent_tools = grant
            .as_ref()
            .map(|(_, grant)| grant.servers.clone())
            .unwrap_or_default();
        composition.local_models = grant.as_ref().and_then(|(_, grant)| grant.direct.clone());
        if backend.local_models_listed_at_launch()
            && composition.local_models.is_some()
            && composition.local_model_list.is_empty()
        {
            let tools = self.agent_tools.get();
            let list = tools.and_then(|tools| tools.local_models_given(true));
            composition.local_model_list = list.unwrap_or_default();
        }
        // A session on a local model can say nothing without the way to it.
        if composition.local_models.is_none() && on_local_model {
            if let Some((tools, grant)) = &grant {
                tools.failed(grant.id);
            }
            return Err(NO_WAY_TO_LOCAL_MODELS.to_owned());
        }
        // A session given the agents family is told how to use `floti agent`,
        // whatever started it.
        composition.agent_guide = composition
            .agent_tools
            .iter()
            .any(|server| server.name == FAMILY);
        // A session given floti-sessions is asked to title itself.
        composition.title_guide = composition
            .agent_tools
            .iter()
            .any(|server| server.name == SESSIONS_FAMILY);
        // A session given floti-desktop is told the rules for Floti itself.
        composition.desktop_guide = composition
            .agent_tools
            .iter()
            .any(|server| server.name == DESKTOP_FAMILY);
        // A session given the artifacts family is given the skill for it.
        composition.artifacts_skill = shipped_skills::artifacts_on(&composition.agent_tools);
        // What it was launched with, for the session's Details: every
        // launch but a plain command line's, which runs no agent.
        origin.launched = (!is_plain_command(backend.as_ref())).then(|| {
            let preset = origin.launched.take().unwrap_or_default();
            LaunchedAs {
                agent_file: preset.agent_file,
                model: composition.model.clone(),
                effort: composition.effort.clone(),
                allowed_tools: composition.allowed_tools.clone(),
                disallowed_tools: composition.disallowed_tools.clone(),
                tools: composition
                    .agent_tools
                    .iter()
                    .map(|server| server.name.clone())
                    .collect(),
                worktree: preset.worktree
                    || origin.parent.as_ref().is_some_and(|link| link.worktree),
            }
        });
        let grant = grant.map(|(tools, grant)| (tools, grant.id));
        // What `floti agent` needs in the session's environment, added to the
        // launch the backend composed.
        let servers = composition.agent_tools.clone();
        let with_agent_env = |mut launch: Launch| {
            self.give_agent_env(&mut launch.spec.env, &servers);
            launch
        };
        // A launch whose rules the hook decides is given them in its launch
        // folder, from the composition as it now stands.
        let hook_rules = backend.hook().map(|binding| {
            let home = std::env::home_dir().unwrap_or_else(|| folder.clone());
            let (working, mut composition) = (folder.clone(), composition.clone());
            // A launch that names no mode runs in the one the agent's own
            // settings give it. Where the agent has a judge of its own, the
            // hook then leaves what no rule names to the agent, as Auto
            // does, rather than asking about it under a mode nobody chose.
            if composition.permission_mode.is_none() && backend.has_auto() {
                composition.permission_mode = Some(PermissionMode::Auto);
            }
            move |launch_folder: &Path| {
                let skills = binding.skill_folders(&working, launch_folder, &composition.overlays);
                launch_rules(&working, launch_folder, &composition, &skills, &home)
            }
        });
        let reopened = resume.clone();
        let started = match resume {
            Some(conversation_id) => {
                let request = ResumeRequest {
                    conversation_id,
                    folder,
                    prompt,
                    composition,
                };
                self.launch_in_folder(
                    &backend,
                    name,
                    size,
                    client,
                    origin,
                    hook_rules,
                    |launch_folder| {
                        let resumer = backend.resumer().ok_or_else(|| {
                            Error::Refused(format!(
                                "{} cannot resume a conversation.",
                                backend.name()
                            ))
                        })?;
                        resumer.resume(&request, launch_folder).map(with_agent_env)
                    },
                )
            }
            None => {
                let request = LaunchRequest {
                    folder,
                    name: name.clone(),
                    prompt,
                    composition,
                };
                self.launch_in_folder(
                    &backend,
                    name,
                    size,
                    client,
                    origin,
                    hook_rules,
                    |launch_folder| backend.launch(&request, launch_folder).map(with_agent_env),
                )
            }
        };
        match (started, grant) {
            (Ok((mut launched, id)), grant) => {
                if let Some(conversation_id) = &reopened {
                    self.goes_on(id, conversation_id);
                }
                if let Some((tools, grant)) = grant {
                    // Kept with the row for a host after this one, should the
                    // session outlive this host.
                    if let Some(kept) = tools.kept(grant)
                        && let Err(err) =
                            records::record_agent_tools(&self.ledger.store(), id, &kept)
                    {
                        log_line!("floti host: {err}");
                    }
                    tools.started(grant, id);
                }
                warnings.append(&mut launched.warnings);
                warnings.extend(tools_warning);
                launched.warnings = warnings;
                Ok(launched)
            }
            (Err(err), grant) => {
                if let Some((tools, grant)) = grant {
                    tools.failed(grant);
                }
                Err(err.to_string())
            }
        }
    }

    /// Settles which model a launch runs on, for an agent that can run on local
    /// ones: a conversation reopened goes on with the one it had. A model is a
    /// local one where Floti finds it or the conversation's record says so, and
    /// any other of such a name is the agent's own.
    ///
    /// One that is on this computer no more never becomes another: a new session
    /// is refused, and a conversation opens on it all the same, to be told so
    /// when it asks. An agent that could not go from it to another is refused.
    ///
    /// It waits for the first look for models only where the launch needs one.
    fn choose_model_to_run(
        &self,
        backend: &dyn AgentBackend,
        composition: &mut Composition,
        resume: Option<&str>,
        asked: bool,
        warnings: &mut Vec<String>,
    ) -> std::result::Result<(), String> {
        if !backend.local_models() {
            return Ok(());
        }
        let mut was_on_one = false;
        if let Some(conversation) = resume {
            let recorded = backend.recorded_model(conversation);
            let given = composition.model.take();
            composition.model = Reopened {
                agent: backend.name(),
                recorded: recorded.as_ref(),
                given: given.as_deref(),
                asked,
                crosses: backend.crosses_to_local_models(),
            }
            .model()?;
            was_on_one = !asked && matches!(recorded, Some(RecordedModel::Local(_)));
            // The effort was meant for the model given.
            if composition.model != given
                && !was_on_one
                && let Some(model) = &composition.model
            {
                let takes = backend.efforts_of(model);
                composition.effort.take_if(|effort| !takes.contains(effort));
            }
        }
        let Some(id) = composition.model.as_deref().and_then(local_model_id) else {
            return Ok(());
        };
        let model = composition.model.as_deref().unwrap_or_default();
        let is_listed = !was_on_one && !is_local_model_of(backend, model);
        let tools = self.agent_tools.get();
        let mut list = tools.and_then(|tools| tools.local_models_given(!is_listed));
        let found = list.iter().flatten().find(|model| model.id == id);
        let found = match (found, tools) {
            (Some(found), _) => Ok(found.clone()),
            // It can be on a server that was away until now.
            (None, Some(tools)) if !is_listed => tools.find_local_model(id),
            _ => Err(local::gone(id)),
        };
        // Its own list may not have been read yet.
        let is_its_own = || {
            is_listed || {
                backend.choices_read_within(LIST_WAIT);
                !was_on_one && !is_local_model_of(backend, model)
            }
        };
        let was_found = found.is_ok();
        composition.local_model = match found {
            Ok(model) => Some(model),
            Err(_) if is_its_own() => return Ok(()),
            Err(_) if list.is_none() => return Err(NO_WAY_TO_LOCAL_MODELS.to_owned()),
            Err(why) if asked || resume.is_none() || !backend.crosses_to_local_models() => {
                return Err(format!("{why} Choose another model."));
            }
            Err(why) => {
                warnings.push(format!("{why} Choose another with /model."));
                Some(LocalModelGiven::gone(id))
            }
        };
        if backend.needs_responses() {
            if composition
                .local_model
                .as_ref()
                .is_some_and(|model| !model.responses)
            {
                let server = tools.and_then(|tools| tools.server_of_local_model(id));
                return Err(servers::no_responses(&server.unwrap_or_default()));
            }
            list.iter_mut()
                .for_each(|list| list.retain(|model| model.responses));
        }
        composition.local_model_list = list.unwrap_or_default();
        // A file a server has too is not listed, and runs where it is named.
        if let Some(model) = &composition.local_model
            && was_found
            && !composition.local_model_list.contains(model)
        {
            composition.local_model_list.push(model.clone());
        }
        Ok(())
    }

    /// Composes a launch in a launch folder of its own and starts it. The
    /// folder belongs to the session from then on, which removes it when it
    /// ends; a launch that never started removes it here. A backend with a
    /// hook binding has the rules `hook_rules` builds for the folder written
    /// into it before the agent starts, is given the hook, and finds the
    /// folder in `FLOTI_LAUNCH_DIR`. Every launch, a command child's too, is
    /// marked as a session's by `FLOTI_SESSION`.
    #[allow(clippy::too_many_arguments)]
    fn launch_in_folder(
        &self,
        backend: &Arc<dyn AgentBackend>,
        name: String,
        size: TermSize,
        client: Option<ClientId>,
        origin: SessionOrigin,
        hook_rules: Option<impl FnOnce(&Path) -> Result<LaunchRules>>,
        compose: impl FnOnce(&LaunchFolder) -> Result<Launch>,
    ) -> Result<(LaunchedSession, SessionId)> {
        let launch_folder = LaunchFolder::create(&self.data)?;
        let started = self
            .give_hook(backend.as_ref(), hook_rules, &launch_folder)
            .and_then(|given| {
                let mut launch = compose(&launch_folder)?;
                launch.spec.env.push((SESSION_ENV.into(), "1".into()));
                if let Some(env) = self.session_env.get() {
                    // One the user has set themselves stays as they set it.
                    let set = launch.spec.env.iter().map(|(name, _)| name);
                    let own = unless_set(env(), set.chain(&self.inherited_names));
                    launch.spec.env.extend(own);
                }
                if let Some(given) = given {
                    launch.spec.args.extend(given.args);
                    launch.spec.env.extend(given.env);
                    launch.spec.env.push((
                        LAUNCH_DIR_ENV.into(),
                        launch_folder.path().as_os_str().to_owned(),
                    ));
                }
                // Checked as it will start, the hook's arguments on it, so
                // a launch past what the OS starts is refused here with a
                // sentence rather than failing in its terminal.
                launch.check_command_line(
                    backend.as_ref(),
                    &launcher::Native.command_line_rules(),
                    std::env::vars_os(),
                )?;
                Ok(launch)
            })
            .and_then(|launch| {
                let Launch {
                    spec,
                    overlays,
                    composed_instructions,
                    mut warnings,
                    not_taken,
                    first_message,
                } = launch;
                let conversation_id = spec.conversation_id.clone();
                // An agent's child has no client, so no device either: a quit
                // ends what a device started, never what an agent did. One an
                // agent started for the user is that user's, on the device
                // the agent's own session is of.
                let device = client
                    .and_then(|client| self.device_of(client))
                    .map(|device| device.fingerprint())
                    .or_else(|| self.device_over(origin.started_by?));
                let session = self.sessions.start(StartSession {
                    spec,
                    name,
                    size,
                    client,
                    conversation_id,
                    backend: backend.id().clone(),
                    origin,
                    opened_by: device.clone(),
                    opened_as: None,
                })?;
                if let Some(device) = device {
                    lock(&self.devices).sessions.insert(session.id(), device);
                }
                self.settle();
                if let Some(text) = first_message
                    && let Err(err) = self.queue_first(session.id(), &text)
                {
                    warnings.push(format!("The first message was not sent: {err}"));
                }
                self.has_started();
                Ok((
                    session,
                    overlays,
                    composed_instructions,
                    warnings,
                    not_taken,
                ))
            });
        let (session, overlays, composed_instructions, warnings, not_taken) = match started {
            Ok(started) => started,
            Err(err) => {
                let _ = launch_folder.remove();
                return Err(err);
            }
        };
        // The session's own process owns its files too, so a session that
        // outlives a crashed host keeps them.
        if let Err(err) = launch_folder.add_owner(session.pid()) {
            log_line!("floti host: {err}");
        }
        let launched = LaunchedSession {
            session: self.record(session.id())?,
            overlays,
            composed_instructions,
            warnings,
            not_taken,
        };
        #[cfg(any(test, feature = "testkit"))]
        crate::host_log::crash_after_session_if_asked(&self.data);
        Ok((launched, session.id()))
    }

    /// Writes the rules `rules` builds for `folder` into it and asks
    /// `backend`'s hook binding what gives the agent `floti hook`, for a
    /// backend that has one.
    fn give_hook(
        &self,
        backend: &dyn AgentBackend,
        rules: Option<impl FnOnce(&Path) -> Result<LaunchRules>>,
        folder: &LaunchFolder,
    ) -> Result<Option<Registration>> {
        let (Some(binding), Some(rules)) = (backend.hook(), rules) else {
            return Ok(None);
        };
        folder.write_rules(&rules(folder.path())?)?;
        let program = self.floti_program().ok_or_else(|| {
            Error::Refused(format!(
                "The session was not started: the host cannot find its own program, which applies {}'s rules.",
                backend.name()
            ))
        })?;
        binding
            .give(&HookCommand::new(program, binding.format()), folder)
            .map(Some)
    }

    /// Gives session `id` the name `label`, made unique against the other
    /// running sessions, or clears it with none. The row is renamed whether
    /// or not the session still runs: the row is the record.
    pub fn rename(
        &self,
        request: RenameSessionRequest,
    ) -> std::result::Result<SessionRecord, String> {
        let id = session_id(request.id)
            .ok_or_else(|| "This host does not know that session.".to_owned())?;
        let label = non_empty(request.label).map(|label| {
            let taken = self.taken_labels(Some(id));
            unique_session_name(&label, taken.iter().map(String::as_str))
        });
        let renamed = records::set_label(&self.ledger.store(), id, label.as_deref())
            .map_err(|err| err.to_string())?;
        if !renamed {
            return Err("This host does not know that session.".to_owned());
        }
        self.record(id).map_err(|err| err.to_string())
    }

    /// Gives session `id` the title its agent asked for, once it is one line
    /// of at most [`crate::session::TITLE_MAX`] characters. The row is the
    /// record, so a title is kept after the session ends. Answers the title
    /// as kept.
    ///
    /// # Errors
    ///
    /// A sentence saying why the title was refused, or that the session is
    /// not in the database. Nothing is written then.
    pub fn set_title(&self, id: SessionId, title: &str) -> std::result::Result<String, String> {
        let title = crate::session::session_title(title)?;
        let titled =
            records::set_title(&self.ledger.store(), id, &title).map_err(|err| err.to_string())?;
        if !titled {
            return Err("This host does not know that session.".to_owned());
        }
        self.title_revision.fetch_add(1, Ordering::SeqCst);
        Ok(title)
    }

    /// How many times an agent has titled its session since the host started.
    pub fn title_revision(&self) -> u64 {
        self.title_revision.load(Ordering::SeqCst)
    }

    /// Chooses what the user's phones are told of a session, or has it follow
    /// the default again. The row keeps it, so it outlasts this host and goes
    /// on with the conversation.
    pub fn set_notify(
        &self,
        request: SetNotifyRequest,
    ) -> std::result::Result<SessionRecord, String> {
        let unknown = || "This host does not know that session, or it runs a command.".to_owned();
        let id = session_id(request.session).ok_or_else(unknown)?;
        let kept = records::set_notify(&self.ledger.store(), id, request.level)
            .map_err(|err| err.to_string())?;
        if !kept {
            return Err(unknown());
        }
        self.notify_moved();
        self.record(id).map_err(|err| err.to_string())
    }

    /// What phones are told of some session has changed: its own level or the
    /// default.
    pub fn notify_moved(&self) {
        self.notify_revision.fetch_add(1, Ordering::SeqCst);
    }

    /// How many times that has happened since the host started.
    pub fn notify_revision(&self) -> u64 {
        self.notify_revision.load(Ordering::SeqCst)
    }

    /// How many times a stopped child stopped being kept since the host
    /// started.
    pub fn kept_revision(&self) -> u64 {
        self.kept_revision.load(Ordering::SeqCst)
    }

    /// A stopped child stopped being kept.
    fn kept_moved(&self) {
        self.kept_revision.fetch_add(1, Ordering::SeqCst);
    }

    /// A person's Remove on stopped children their parents kept: each of
    /// `ids` that is a kept child leaves every client's tree. It ends nothing
    /// and deletes nothing. Answers how many were kept.
    pub fn remove_kept(&self, ids: &[u64]) -> usize {
        let ids: Vec<SessionId> = ids.iter().filter_map(|id| session_id(*id)).collect();
        self.unkeep(&ids)
    }

    /// Session `id`, while it runs.
    pub fn running(&self, id: u64) -> std::result::Result<Arc<Session>, String> {
        session_id(id)
            .and_then(|id| self.sessions.get(id))
            .ok_or_else(|| format!("Session {id} is not running on this host."))
    }

    /// Ends session `id` as a person's Stop does: its tree is asked
    /// politely, then ended, for the agent of session `agent` where one asked:
    /// a child's parent is told who stopped it. A session that has ended is
    /// closed already. Where its turn is stopped first, that and its end go on
    /// after this returns.
    pub fn end(&self, request: &CloseSessionRequest, agent: Option<SessionId>) {
        let Ok(session) = self.running(request.id) else {
            return;
        };
        self.note_asked_stop(session.id(), agent);
        let Some(folder) = self.to_stop_first(&session) else {
            session.close();
            return;
        };
        // What waits for its turn to end is not its next one.
        session.begin_ending();
        let ending = Arc::clone(&session);
        let begun = std::thread::Builder::new()
            .name(format!("session {} ending", session.id()))
            .spawn(move || {
                children::stop_and_wait(&folder);
                ending.close();
            });
        if begun.is_err() {
            session.close();
        }
    }

    /// Session `id`'s row and the name of the agent it runs, for asking
    /// before it is ended.
    pub fn describe(&self, id: u64) -> Option<(SessionRecord, String)> {
        let record = self.record(session_id(id)?).ok()?;
        let agent = self.find_backend(&record.backend).map_or_else(
            || record.backend.to_string(),
            |backend| backend.name().to_owned(),
        );
        Some((record, agent))
    }

    /// `client`'s terminal for session `id` is now this size.
    pub fn resize(
        &self,
        client: ClientId,
        request: SessionResizeRequest,
    ) -> std::result::Result<(), String> {
        self.running(request.id)?
            .resize(client, TermSize::new(request.cols, request.rows))
            .map_err(|err| err.to_string())
    }

    /// Session `request.host_session_id` takes the size `client` asks for,
    /// which may only be watching it.
    pub fn take_size(
        &self,
        client: ClientId,
        request: SessionTakeSizeRequest,
    ) -> std::result::Result<(), String> {
        self.running(request.host_session_id)?
            .take_size(
                client,
                TermSize::new(request.cols, request.rows),
                &self.others_of(client),
            )
            .map_err(|err| err.to_string())
    }

    /// `client` gives back the size it asked for in session `id`.
    pub fn give_size(&self, client: ClientId, id: u64) -> std::result::Result<(), String> {
        self.running(id)?
            .give_size(client, &self.others_of(client))
            .map_err(|err| err.to_string())
    }

    /// Plain terminal `request.id` takes the size `client` asks for, as a
    /// session does ([`Self::take_size`]).
    pub fn take_terminal_size(
        &self,
        client: ClientId,
        request: PtermTakeSizeRequest,
    ) -> std::result::Result<(), String> {
        self.open_terminal_at(request.id)?
            .take_size(
                client,
                TermSize::new(request.cols, request.rows),
                &self.others_of(client),
            )
            .map_err(|err| err.to_string())
    }

    /// `client` gives back the size it asked for in plain terminal `id`.
    pub fn give_terminal_size(&self, client: ClientId, id: u64) -> std::result::Result<(), String> {
        self.open_terminal_at(id)?
            .give_size(client, &self.others_of(client))
            .map_err(|err| err.to_string())
    }

    /// Plain terminal `id`, while its shell runs.
    pub fn open_terminal_at(&self, id: u64) -> std::result::Result<Arc<Session>, String> {
        self.terminals
            .get(id)
            .ok_or_else(|| format!("Terminal {id} is not open on this host."))
    }

    /// `client`'s connection ended: no session or plain terminal keeps
    /// anything of its.
    pub fn client_left(&self, client: ClientId) {
        for session in self
            .sessions
            .list()
            .into_iter()
            .chain(self.terminals().list())
        {
            session.client_left(client);
        }
    }

    /// The grid session `id`'s terminal has now, which a client that only
    /// watches it draws its screen at.
    pub fn size(&self, id: u64) -> std::result::Result<TermSize, String> {
        Ok(self.running(id)?.size())
    }

    /// Each running session as an activity pass joins it.
    pub fn views(&self) -> Vec<HostedView> {
        let store = self.ledger.store();
        self.sessions
            .list()
            .iter()
            .filter_map(|session| {
                let record = records::read_record(&store, session.id()).ok()?;
                let conversation = records::current_conversation(&store, session.id())
                    .ok()
                    .flatten();
                let backend = self.find_backend(&record.backend);
                let origin = backend.map(|backend| backend.status_origin());
                let (report, hook) = signals_of(session, backend);
                Some(HostedView {
                    id: record.id,
                    parent: record.parent_id,
                    is_command: record.command.is_some(),
                    backend: record.backend.clone(),
                    pty_pid: session.pid(),
                    conversation_id: conversation,
                    started_at_ms: parse_instant(&record.started_at),
                    label: label_of(&record),
                    cwd: record.cwd,
                    report,
                    hook,
                    reports_first: origin == Some(StatusOrigin::OwnReports),
                })
            })
            .collect()
    }

    /// The live records of each backend that keeps them.
    pub fn registries(&self) -> Vec<(BackendId, Knowable<Vec<LiveRecord>>)> {
        self.backends
            .iter()
            .filter_map(|backend| {
                backend
                    .registry()
                    .map(|records| (backend.id().clone(), records))
            })
            .collect()
    }

    /// Session `id` is in `conversation_id` now, as its records say.
    pub fn note_conversation(&self, id: u64, conversation_id: &str) {
        let Some(id) = session_id(id) else {
            return;
        };
        if let Err(err) = records::record_conversation(&self.ledger.store(), id, conversation_id) {
            log_line!("floti host: {err}");
        }
    }

    /// What the last run left running, until a client answers for it; null
    /// when there was nothing or it has been answered. A row whose profile
    /// or title cannot be read is still offered, saying so: an unreadable
    /// profile is a problem on its row (`profile_problem`), never "deleted",
    /// and an unreadable title is `title_unreadable`, never "none".
    pub fn restorable(&self) -> Option<RestoreOffer> {
        let offer = self.ledger.offer();
        let lost = offer.as_ref().filter(|lost| !lost.is_empty())?;
        let store = self.ledger.store();
        let sessions = lost
            .iter()
            .map(|row| {
                let (profile, profile_problem) = match row.profile_id {
                    None => (None, None),
                    Some(id) => match records::profile_name(&store, id) {
                        Ok(name) => (name, None),
                        Err(err) => (
                            None,
                            Some(format!(
                                "Floti couldn’t read the profile this session started with ({err}). It can only be restored without the profile."
                            )),
                        ),
                    },
                };
                let (title, title_unreadable) = match row.conversation_id.as_deref() {
                    None => (None, false),
                    Some(conversation) => {
                        match records::read_history_session(&store, conversation) {
                            Ok(session) => (session.map(history_title), false),
                            Err(err) => {
                                log_line!(
                                    "floti host: the restore offer has no title for a session: {err}"
                                );
                                (None, true)
                            }
                        }
                    }
                };
                RestorableSession {
                    id: u64::try_from(row.id.0).unwrap_or(0),
                    name: row.name.clone(),
                    cwd: row.cwd.clone(),
                    branch: row.branch.clone(),
                    profile_gone: row.profile_id.is_some()
                        && profile.is_none()
                        && profile_problem.is_none(),
                    profile,
                    profile_problem,
                    last_at: None,
                    blocked: self.blocked(row),
                    agent: row.agent.clone(),
                    agent_problem: row
                        .agent
                        .as_deref()
                        .and_then(|agent| self.agent_problem(agent)),
                    title,
                    title_unreadable,
                    conversation_id: row.conversation_id.clone(),
                }
            })
            .collect();
        // The host cannot yet see conversations running elsewhere, so it
        // counts none rather than guess.
        Some(RestoreOffer {
            sessions,
            elsewhere: 0,
            lost_at: self.ledger.lost_at(),
        })
    }

    /// Why a lost session cannot be reopened, as a sentence, or `None`.
    fn blocked(&self, row: &LostRow) -> Option<String> {
        self.reopener(row).err()
    }

    /// The backend that reopens a lost session: the one its row recorded
    /// (Claude Code for a row from before the host recorded backends, see
    /// `records::recorded_backend`). A row naming a backend this host does
    /// not have is not reopened by another one, which would not know its
    /// conversation; the offer says so instead.
    fn reopener(&self, row: &LostRow) -> std::result::Result<Arc<dyn AgentBackend>, String> {
        if row.conversation_id.is_none() {
            return Err(
                "Floti does not know which conversation this was, so it cannot be resumed."
                    .to_owned(),
            );
        }
        if !Path::new(&row.cwd).is_dir() {
            return Err(format!("{} is no longer on disk.", row.cwd));
        }
        let backend = self.find_backend(&row.backend).ok_or_else(|| {
            format!(
                "This conversation needs {}, which is not on this host.",
                row.backend
            )
        })?;
        if backend.resumer().is_none() {
            return Err(format!("{} cannot resume a conversation.", backend.name()));
        }
        Ok(Arc::clone(backend))
    }

    /// Reopens the sessions asked for, each through its backend's resume in
    /// the folder its row recorded, and answers the offer: it is not offered
    /// again, whether some, none or all were asked for. A parent is reopened
    /// before the children it started, so each comes back under it. One whose
    /// conversation a running session already holds is not started a second
    /// time; the answer names that session (`running`) instead.
    pub fn restore(
        &self,
        client: ClientId,
        request: RestoreSessionsRequest,
    ) -> RestoreSessionsResult {
        let _reopening = lock(&self.reopening);
        let answered = self.ledger.offer().take();
        let mut result = RestoreSessionsResult {
            restored: Vec::new(),
            failed: Vec::new(),
            running: Vec::new(),
        };
        let mut asked = Vec::new();
        for wanted in request.sessions {
            let row = answered.as_ref().and_then(|lost| {
                lost.iter()
                    .find(|row| u64::try_from(row.id.0) == Ok(wanted.id))
            });
            let Some(row) = row else {
                result.failed.push(UnrestoredSession {
                    id: wanted.id,
                    name: String::new(),
                    reason: match answered {
                        Some(_) => format!("Session {} is not one of those to resume.", wanted.id),
                        None => "This has already been answered.".to_owned(),
                    },
                });
                continue;
            };
            asked.push((wanted, row));
        }
        for (wanted, row) in records::parents_first(asked, |(_, row)| row) {
            let running = row
                .conversation_id
                .as_deref()
                .map(|conversation| self.running_with(conversation))
                .transpose()
                .map(Option::flatten);
            match running {
                Ok(Some(session)) => {
                    result.running.push(AlreadyRunning {
                        from: wanted.id,
                        session,
                    });
                    continue;
                }
                Ok(None) => {}
                Err(reason) => {
                    result.failed.push(UnrestoredSession {
                        id: wanted.id,
                        name: row.name.clone(),
                        reason,
                    });
                    continue;
                }
            }
            match self.reopen(
                row,
                &wanted,
                "Restore it without its profile to have it back.",
                client,
            ) {
                Ok(launched) => result.restored.push(RestoredSession {
                    from: wanted.id,
                    launched,
                }),
                Err(reason) => result.failed.push(UnrestoredSession {
                    id: wanted.id,
                    name: row.name.clone(),
                    reason,
                }),
            }
        }
        result
    }

    /// A session that was lost or ended reopened as it was launched: its row's folder, name,
    /// profile, permission mode and agent, the agent composed from its file
    /// as it reads now ([`Hosted::reopen_as_agent`]), or left out when the
    /// person chose to restore it without (`without_agent`), which the offer
    /// leaves to them when it names the agent's problem. A profile deleted
    /// since is said rather than refused; the conversation is still worth
    /// having back. A profile that cannot be read refuses it, unless the
    /// person chose to restore it without (`without_profile`), which the
    /// offer leaves to them when it names that problem; `otherwise` says how.
    ///
    /// A child comes back as the child it was ([`Hosted::link_again`]), with
    /// the limits it had. Under a parent that runs, no device started it, so
    /// none ends it by quitting, as when its parent started it.
    fn reopen(
        &self,
        row: &LostRow,
        wanted: &SessionToRestore,
        otherwise: &str,
        client: ClientId,
    ) -> std::result::Result<LaunchedSession, String> {
        let size = TermSize::new(wanted.cols, wanted.rows);
        let without_agent = wanted.without_agent;
        let backend = self.reopener(row)?;
        let link = row
            .parent
            .as_ref()
            .map(|link| self.link_again(row.id, link))
            .transpose()?;
        let profile_id = row.profile_id.filter(|_| !wanted.without_profile);
        let profile = match profile_id.and_then(|id| u64::try_from(id).ok()) {
            None => None,
            Some(id) => records::read_profile(&self.ledger.store(), id).map_err(|err| {
                format!(
                    "Floti couldn’t read the profile this session started with ({err}). {otherwise}"
                )
            })?,
        };
        let mut composition = composition_of(profile.as_ref(), backend.id());
        composition.permission_mode = row.permission_mode;
        let mut families_off = Vec::new();
        let mut agent = None;
        let mut agent_file = None;
        let mut agent_warning = None;
        // It comes back as its agent, as the agent's file reads now, unless
        // the person chose to restore it without.
        if let Some(name) = row.agent.as_deref().filter(|_| !without_agent) {
            let (reopened, warning) = self.reopen_as_agent(
                name,
                backend.as_ref(),
                profile.as_ref(),
                row.permission_mode,
            )?;
            if let Some(reopened) = reopened {
                composition = reopened.composition;
                // A child had the agents family as a child, and keeps it.
                if link.is_none() {
                    families_off = reopened.families_off;
                }
                agent = Some(reopened.agent);
                agent_file = reopened.file;
            }
            agent_warning = warning;
        }
        // On the model it had, whatever its profile or its agent gives a new
        // one now. Until it has said something its record names none.
        if let Some(launched) = &row.launched {
            composition.model.clone_from(&launched.model);
            composition.effort.clone_from(&launched.effort);
        }
        // An agent's child is launched as one again: with only the servers
        // its launch gives it.
        composition.unattended = link.is_some();
        composition.child = link.as_ref().map(|link| {
            self.child_instructions(link.session, row.agent.as_deref(), backend.as_ref())
        });
        let tells_its_start = backend.status_origin().tells_its_start();
        let under_its_parent = link
            .as_ref()
            .is_some_and(|link| self.parent_runs(link.session));
        let client = (!under_its_parent).then_some(client);
        let mut launched = self.run(
            Plan {
                backend,
                folder: PathBuf::from(&row.cwd),
                name: row.name.clone(),
                prompt: None,
                composition,
                model_asked: false,
                resume: row.conversation_id.clone(),
                families_off,
                origin: SessionOrigin {
                    project_path: row.project_path.clone(),
                    profile_id,
                    permission_mode: row.permission_mode.map(records::permission_mode_name),
                    agent,
                    launched: Some(LaunchedAs {
                        agent_file,
                        ..LaunchedAs::default()
                    }),
                    // The line it ran Remote Control under, so a child of a
                    // Remote Control parent comes back on it as well.
                    remote_control_name: row.remote_control_name.clone(),
                    parent: link.clone(),
                    goes_on: Some(row.id),
                    ..SessionOrigin::default()
                },
            },
            size,
            client,
        )?;
        if row.extra_starts > 0
            && let Some(id) = session_id(launched.session.id)
            && let Err(err) = allow_starts(&self.ledger.store(), id, row.extra_starts)
        {
            log_line!("floti host: {err}");
        }
        if let Some(link) = &link {
            self.child_reopened(link, launched.session.id, tells_its_start)
                .map_err(|_| {
                    "The session that started it ended while it was reopened, so it ended with it."
                        .to_owned()
                })?;
        }
        if profile_id.is_some() && profile.is_none() {
            launched.warnings.insert(
                0,
                format!(
                    "The profile {} was started with no longer exists, so it was resumed without one.",
                    row.name
                ),
            );
        }
        if let Some(warning) = agent_warning {
            launched.warnings.insert(0, warning);
        }
        Ok(launched)
    }

    /// Ends every session and plain terminal, as stopping the host does. A
    /// plain stop records each row as exited first, so none is offered for
    /// restore; a stop for an update leaves the rows running, for the next
    /// start to find lost and offer once. Either way each whole process tree
    /// ends. A restart for an update, and a relaunch on a new floti, let go
    /// of the keeper instead, leaving every session and plain terminal
    /// running there with its row, for the next host to take back; without
    /// a keeper each is a stop for an update. Only the first stop does
    /// anything.
    pub fn stop(&self, reason: HostStopReason) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        let reason = match (reason, &self.keeper) {
            (HostStopReason::Restart | HostStopReason::Relaunch, Some(keeper)) => {
                // From here no exit writes its row: what the keeper holds
                // runs on, and the next host records what ends meanwhile.
                self.ledger.freeze();
                keeper.let_go();
                return;
            }
            (HostStopReason::Restart | HostStopReason::Relaunch, None) => HostStopReason::Update,
            (reason, _) => reason,
        };
        // From here no session starts and no exit writes its row.
        self.ledger.freeze();
        self.terminals.end_all();
        // A session that wrote its row just before the freeze joins the
        // list a moment later, so look twice.
        for _ in 0..2 {
            let running = self.sessions.list();
            if reason == HostStopReason::Stop {
                let ids: Vec<SessionId> = running.iter().map(|session| session.id()).collect();
                if let Err(err) =
                    records::record_stopped(&self.ledger.store(), &ids, StoppedBy::Floti)
                {
                    log_line!("floti host: {err}");
                }
            }
            for session in &running {
                if let Err(err) = session.end_now() {
                    log_line!("floti host: {err}");
                }
            }
            for session in &running {
                session.wait_exit(STOP_WAIT);
            }
        }
        for terminal in self.terminals.list() {
            terminal.wait_exit(STOP_WAIT);
        }
        // A deliberate stop ends the keeper too, and anything it still held.
        if let Some(keeper) = &self.keeper {
            keeper.shutdown();
        }
    }
}

/// A host that goes away without being stopped, such as one whose run was
/// dropped by a panic, leaves its sessions running in the keeper for the
/// next host to take back. Without a keeper it ends every process it
/// started, and leaves the rows running, as a stop for an update leaves
/// them, so the next start offers them back.
impl Drop for Hosted {
    fn drop(&mut self) {
        if self.keeper.is_none() {
            self.stop(HostStopReason::Update);
        }
    }
}

/// The family `id` is of, where `parents` gives each session with the one that
/// started it: a parent that is not among them is none.
fn family_in(parents: &[(u64, Option<u64>)], id: u64) -> Vec<u64> {
    let parent_of = |id: u64| {
        parents
            .iter()
            .find(|(each, _)| *each == id)
            .and_then(|(_, parent)| *parent)
            .filter(|parent| parents.iter().any(|(each, _)| each == parent))
    };
    // A chain is no longer than the list, whatever the rows say.
    let top = |id: u64| (0..parents.len()).fold(id, |at, _| parent_of(at).unwrap_or(at));
    let family = top(id);
    let mut members: Vec<u64> = parents
        .iter()
        .map(|(each, _)| *each)
        .filter(|each| top(*each) == family)
        .collect();
    members.sort_by_key(|each| *each != id);
    members
}

/// What a host took back from the keeper the last one left.
#[derive(Default)]
struct TakenBack {
    /// The sessions taken back.
    sessions: Vec<SessionId>,
    /// The device whose quit ends each session and plain terminal taken back,
    /// as its label in the keeper says, by fingerprint.
    opened: Vec<(HeldKind, SessionId, String)>,
}

/// Takes back what the keeper the last host left holds: each session whose
/// row is still running and each plain terminal, under the id it had. A
/// program that ended while no host was there has its end recorded, and one
/// nothing here knows is ended.
fn take_back(
    keeper: &Keeper,
    ledger: &HostLedger,
    sessions: &SessionHost,
    terminals: &Terminals,
) -> Result<TakenBack> {
    use crate::session::SessionLedger as _;
    let held = keeper.reattach();
    if held.is_empty() {
        return Ok(TakenBack::default());
    }
    let running = records::running_ids(&ledger.store())?;
    let link = keeper.link()?;
    let mut taken = TakenBack::default();
    for program in held {
        let handle = program.handle;
        let Some(label) = program.label.clone() else {
            match program.exit {
                Some(_) => link.forget(handle),
                None => link.discard(handle),
            }
            continue;
        };
        let id = SessionId(label.id);
        if let Some(exit) = &program.exit {
            if label.kind == HeldKind::Session
                && let Err(err) = ledger.finished(id, exit)
            {
                log_line!("floti host: {err}");
            }
            link.forget(handle);
            continue;
        }
        let adopted = match label.kind {
            HeldKind::Session if running.contains(&id) => sessions.adopt(program, &label),
            HeldKind::Terminal => terminals.adopt(program, &label),
            HeldKind::Session => {
                link.discard(handle);
                continue;
            }
        };
        match adopted {
            Ok(session) => {
                if label.kind == HeldKind::Session {
                    taken.sessions.push(session.id());
                }
                if let Some(device) = label.opened_by.clone() {
                    taken.opened.push((label.kind, session.id(), device));
                }
            }
            Err(err) => {
                log_line!("floti host: {err}");
                link.discard(handle);
            }
        }
    }
    Ok(taken)
}

/// A conversation from history to start a session in again.
struct Reopening<'a> {
    history: &'a HistorySession,
    /// The agent to compose it as again, if any.
    agent: Option<AgentDefinition>,
    /// The mode it runs in; none is what the agent's own settings give.
    mode: Option<PermissionMode>,
    starting: Starting,
    /// The session whose agent resumes it for the user, when one does.
    started_by: Option<SessionId>,
}

/// What a profile gives a launch on `backend`: its overlays, its access as
/// further folders, its permission mode and agent, and the model and effort
/// it keeps for that backend, and Pi's options. Another backend's model and effort are never
/// given, so one provider's choices never reach another's CLI. No profile
/// gives nothing.
fn composition_of(profile: Option<&Profile>, backend: &BackendId) -> Composition {
    let Some(profile) = profile else {
        return Composition::default();
    };
    Composition {
        overlays: paths(&profile.overlays),
        extra_folders: paths(&profile.access),
        model: choices::entry(&profile.models, backend).cloned(),
        effort: choices::entry(&profile.efforts, backend).cloned(),
        pi: profile.pi.clone().unwrap_or_default(),
        local_models: None,
        local_model: None,
        local_model_list: Vec::new(),
        permission_mode: profile.permission_mode,
        agent: profile.agent.clone(),
        // Granted per launch, in `run`: a profile names no token.
        agent_tools: Vec::new(),
        // Only an agent names these.
        allowed_tools: Vec::new(),
        disallowed_tools: Vec::new(),
        instructions: None,
        // Set where the launch is made: they depend on who starts it.
        child: None,
        agent_guide: false,
        title_guide: false,
        desktop_guide: false,
        artifacts_skill: false,
        // Named in `run`, where the session's name is made unique.
        remote_control: None,
        // A session a person starts has a person at it.
        unattended: false,
    }
}

/// The launcher's model and effort (`chosen`) over `composition`, what the
/// profile and the agent give for `backend`, narrowed to what `backend`
/// takes. A null passes no flag. A model another of the host's backends
/// lists and `backend` does not is that provider's, not this one's, so the
/// composition's stays; a model nobody lists is one typed by hand and is
/// passed on. An effort the model on `backend` lacks leaves the
/// composition's where the model takes it, and none otherwise. Answers a
/// sentence where the effort chosen is not the one it starts with.
fn narrow_chosen(
    composition: &mut Composition,
    chosen: LaunchChoices,
    backend: &dyn AgentBackend,
    backends: &[Arc<dyn AgentBackend>],
) -> Option<String> {
    let model = non_empty(chosen.model).map(|model| model.trim().to_owned());
    composition.model = match model {
        Some(model) if belongs_elsewhere(&model, backend, backends) => composition.model.take(),
        model => model,
    };
    let takes = match composition.model.as_deref() {
        Some(model) => backend.efforts_of(model),
        None => backend.efforts_for_start(),
    };
    let previous = composition.effort.take();
    let chosen = chosen.effort?;
    if takes.contains(&chosen) {
        composition.effort = Some(chosen);
        return None;
    }
    composition.effort = previous.filter(|effort| takes.contains(effort));
    let on = composition.model.as_deref().unwrap_or(backend.name());
    Some(format!(
        "{on} has no {} effort, so the session started without it.",
        chosen.as_str()
    ))
}

/// Whether `model` is another backend's: one of `backends` other than
/// `backend` lists it, and `backend` does not.
fn belongs_elsewhere(
    model: &str,
    backend: &dyn AgentBackend,
    backends: &[Arc<dyn AgentBackend>],
) -> bool {
    // No backend's: refused where it cannot be run, never left out quietly.
    if local_model_id(model).is_some() {
        return false;
    }
    let lists = |each: &dyn AgentBackend| {
        each.models()
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(model))
    };
    !lists(backend)
        && backends
            .iter()
            .any(|other| other.id() != backend.id() && lists(other.as_ref()))
}

/// What a launch of `agent`, an agent file with a command line, carries:
/// no profile, the mode, and the agent's tool rules and body.
/// A plain command line takes none of the rules or the body, so carrying them
/// makes its launch refuse rather than start without them.
fn command_composition(agent: &AgentDefinition, mode: Option<PermissionMode>) -> Composition {
    let mut composition = Composition {
        permission_mode: mode,
        allowed_tools: agent.allowed_tools.clone(),
        disallowed_tools: agent.disallowed_tools.clone(),
        ..Composition::default()
    };
    let body = agent.instructions.trim();
    if !body.is_empty() {
        composition.instructions = Some(AgentInstructions {
            agent: agent.name.clone(),
            body: body.to_owned(),
        });
    }
    composition
}

fn paths(list: &[String]) -> Vec<PathBuf> {
    list.iter()
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .collect()
}

fn non_empty(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// What a session is called: its label, or its name when it has none.
pub(crate) fn label_of(record: &SessionRecord) -> String {
    record
        .label
        .clone()
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| record.name.clone())
}

/// What a reopened conversation's session is called, as History calls it: the
/// name the user gave it, else its agent's title, else the one made from its
/// prompts.
fn history_name(history: &HistorySession) -> String {
    let given = [&history.label, &history.agent_title]
        .into_iter()
        .flatten()
        .map(|given| sanitize_session_name(given))
        .find(|given| !given.is_empty());
    if let Some(given) = given {
        return given;
    }
    let made = sanitize_session_name(&history.title);
    if made.is_empty() {
        history.project_name.clone()
    } else {
        made
    }
}

/// What History calls a conversation: the name given by hand, else the
/// title its agent gave it, else the one derived from its prompts.
pub(crate) fn history_title(history: HistorySession) -> String {
    history
        .label
        .or(history.agent_title)
        .unwrap_or(history.title)
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "session".to_owned())
}

/// Settles the host's occupancy as each session and plain terminal ends,
/// until the host has gone and its exits close.
pub(crate) async fn settle_on_exits(
    mut sessions: tokio::sync::broadcast::Receiver<records::ExitNotice>,
    mut terminals: tokio::sync::broadcast::Receiver<crate::session::TerminalExit>,
    hosted: std::sync::Weak<Hosted>,
) {
    use tokio::sync::broadcast::error::RecvError;
    loop {
        // A missed exit is still an exit: settling counts afresh.
        let ended = tokio::select! {
            exit = sessions.recv() => !matches!(exit, Err(RecvError::Closed)),
            exit = terminals.recv() => !matches!(exit, Err(RecvError::Closed)),
        };
        let Some(hosted) = hosted.upgrade().filter(|_| ended) else {
            return;
        };
        hosted.settle();
    }
}

/// The ids in `map` that the device whose fingerprint is `device` started
/// or opened.
fn opened_by(map: &HashMap<SessionId, String>, device: &str) -> Vec<SessionId> {
    map.iter()
        .filter(|(_, by)| by.as_str() == device)
        .map(|(id, _)| *id)
        .collect()
}

/// What `session`'s program last reported about itself, as `backend` reads
/// it, and what `floti hook` last wrote for it, for a backend whose status
/// reads that. Every reader of a session's status in the host comes here.
fn signals_of(
    session: &Session,
    backend: Option<&Arc<dyn AgentBackend>>,
) -> (Option<ReportedStatus>, Option<HookStatus>) {
    // Before the hook's record: an agent runs its hook ahead of its report,
    // so the record read here is never older than the report beside it.
    let report = session.reported_status();
    let Some(backend) = backend else {
        return (report, None);
    };
    let hook = backend
        .status_origin()
        .reads_hook()
        .then(|| session.launch_folder().and_then(read_status))
        .flatten()
        // A record whose agent has gone says nothing about the session now.
        .filter(|status| {
            let pid = status.agent_pid.unwrap_or_else(|| session.pid());
            process_tree::Native.is_alive(pid) != Knowable::Known(false)
        });
    let report = report.map(|report| backend.read_status_report(report, hook.as_ref()));
    (report, hook)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The record type's id for a session.
pub(crate) fn session_id(id: u64) -> Option<SessionId> {
    i64::try_from(id).ok().map(SessionId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clients_others_are_the_connections_of_its_own_device() {
        let device = |key: u8, phone: bool| Device {
            key: PublicKey::from_bytes([key; 32]),
            name: "a device".to_owned(),
            phone,
        };
        let devices = Devices {
            clients: HashMap::from([
                (ClientId(1), device(1, true)),
                (ClientId(2), device(2, false)),
                (ClientId(3), device(1, true)),
            ]),
            ..Devices::default()
        };
        assert_eq!(devices.others_of(ClientId(3)), [ClientId(1)]);
        assert_eq!(devices.others_of(ClientId(2)), []);
        assert_eq!(devices.others_of(ClientId(4)), []);
    }
}

#[cfg(test)]
mod family_tests {
    use super::family_in;

    #[test]
    fn a_family_is_everyone_under_the_session_that_started_it_all_and_nobody_else() {
        let parents = [
            (1, None),
            (2, Some(1)),
            (3, Some(2)),
            (4, None),
            (5, Some(4)),
            // Its parent has ended and is not listed.
            (6, Some(99)),
        ];
        assert_eq!(family_in(&parents, 1), [1, 2, 3]);
        assert_eq!(family_in(&parents, 2), [2, 1, 3]);
        assert_eq!(family_in(&parents, 3), [3, 1, 2]);
        assert_eq!(family_in(&parents, 5), [5, 4]);
        assert_eq!(family_in(&parents, 6), [6]);
        assert!(family_in(&parents, 7).is_empty());
    }
}
