//! The host process: one per user, holding the sessions and serving them to
//! clients on the local socket.
//!
//! Starting takes, in this order and before anything else is opened: the
//! data folder's lock, so the host alone opens `floti.db`; the host key
//! ([`HOST_KEY_FILE`]), made on the first start and read on every later one,
//! so a socket that answers always has its key; the socket, which refuses an
//! endpoint a live host holds; then the store, whose rows a crash or an
//! update left running are reconciled to lost and offered back once. The
//! device list and one-time code an earlier version kept
//! ([`RETIRED_FILES`]) are deleted on the way.
//!
//! Every connection starts with a Noise handshake (`floti_protocol::noise`),
//! in which the host proves its key and the client its device key. Whatever
//! reaches the socket, which only the host's OS user can open, and completes
//! the handshake is served in full: on the host's computer, or through that
//! user's own ssh login or command running `floti connect`, which opens the
//! relay endpoint. There is no approval, role or presence; the login
//! is the access. A phone the user added by a code ([`crate::phones`]) comes
//! by the host's own door instead ([`HostDoor`]), and is let in by its key. A
//! connection that fails the handshake or does not finish it within
//! [`HANDSHAKE_DEADLINE`] is closed without a byte written, and the host's log
//! (its stderr) gets one line saying why. Inside the session
//! clients speak `floti-protocol`, starting at `hello`, every frame sealed;
//! one that has not said `hello` within [`HELLO_DEADLINE`] of the host's
//! answer is closed the same way, logged by its device's fingerprint. Every
//! client sees which devices are attached and may disconnect one
//! (`attached`).
//!
//! Sessions outlive clients: a client leaving ends nothing. Stopping the host ends every
//! session's process tree; a plain stop records each row as exited first, a
//! stop for an update leaves them for the next start to find lost. Sessions
//! never outlive the host: one that is killed or crashes takes every process
//! it started with it, and leaves the rows for the next start to find lost.
//!
//! What it serves is one module per feature under `features`: today launch
//! and live sessions (the session list, start, the launcher's launch, a
//! profile's launch, a resume from history, rename, resize, focus, close with
//! its confirmation, `session:exit`, `session:activate`, the activity and the
//! machine-wide overview, the restore offer and restore, and the session
//! terminal stream), plain terminals (`pterm:*` and their stream); history
//! (`history:*`), the transcript archive (`archive:*`) and usage (`usage:*`);
//! what composition reads of an agent's config (`config:scopes`,
//! `config:tree` and `config:effective`); and `host:stop`. Every other declared channel
//! is on the not-yet-served list ([`unserved`]) with the feature that will
//! serve it, and is answered with an error naming it.

mod agent_tools;
mod artifact_tools;
mod attached;
mod browser_tools;
mod connection;
mod desktop_tools;
mod events;
mod features;
pub(crate) mod floti_agents;
mod hosted;
pub mod idle;
mod phone;
mod plugin_tools;
pub(crate) mod records;
mod session_tools;
mod stopper;
mod topics;
pub mod unserved;

pub use stopper::Stopper;

use std::collections::BTreeSet;

use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Duration;

use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::SessionResources;
use floti_protocol::channels::workspace::AppMode;
use floti_protocol::noise::{KeyPair, PublicKey};
use floti_protocol::{BackendId, Catalogue, HostIdentity, PROTOCOL_VERSION};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use crate::agent::{AgentBackend, PlainCommandBackend, sweep_launch_folders};
use crate::agent_definitions::DefinitionSource;
use crate::agent_definitions::folder::{
    FolderDefinitions, prepare_agents_folder, read_agents_folder,
};
use crate::agent_definitions::seed::seed_agents;
use crate::keeper::Keeper;
use crate::keys::{load_or_create_key_pair, read_key_pair};
use crate::local_models::{LocalModelsFrom, servers};
use crate::phones::PHONES_FILE;
use crate::platform::computer_name::{self, ComputerName};
use crate::platform::folders::{self, Folders, UserEnv};
use crate::platform::login_env::{self, LoginEnv};
use crate::platform::node_runtime;
use crate::platform::private_files::sweep_stale_temps;
use crate::platform::process_tree::{self, ProcessTree};
use crate::platform::socket::{self, Endpoint, LocalListener, LocalSocket};
use crate::platform::wsl::{self, WslProgram, WslSide};
use crate::push::PUSH_PHONES_FILE;
use crate::route::{Arrival, Door, ROUTE_KEY_FILE, Serving};
use crate::session::ClientId;
use crate::speech::SpeechFrom;
use crate::store::{self, Released, Store};
use crate::update;
use crate::{Error, Result};

use agent_tools::HostAgentTools;
use artifact_tools::HostArtifactWorld;
use connection::{Admission, AtDoor, Came, ConnectionContext};
use desktop_tools::HostDesktopWorld;
use features::Features;
pub use features::{
    ArtifactBook, EditCopy, Found, Maker, Problems, Publish, Published, Reach, Read, ReadAsk,
    Reading, SectionLine, TailscaleAt, TailscaleProgram,
};
use hosted::Hosted;
pub use hosted::Occupancy;
use session_tools::HostWorld;

/// The socket's name in the runtime folder.
pub const SOCKET_NAME: &str = "floti";

/// The file in the data folder whose lock says a host is using that folder.
pub const LOCK_FILE: &str = "host.lock";

/// The host's private key in the data folder, owner-only.
pub const HOST_KEY_FILE: &str = "host.key";

/// What an earlier version kept in the data folder and this one deletes at
/// start: its list of paired devices and its one-time enrolment code. Access
/// is the user's login now, so neither means anything.
pub const RETIRED_FILES: [&str; 2] = ["devices.json", "enrolment.json"];

/// How long a connection has, from when it is accepted, to finish the Noise
/// handshake before the host closes it.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(10);

/// How long a connection has, from when the host's handshake answer has been
/// written, to say `hello` before the host closes it. The same as the
/// handshake's: a client says it as soon as it has read the answer.
pub const HELLO_DEADLINE: Duration = Duration::from_secs(10);

/// The file in a data folder that gives a test build's host a deadline of
/// its own, in milliseconds, for both the handshake and the `hello` after
/// it, so the tests of the deadlines against the executable need not wait
/// the real ones out. A production build never reads it.
#[cfg(any(test, feature = "testkit"))]
pub const TEST_HANDSHAKE_DEADLINE_MARKER: &str = "floti-test-handshake-deadline";

/// How long a connection to the host over the data folder `data` has to
/// finish the handshake: [`HANDSHAKE_DEADLINE`], or in a test build what
/// [`TEST_HANDSHAKE_DEADLINE_MARKER`] there says.
fn handshake_deadline(data: &Path) -> Duration {
    test_deadline(data).unwrap_or(HANDSHAKE_DEADLINE)
}

/// How long a connection to the host over the data folder `data` has to say
/// `hello` once its handshake is answered: [`HELLO_DEADLINE`], or in a test
/// build what [`TEST_HANDSHAKE_DEADLINE_MARKER`] there says.
fn hello_deadline(data: &Path) -> Duration {
    test_deadline(data).unwrap_or(HELLO_DEADLINE)
}

/// The deadline [`TEST_HANDSHAKE_DEADLINE_MARKER`] in `data` gives a test
/// build; always `None` in a production build.
fn test_deadline(data: &Path) -> Option<Duration> {
    #[cfg(any(test, feature = "testkit"))]
    return test_millis(data, TEST_HANDSHAKE_DEADLINE_MARKER);
    #[cfg(not(any(test, feature = "testkit")))]
    {
        let _ = data;
        None
    }
}

/// The file in a data folder that gives a test build's host, in
/// milliseconds, how long a child an agent started has to begin its first
/// turn, so a test of a child that never begins, against processes whose
/// clock it cannot step, need not wait the minute out. A production build
/// never reads it.
#[cfg(any(test, feature = "testkit"))]
pub const TEST_STARTUP_GRACE_MARKER: &str = "floti-test-startup-grace";

/// The grace [`TEST_STARTUP_GRACE_MARKER`] in `data` gives a test build;
/// always `None` in a production build.
fn test_startup_grace(data: &Path) -> Option<Duration> {
    #[cfg(any(test, feature = "testkit"))]
    return test_millis(data, TEST_STARTUP_GRACE_MARKER);
    #[cfg(not(any(test, feature = "testkit")))]
    {
        let _ = data;
        None
    }
}

/// The same for how long a session has to be ready for its first message.
#[cfg(any(test, feature = "testkit"))]
pub const TEST_READY_GRACE_MARKER: &str = "floti-test-ready-grace";

/// How long a session has to be ready: [`hosted::READY_WITHIN`], but in a
/// test build that [`TEST_READY_GRACE_MARKER`] in `data` tells otherwise.
fn ready_grace(data: &Path) -> Duration {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(grace) = test_millis(data, TEST_READY_GRACE_MARKER) {
        return grace;
    }
    let _ = data;
    hosted::READY_WITHIN
}

/// The milliseconds the file `marker` in `data` says, when it says some.
#[cfg(any(test, feature = "testkit"))]
fn test_millis(data: &Path, marker: &str) -> Option<Duration> {
    std::fs::read_to_string(data.join(marker))
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .map(Duration::from_millis)
}

/// The file in a data folder whose text, `<major>.<minor>`, is the protocol
/// version a test build's host greets with in place of [`PROTOCOL_VERSION`],
/// so a test can meet a host one version apart. A production build never
/// reads it.
#[cfg(any(test, feature = "testkit"))]
pub const TEST_HOST_PROTOCOL: &str = "floti-test-host-protocol";

/// The protocol version the host over the data folder `data` greets with:
/// [`PROTOCOL_VERSION`], or in a test build what [`TEST_HOST_PROTOCOL`] there
/// says.
fn host_protocol(data: &Path) -> floti_protocol::ProtocolVersion {
    #[cfg(any(test, feature = "testkit"))]
    if let Some((major, minor)) = std::fs::read_to_string(data.join(TEST_HOST_PROTOCOL))
        .ok()
        .and_then(|text| {
            let (major, minor) = text.trim().split_once('.')?;
            Some((major.parse().ok()?, minor.parse().ok()?))
        })
    {
        return floti_protocol::ProtocolVersion::new(major, minor);
    }
    let _ = data;
    PROTOCOL_VERSION
}

/// The file in a data folder whose text is the floti version a test build's
/// host names, in its welcome and its restart state, in place of
/// [`FLOTI_VERSION`](crate::version::FLOTI_VERSION), so a test, or a dev
/// window driven to look at it, can meet a host older than the desktop it is.
/// A production build never reads it.
#[cfg(any(test, feature = "testkit"))]
pub const TEST_HOST_VERSION: &str = "floti-test-host-version";

/// The floti version the host over the data folder `data` names:
/// [`FLOTI_VERSION`](crate::version::FLOTI_VERSION), or in a test build what
/// [`TEST_HOST_VERSION`] there says.
fn host_version(data: &Path) -> String {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(version) = std::fs::read_to_string(data.join(TEST_HOST_VERSION))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
    {
        return version;
    }
    let _ = data;
    crate::version::FLOTI_VERSION.to_owned()
}

/// How long a stop waits, once the sessions have ended, for the plugin
/// registry to be let go, and then for the store, before it goes on anyway.
const RELEASE_WAIT: Duration = Duration::from_secs(10);

/// The public half of the host key kept in the data folder `data`, or
/// `None` before a host has started there. For a client on this computer to
/// pin the host it connects to (`floti connect --host-key`); the private
/// half never leaves the host.
pub fn host_public_key(data: &Path) -> Result<Option<PublicKey>> {
    Ok(read_key_pair(&data.join(HOST_KEY_FILE))?.map(|pair| pair.public()))
}

/// Deletes what an earlier version left in the data folder `data`
/// ([`RETIRED_FILES`]). One that is not there is nothing to do; one that
/// cannot be deleted is said in the log, and the host starts all the same:
/// nothing reads it.
fn remove_retired_files(data: &Path) {
    for name in RETIRED_FILES {
        match std::fs::remove_file(data.join(name)) {
            Ok(()) => log_line!("floti host: deleted {name}, which an earlier version kept"),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => log_line!("floti host: could not delete {name}: {err}"),
        }
    }
}

/// Every channel of the protocol, built once.
static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(Catalogue::protocol);

/// What a host runs with.
pub struct HostConfig {
    /// Its folders. The store is in `folders.data`.
    pub folders: Folders,
    /// Where clients connect.
    pub endpoint: Endpoint,
    /// The agent backends it can run sessions on; the first is the default.
    pub backends: Vec<Arc<dyn AgentBackend>>,
    /// The environment sessions inherit, less what every session drops.
    pub inherited_env: Vec<(OsString, OsString)>,
    /// How it was started and for whom, as `app:info` reports it.
    pub run: HostRun,
}

impl HostConfig {
    /// The host the user's environment describes: its folders (with any
    /// `FLOTI_*_DIR` overrides), the socket in its runtime folder, and the
    /// [`host_backends`] it gives.
    pub fn from_env(env: &UserEnv) -> Result<Self> {
        let folders = folders::resolve(env)?;
        let endpoint = local_endpoint(&folders);
        Ok(Self {
            folders,
            endpoint,
            backends: host_backends(env),
            inherited_env: env
                .vars
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            run: HostRun::from_env(env),
        })
    }
}

/// Where the host over `folders` listens: the socket in its runtime folder.
/// A client on this computer finds the host the same way.
pub fn local_endpoint(folders: &Folders) -> Endpoint {
    socket::Native.endpoint(&folders.runtime, SOCKET_NAME)
}

/// Where the host over `folders` listens for clients on other computers,
/// which `floti connect` opens: its relay endpoint, beside the local one.
pub fn relay_endpoint(folders: &Folders) -> Endpoint {
    local_endpoint(folders).relay()
}

/// How a host was started and for whom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRun {
    pub mode: AppMode,
    /// The user's home folder, for a client to show a long path from `~`,
    /// and where `roots:suggest` looks for a `.harness` folder. Nothing in
    /// it is written.
    pub home: Option<PathBuf>,
    /// The Node binary plugin services of the `node` kind run on, or `None`
    /// when this host has none ([`node_runtime::runtime`]).
    pub node: Option<PathBuf>,
    /// Whether a desktop started it (`floti host --desktop`), so that a
    /// desktop that loses it may start another in its place.
    pub desktop: bool,
    /// The `floti` executable the host runs its session keeper from
    /// (`floti keeper`), which holds every session and plain terminal so
    /// they outlive the host. `None` runs them in the host itself, ending
    /// with it.
    pub keeper: Option<PathBuf>,
    /// The `wsl.exe` it keeps distros awake with (`wsl:keepAwake`), or
    /// `None` where there is no WSL ([`WslSide::program`]).
    pub wsl: Option<WslProgram>,
    /// Whether its config folder is another host's to write
    /// ([`folders::CONFIG_READ_ONLY_VAR`]): the host moves, seeds and writes
    /// no agents there, and serves the shipped ones while there are none.
    pub config_read_only: bool,
    /// The floti installed on its own this host runs from, which it keeps up
    /// to date in the background while `updateCheck` is on
    /// ([`update::background`]), relaunching on a newer one, checks when a
    /// client asks and updates with the desktop app (`update:*`). `None` for
    /// a host that runs any other floti, or whose config folder is another
    /// host's: it never looks, and tells its clients why.
    pub updates: Option<PathBuf>,
    /// The Tailscale it shares sessions' web pages with while
    /// `sharePages` is on.
    pub tailscale: TailscaleAt,
    /// Where voice typing gets its engine and its model.
    pub speech: SpeechFrom,
    /// And the cleanup its.
    pub speech_cleanup: SpeechFrom,
    /// The computer local models are looked for and run on.
    pub local_models: LocalModelsFrom,
}

impl HostRun {
    /// A host on the OS's own folders is the installed one; a host whose
    /// data folder was moved (`FLOTI_DATA_DIR`) runs on data of its own, as
    /// a development run does. Its Node is `FLOTI_NODE`, else the one
    /// shipped beside this executable.
    pub fn from_env(env: &UserEnv) -> Self {
        let moved = env.var(folders::DATA_DIR_VAR).is_some();
        let exe = std::env::current_exe().ok();
        let config_read_only = env.var(folders::CONFIG_READ_ONLY_VAR).is_some();
        Self {
            mode: if moved {
                AppMode::Dev
            } else {
                AppMode::Installed
            },
            home: env.home.clone(),
            node: node_runtime::runtime(env, exe.as_deref(), &node_runtime::Native),
            desktop: false,
            updates: update::background::eligible(env, exe.as_deref(), config_read_only),
            keeper: exe,
            wsl: wsl::Native.program(env),
            config_read_only,
            tailscale: TailscaleAt::from_env(env),
            speech: SpeechFrom::Published,
            speech_cleanup: SpeechFrom::Published,
            local_models: LocalModelsFrom::Computer(servers::from_env(env)),
        }
    }
}

/// A development run with no home folder to show and no Node: what a test's
/// host is.
impl Default for HostRun {
    fn default() -> Self {
        Self {
            mode: AppMode::Dev,
            home: None,
            node: None,
            desktop: false,
            keeper: None,
            wsl: None,
            config_read_only: false,
            updates: None,
            tailscale: TailscaleAt::Nowhere,
            speech: SpeechFrom::Nowhere,
            speech_cleanup: SpeechFrom::Nowhere,
            local_models: LocalModelsFrom::Nowhere,
        }
    }
}

/// The login shell's environment, read through `floti` (the host's keeper
/// program, which is this floti) on threads of its own, for every launch
/// to carry ([`login_env`]). A host with no keeper, which only a test runs,
/// reads none, nor does a host built for tests whose environment `inherited`
/// says not to ([`login_env::TEST_OFF_VAR`]), as the testkit's do but the
/// login shell's own tests'.
fn read_login_env(floti: Option<&Path>, inherited: &[(OsString, OsString)]) -> LoginEnv {
    let off = cfg!(feature = "testkit")
        && inherited
            .iter()
            .any(|(name, _)| name == login_env::TEST_OFF_VAR);
    match floti {
        Some(floti) if !off => LoginEnv::read(Some(floti), inherited, |why| {
            log_line!(
                "floti host: the login shell's environment was not read, so sessions keep the host's own: {why}"
            );
        }),
        _ => LoginEnv::nothing(),
    }
}

/// One agent adapter the host has: the backend it makes for the user `env`
/// describes, or `None` where it has nothing to find the agent from, such as
/// no home folder.
type Adapter = fn(&UserEnv) -> Option<Arc<dyn AgentBackend>>;

/// Every agent adapter this host has, in the order clients list them. The
/// first is the default a launch that names no backend gets: Claude Code.
#[cfg(not(feature = "testkit"))]
const ADAPTERS: &[Adapter] = &[claude_code, codex, antigravity, pi, opencode];

/// Every agent adapter this host has, in the order clients list them. The
/// first is the default a launch that names no backend gets: Claude Code.
/// A host built for tests also has the other fake agent, where a
/// `pnpm dev --drive` window asks for it ([`drive_other_agent`]); a release
/// build, which has no `testkit` feature, cannot.
#[cfg(feature = "testkit")]
const ADAPTERS: &[Adapter] = &[
    claude_code,
    codex,
    antigravity,
    pi,
    opencode,
    drive_other_agent,
];

/// The other fake agent, as a drive window's host offers it beside Claude
/// Code so its backend pickers can be walked: only where the window's
/// environment names a folder for it.
#[cfg(feature = "testkit")]
fn drive_other_agent(env: &UserEnv) -> Option<Arc<dyn AgentBackend>> {
    crate::testkit::OtherAgentBackend::for_drive(env)
        .map(|backend| Arc::new(backend) as Arc<dyn AgentBackend>)
}

fn claude_code(env: &UserEnv) -> Option<Arc<dyn AgentBackend>> {
    let settings = ClaudeCodeSettings::from_env(env)?;
    Some(Arc::new(ClaudeCodeBackend::new(
        settings,
        Arc::new(process_tree::Native),
    )))
}

fn codex(env: &UserEnv) -> Option<Arc<dyn AgentBackend>> {
    let settings = crate::agent::codex::CodexSettings::from_env(env)?;
    Some(Arc::new(crate::agent::CodexBackend::new(settings)))
}

fn antigravity(env: &UserEnv) -> Option<Arc<dyn AgentBackend>> {
    let settings = crate::agent::antigravity::AntigravitySettings::from_env(env)?;
    Some(Arc::new(crate::agent::AntigravityBackend::new(settings)))
}

fn pi(env: &UserEnv) -> Option<Arc<dyn AgentBackend>> {
    let settings = crate::agent::pi::PiSettings::from_env(env)?;
    Some(Arc::new(crate::agent::PiBackend::new(settings)))
}

fn opencode(env: &UserEnv) -> Option<Arc<dyn AgentBackend>> {
    let settings = crate::agent::opencode::OpenCodeSettings::from_env(env)?;
    Some(Arc::new(crate::agent::OpenCodeBackend::new(settings)))
}

/// A backend for every agent adapter the host has, in [`ADAPTERS`] order,
/// whether or not its agent is installed, so one installed after the host
/// started runs with no restart. Which can run now is read when asked
/// ([`availability`](crate::agent::availability)), never decided here.
pub fn agent_backends(env: &UserEnv) -> Vec<Arc<dyn AgentBackend>> {
    ADAPTERS.iter().filter_map(|adapter| adapter(env)).collect()
}

/// The backends the host `env` describes runs: [`agent_backends`], then the
/// user's shell as a plain command. The first is the default; a restore uses
/// the backend each session's row recorded.
pub fn host_backends(env: &UserEnv) -> Vec<Arc<dyn AgentBackend>> {
    with_shell(agent_backends(env), env)
}

/// The backends a host runs with Claude Code as `claude` describes it, when
/// there is one, then the user's shell: [`host_backends`] with Claude Code's
/// settings given rather than found, as a test's host is made.
pub fn backends(env: &UserEnv, claude: Option<ClaudeCodeSettings>) -> Vec<Arc<dyn AgentBackend>> {
    let agents = claude
        .map(|settings| {
            Arc::new(ClaudeCodeBackend::new(
                settings,
                Arc::new(process_tree::Native),
            )) as Arc<dyn AgentBackend>
        })
        .into_iter()
        .collect();
    with_shell(agents, env)
}

/// `agents`, then the user's shell after them.
fn with_shell(mut agents: Vec<Arc<dyn AgentBackend>>, env: &UserEnv) -> Vec<Arc<dyn AgentBackend>> {
    agents.push(Arc::new(shell_backend(env)));
    agents
}

/// The user's shell as a plain command: `%COMSPEC%` where it is set, which
/// is Windows, otherwise `$SHELL`, otherwise `/bin/sh`.
pub fn shell_backend(env: &UserEnv) -> PlainCommandBackend {
    let program: OsString = env
        .var_any_case("COMSPEC")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env.absolute_var("SHELL"))
        .map_or_else(|| "/bin/sh".into(), PathBuf::into_os_string);
    PlainCommandBackend::new(
        BackendId::new("shell"),
        "Shell",
        program,
        Vec::<OsString>::new(),
    )
}

/// A running host.
pub struct Host {
    hosted: Arc<Hosted>,
    features: Arc<Features>,
    /// The agent tools listener and the tokens its sessions hold.
    agent_tools: Arc<HostAgentTools>,
    endpoint: Endpoint,
    stopper: Stopper,
    stop_requested: watch::Receiver<Option<HostStopReason>>,
    shutdown: watch::Sender<bool>,
    accepting: JoinHandle<()>,
    /// The store, kept so a stop closes it once nothing else holds it.
    store: Arc<Mutex<Store>>,
    /// Held for the host's life: the data folder is this host's.
    _lock: File,
}

impl Host {
    /// Starts a host: ties what this process starts to its life, takes the
    /// data folder, loads or makes its key, takes the socket, opens and reconciles the store, and starts
    /// accepting clients. Refuses, opening nothing more, when another host
    /// has the data folder or the socket.
    ///
    /// Call it from inside a Tokio runtime.
    pub fn start(config: HostConfig) -> Result<Self> {
        let HostConfig {
            folders,
            endpoint,
            backends,
            inherited_env,
            run,
        } = config;
        // Before any session starts, so that every process the host starts
        // ends when it does, however it ends. Where the OS will not arrange
        // it, that was said and the host serves anyway.
        process_tree::Native.end_tree_with_this_process();
        let lock = lock_data_folder(&folders)?;
        // What a key or registry write killed partway left, once the process
        // that made it is gone.
        sweep_stale_temps(
            &folders.data,
            &[
                HOST_KEY_FILE,
                ROUTE_KEY_FILE,
                PUSH_PHONES_FILE,
                PHONES_FILE,
                RETIRED_FILES[0],
                RETIRED_FILES[1],
            ],
            &process_tree::Native,
        );
        remove_retired_files(&folders.data);
        // Before the socket: a host that answers has its key.
        let host_key: Arc<KeyPair> =
            Arc::new(load_or_create_key_pair(&folders.data.join(HOST_KEY_FILE))?);
        let deadline = handshake_deadline(&folders.data);
        let hello_deadline = hello_deadline(&folders.data);
        // Launch folders a crashed run left, once their owners are gone.
        for backend in &backends {
            backend.use_data_folder(&folders.data);
        }
        sweep_launch_folders(&folders.data, &process_tree::Native, &|folder| {
            for backend in &backends {
                backend.launch_over(folder);
            }
        });
        let listener = socket::Native.bind(&endpoint)?;
        let relay = socket::Native.bind(&endpoint.relay())?;
        let store = Store::open(&folders.data)?;
        // Sessions run in the keeper, which outlives this host; without one
        // they run here and end with it.
        let keeper = run
            .keeper
            .clone()
            .map(|program| Arc::new(Keeper::new(program, &folders, inherited_env.clone())));
        // What an agent has to be asked for its choices is read from here on,
        // on threads of its own: nothing the host serves waits for it.
        for backend in &backends {
            if backend.reads_choices_at_start() {
                backend.read_choices_ahead();
            }
            let (file, id) = (store.file().to_owned(), backend.id().clone());
            backend.use_whereabouts(Arc::new(move || crate::history::whereabouts(&file, &id)));
        }
        let identity = Arc::new(Identity {
            protocol: host_protocol(&folders.data),
            host_version: host_version(&folders.data),
            backends: backends.clone(),
        });
        let store = Arc::new(Mutex::new(store));
        let store_kept = Arc::clone(&store);
        // Read on threads of its own: nothing but a launch waits for it.
        let login = read_login_env(run.keeper.as_deref(), &inherited_env);
        let hosted = Arc::new(Hosted::new(
            store,
            folders.data.clone(),
            backends,
            inherited_env,
            keeper,
        )?);
        if let Some(grace) = test_startup_grace(&folders.data) {
            hosted.use_startup_grace(grace);
        }
        // What the keeper still runs keeps the host busy from its start.
        hosted.settle();
        if let Some(floti) = &run.keeper {
            hosted.use_floti(floti);
        }
        hosted.use_login_env(login);
        // The agents a session starts children as are files in the config
        // folder, read afresh at every start. A folder still called `roles`
        // is moved to `agents` first, and only a host with neither seeds. A
        // folder that could not be moved or seeded is not a host that cannot
        // start: the default agent still works, and the problem is in the
        // log. A host whose config folder is another host's to write moves
        // and seeds nothing there, and serves the shipped agents while there
        // are none.
        let agents = if run.config_read_only {
            read_agents_folder(&folders.config)
        } else {
            prepare_agents_folder(&folders.config)
        };
        if let Some(said) = &agents.log {
            log_line!("{said}");
        }
        if agents.seed
            && let Some(problem) = seed_agents(&agents.dir).problem
        {
            log_line!("floti host: {problem}");
        }
        hosted.use_agents(Arc::new(FolderDefinitions::prepared(agents)));
        let updates = run
            .updates
            .clone()
            .map(|binary| (binary, folders.data.clone()));
        let features = Arc::new(Features::new(Arc::clone(&hosted), folders.clone(), run)?);
        let agent_tools = start_agent_tools(&hosted, &features, folders)?;

        let (stopper, stop_requested) = Stopper::new();
        if let Some((binary, data)) = updates {
            start_background_update(&features, data, binary, stopper.clone());
        }
        let (shutdown, shutdown_rx) = watch::channel(false);
        tokio::spawn(hosted::settle_on_exits(
            hosted.ledger().exits(),
            hosted.terminals().exits(),
            Arc::downgrade(&hosted),
        ));
        let accepted = Accepted {
            features: Arc::clone(&features),
            hosted: Arc::clone(&hosted),
            admission: Admission {
                host_key,
                deadline,
                hello_deadline,
            },
            identity,
            stopper: stopper.clone(),
            shutdown: shutdown_rx,
        };
        features
            .route()
            .open_door(Arc::new(HostDoor::new(&accepted)));
        let accepting = tokio::spawn({
            let relayed = accepted.clone();
            async move {
                tokio::join!(
                    accept(listener, || Came::Here, accepted),
                    accept(relay, || Came::Away, relayed)
                );
            }
        });
        Ok(Self {
            hosted,
            features,
            agent_tools,
            endpoint,
            stopper,
            stop_requested,
            shutdown,
            accepting,
            store: store_kept,
            _lock: lock,
        })
    }

    /// Reads the agents a session may start children as from `agents` from
    /// now on. The host starts with none named.
    pub fn use_agents(&self, agents: Arc<dyn DefinitionSource>) {
        self.hosted.use_agents(agents);
    }

    /// Every protocol channel this host serves, of every kind.
    pub fn served_channels(&self) -> BTreeSet<&'static str> {
        connection::served_channels(&self.features)
    }

    /// What each running hosted session is holding (its process tree and
    /// listening ports) from exactly one pass run for this ask, as a
    /// session-detail call needs it. It joins a pass already running, and no
    /// pass runs for it afterwards.
    pub async fn session_resources(&self) -> Vec<SessionResources> {
        self.features.resources().one_pass().await
    }

    /// Where clients connect.
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Where clients on other computers connect, through `floti connect`.
    pub fn relay_endpoint(&self) -> Endpoint {
        self.endpoint.relay()
    }

    /// How many sessions and plain terminals it runs and clients it has
    /// attached, now and as that changes: what a host that exits once it is
    /// idle follows.
    pub fn occupancy(&self) -> watch::Receiver<Occupancy> {
        self.hosted.occupancy()
    }

    /// What holds this host's store up, for as long as what it answers is there:
    /// for a test of what happens while a read is under way.
    #[cfg(any(test, feature = "testkit"))]
    pub fn store_hold(&self) -> impl Fn() -> std::sync::mpsc::Sender<()> + Send + use<> {
        let store = Arc::downgrade(&self.store);
        move || {
            let store = store.upgrade().expect("the host runs");
            let (let_go, wait) = std::sync::mpsc::channel();
            let (has, had) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _held = store
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let _ = has.send(());
                let _ = wait.recv();
            });
            had.recv().expect("the store is held");
            let_go
        }
    }

    /// A handle that asks this host to stop, for the OS's stop signals.
    pub fn stopper(&self) -> Stopper {
        self.stopper.clone()
    }

    /// Asks the host to stop; [`Self::run_until_stopped`] carries it out.
    pub fn stop(&self, reason: HostStopReason) {
        self.stopper.stop(reason);
    }

    /// Serves until a stop is asked for, by a client or through
    /// [`Self::stopper`], then stops: no more clients are accepted, the
    /// sessions end as the reason says, and every connection closes. The
    /// store and the data folder are let go when this returns.
    pub async fn run_until_stopped(mut self) -> Result<HostStopReason> {
        let reason = loop {
            if let Some(reason) = *self.stop_requested.borrow_and_update() {
                break reason;
            }
            if self.stop_requested.changed().await.is_err() {
                break HostStopReason::Stop;
            }
        };
        self.accepting.abort();
        self.features.route().close_door();
        let _ = (&mut self.accepting).await;
        // Before the sessions end: no session's tools answer once the host
        // is going, and none is answered while its session is being ended.
        self.agent_tools.stop().await;
        let hosted = Arc::clone(&self.hosted);
        tokio::task::spawn_blocking(move || hosted.stop(reason))
            .await
            .map_err(|err| Error::io("end the sessions", std::io::Error::other(err)))?;
        let _ = self.shutdown.send(true);
        let Self {
            hosted,
            features,
            store,
            _lock: lock,
            ..
        } = self;
        // Every background, service and plugin call ends, and the registry's
        // own tasks let go of it, and of the store, before the features go.
        let plugins = features.plugins().shutdown();
        if tokio::time::timeout(RELEASE_WAIT, plugins).await.is_err() {
            log_line!(
                "floti host: the plugin registry was still in use {RELEASE_WAIT:?} after it was shut down"
            );
        }
        // Its phones have been told by now, over the protocol, why it goes.
        features.route().stop().await;
        features.shares().stop().await;
        drop(features);
        drop(hosted);
        // Connections close on the shutdown, and the history and activity
        // workers let go of the store at the end of the pass they are in.
        // The stop closes it itself, so the database is closed when the stop
        // is over: an OS ending the session may end this process at any
        // moment after, and a new host may open the database at once.
        match store::close_when_released(store, RELEASE_WAIT).await {
            Released::Closed(Ok(())) => {}
            Released::Closed(Err(err)) => log_line!("floti host: {err}"),
            Released::StillHeld => log_line!(
                "floti host: the store was still in use {RELEASE_WAIT:?} after the sessions ended"
            ),
        }
        drop(lock);
        Ok(reason)
    }
}

/// Keeps floti at `binary` up to date in the background while the
/// `updateCheck` setting is on, following every change to it, and checks at
/// once whenever a client asks (`update:check`), telling clients each check
/// (`update:state`). It stops the host to relaunch on a newer floti once one
/// is in place. A setting that cannot be read counts as off: nothing is
/// contacted on a guess.
fn start_background_update(features: &Features, data: PathBuf, binary: PathBuf, stopper: Stopper) {
    let settings = features.settings();
    let updates = features.updates();
    // An update that outlived the host before this one is followed again.
    updates.follow_running();
    let Some(asks) = updates.take_asks() else {
        return;
    };
    let told = updates.teller();
    let enabled = settings.read().is_ok_and(|settings| settings.update_check);
    let (on, watched) = watch::channel(enabled);
    settings.on_change(move |settings| {
        on.send_replace(settings.update_check);
    });
    tokio::spawn(async move {
        let swept = binary.clone();
        let _ = tokio::task::spawn_blocking(move || {
            update::background::sweep_asides(&swept);
            update::background::refresh_launcher(&UserEnv::from_process());
        })
        .await;
        let check = {
            let (data, binary) = (data.clone(), binary.clone());
            move || update::background::check_now(&data, &binary)
        };
        let ended = update::background::keep_up_to_date(
            data,
            watched,
            asks,
            jiff::Timestamp::now,
            check,
            told,
        )
        .await;
        if ended == update::background::Ended::Relaunch && stopper.stop(HostStopReason::Relaunch) {
            log_line!("floti host: stopping to start the new floti in its place.");
        }
    });
}

/// The host's agent tools: the listener with its families switched as the
/// settings say, following every change to them and to the plugins' tools,
/// answering from the sessions, the activity pass and the processes-and-ports
/// pass, given to every launch from now on, and revoking each session's token
/// as it ends.
fn start_agent_tools(
    hosted: &Arc<Hosted>,
    features: &Features,
    folders: Folders,
) -> Result<Arc<HostAgentTools>> {
    let tools = Arc::new(HostAgentTools::new(
        Arc::clone(features.browser()),
        Arc::clone(features.desktop()),
        Arc::clone(features.host_plugin_tools()),
        Some(Arc::clone(features.local_models())),
    ));
    // A plugin switched off can leave nothing to serve: the port goes then.
    let own_plugins = Arc::downgrade(&tools);
    features.host_plugin_tools().on_change(move || {
        if let Some(tools) = own_plugins.upgrade() {
            tools.settle();
        }
    });
    let settings = features.settings();
    tools.follow(&settings.read()?);
    let following = Arc::downgrade(&tools);
    settings.on_change(move |settings| {
        if let Some(tools) = following.upgrade() {
            tools.follow(settings);
        }
    });
    tools.answer_from(Arc::new(HostWorld {
        hosted: Arc::downgrade(hosted),
        activity: features.activity().clone(),
        resources: features.resources().clone(),
        shares: features.shares().clone(),
        past: features.past().clone(),
        projects: features.projects().clone(),
        profiles: features.profiles().clone(),
        workspaces: features.workspaces().clone(),
        changes: features.changes().clone(),
    }));
    hosted.use_desktop(Arc::downgrade(features.desktop()));
    let listening = Arc::downgrade(&tools);
    let desktop = Arc::new(HostDesktopWorld {
        hosted: Arc::downgrade(hosted),
        roots: Arc::downgrade(features.roots()),
        reading: Arc::downgrade(features.reading()),
        settings: Arc::downgrade(features.settings()),
        plugins: features.plugins().downgrade(),
        past: features.past().clone(),
        pi: features.pi().clone(),
        local_models: Arc::downgrade(features.local_models()),
        links: Arc::downgrade(features.links()),
        folders: folders.clone(),
        tool_families: Box::new(move || listening.upgrade().map(|tools| tools.tool_families())),
    });
    tools.open_through(Arc::clone(&desktop) as Arc<_>);
    tools.keep_through(Arc::new(HostArtifactWorld {
        hosted: Arc::downgrade(hosted),
        book: Arc::downgrade(features.artifacts()),
        desktop,
    }));
    tokio::spawn(agent_tools::revoke_at_exit(
        hosted.ledger().exits(),
        Arc::downgrade(&tools),
        Arc::downgrade(hosted),
    ));
    // The agents family starts, lists and stops children through the host, and
    // a session's children end with it, with no client needed.
    tools.act_through(Arc::downgrade(hosted));
    tokio::spawn(hosted::end_children_at_exit(
        hosted.ledger().exits(),
        Arc::downgrade(hosted),
    ));
    // A child that has not begun its first turn a minute after its launch is
    // news for its parent. The records are read afresh first, so a child that
    // began since the last pass is seen to have.
    let starting = Arc::downgrade(hosted);
    tokio::spawn(hosted::after_each_launch(
        hosted.child_launches(),
        move || {
            let hosted = starting.upgrade()?;
            Some(async move {
                hosted.read_activity_now().await;
                let _ = tokio::task::spawn_blocking(move || hosted.startups_overdue()).await;
            })
        },
    ));
    // A message queued for a child is typed into it at the first moment it
    // can take it, and what was queued before a restart after it.
    tokio::spawn(hosted::deliver_at_each_moment(
        hosted.queue_moments(),
        Arc::downgrade(hosted),
    ));
    // One that is not ready for a message as it starts is followed until it is.
    tokio::spawn(hosted::watch_starts(
        Arc::downgrade(hosted),
        ready_grace(&folders.data),
    ));
    hosted.use_agent_tools(Arc::clone(&tools));
    hosted.tell_who_restarted(&folders.data);
    // Parents that ended while no host was running left children behind.
    let sweeping = Arc::clone(hosted);
    tokio::task::spawn_blocking(move || sweeping.end_orphans());
    Ok(tools)
}

/// Takes the data folder's lock, creating the folder if it is new. Refused
/// when another host holds it, before `floti.db` is opened.
fn lock_data_folder(folders: &Folders) -> Result<File> {
    std::fs::create_dir_all(&folders.data)
        .map_err(|source| Error::path("create the data folder", &folders.data, source))?;
    let path = folders.data.join(LOCK_FILE);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|source| Error::path("open", &path, source))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::AlreadyRunning(format!(
            "A Floti host is already running for this user: it is using {}.",
            folders.data.display()
        ))),
        Err(TryLockError::Error(source)) => Err(Error::path("lock", &path, source)),
    }
}

/// Waits, at most `deadline`, until the host whose data folder is `data` has
/// let go of its lock ([`LOCK_FILE`]), which it holds for as long as it runs
/// and lets go of last, then lets go of it too. With no lock file there is no
/// host, and it answers at once. `Err` is the one line to say.
pub async fn host_exited_within(
    data: &Path,
    deadline: Duration,
) -> std::result::Result<(), String> {
    let path = data.join(LOCK_FILE);
    let file = match File::options().read(true).open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("could not open {}: {err}", path.display())),
    };
    let locked = tokio::task::spawn_blocking(move || file.lock());
    match tokio::time::timeout(deadline, locked).await {
        Ok(Ok(Ok(()))) => Ok(()),
        Ok(Ok(Err(err))) => Err(format!("could not lock {}: {err}", path.display())),
        Ok(Err(err)) => Err(format!("the wait for the host to exit failed: {err}")),
        Err(_) => Err(format!(
            "the host had not let go of its data folder within {deadline:?}."
        )),
    }
}

/// What every accepted connection is served with.
#[derive(Clone)]
struct Accepted {
    features: Arc<Features>,
    hosted: Arc<Hosted>,
    admission: Admission,
    identity: Arc<Identity>,
    stopper: Stopper,
    shutdown: watch::Receiver<bool>,
}

impl Accepted {
    fn context(&self) -> ConnectionContext {
        ConnectionContext {
            features: Arc::clone(&self.features),
            hosted: Arc::clone(&self.hosted),
            admission: self.admission.clone(),
            identity: Arc::clone(&self.identity),
            stopper: self.stopper.clone(),
            shutdown: self.shutdown.clone(),
        }
    }
}

/// The host's own door, by which the phones added by a code come. The features
/// hold what holds this, so it holds them weakly.
struct HostDoor {
    features: Weak<Features>,
    hosted: Weak<Hosted>,
    admission: Admission,
    identity: Arc<Identity>,
    stopper: Stopper,
    shutdown: watch::Receiver<bool>,
}

impl HostDoor {
    fn new(accepted: &Accepted) -> Self {
        Self {
            features: Arc::downgrade(&accepted.features),
            hosted: Arc::downgrade(&accepted.hosted),
            admission: accepted.admission.clone(),
            identity: Arc::clone(&accepted.identity),
            stopper: accepted.stopper.clone(),
            shutdown: accepted.shutdown.clone(),
        }
    }
}

impl Door for HostDoor {
    fn serve(&self, arrival: Arrival) -> Serving {
        let (Some(features), Some(hosted)) = (self.features.upgrade(), self.hosted.upgrade())
        else {
            return Box::pin(std::future::ready(()));
        };
        let came = Came::Door(AtDoor {
            phones: features.phones().clone(),
            secret: arrival.secret,
            maybe_a_copy: arrival.maybe_a_copy,
            entrance: arrival.entrance,
        });
        let context = ConnectionContext {
            features,
            hosted,
            admission: self.admission.clone(),
            identity: Arc::clone(&self.identity),
            stopper: self.stopper.clone(),
            shutdown: self.shutdown.clone(),
        };
        Box::pin(connection::serve(
            arrival.stream,
            next_client(),
            came,
            context,
        ))
    }
}

/// The number of the next client, whichever way it comes.
fn next_client() -> ClientId {
    static NEXT_CLIENT: AtomicU64 = AtomicU64::new(1);
    ClientId(NEXT_CLIENT.fetch_add(1, Ordering::Relaxed))
}

/// What the host says of itself in a welcome, read again for each client:
/// an agent's choices that had to be read from the agent are offered once
/// they have been.
pub(crate) struct Identity {
    protocol: floti_protocol::ProtocolVersion,
    host_version: String,
    backends: Vec<Arc<dyn AgentBackend>>,
}

impl Identity {
    /// How long a welcome waits for an agent's choices still being read: a
    /// client connecting as the host starts is offered them, and one that
    /// never answers holds a welcome no longer than this.
    const CHOICES_WITHIN: Duration = Duration::from_secs(3);

    /// The identity now, read off the runtime's threads.
    pub(crate) async fn now(self: &Arc<Self>) -> HostIdentity {
        let identity = Arc::clone(self);
        match tokio::task::spawn_blocking(move || identity.read(Self::CHOICES_WITHIN)).await {
            Ok(read) => read,
            Err(_) => self.read(Duration::ZERO),
        }
    }

    fn read(&self, within: Duration) -> HostIdentity {
        for backend in &self.backends {
            backend.choices_read_within(within);
        }
        HostIdentity {
            protocol: self.protocol,
            host_version: self.host_version.clone(),
            backends: self
                .backends
                .iter()
                .map(|backend| backend.capabilities())
                .collect(),
            computer: computer_name::Native.read(),
        }
    }
}

/// Accepts clients on `listener` until the host stops; `came` is how whoever
/// comes there reached the host.
async fn accept(mut listener: socket::Listener, came: fn() -> Came, accepted: Accepted) {
    loop {
        match listener.accept().await {
            Ok(stream) => {
                let context = accepted.context();
                tokio::spawn(connection::serve(stream, next_client(), came(), context));
            }
            Err(err) => {
                log_line!("floti host: {err}");
                // A failing accept is not retried in a tight loop.
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}

#[cfg(test)]
mod shell_tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::agent::{LaunchFolder, LaunchRequest};
    use crate::testkit::TestDirs;

    fn shell_program(vars: &[(&str, &str)]) -> OsString {
        let env = UserEnv {
            home: None,
            vars: vars
                .iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value)))
                .collect::<BTreeMap<_, _>>(),
        };
        let dirs = TestDirs::new();
        shell_backend(&env)
            .launch(
                &LaunchRequest::default(),
                &LaunchFolder::create(&dirs.data).unwrap(),
            )
            .unwrap()
            .spec
            .program
    }

    #[test]
    fn the_shell_is_comspec_however_windows_spells_it_then_shell_then_bin_sh() {
        let comspec = std::env::current_exe().unwrap();
        let comspec = comspec.to_str().unwrap();
        assert_eq!(
            shell_program(&[("ComSpec", comspec), ("SHELL", "/bin/zsh")]),
            OsString::from(comspec)
        );
        assert_eq!(
            shell_program(&[("COMSPEC", comspec)]),
            OsString::from(comspec)
        );
        assert_eq!(shell_program(&[("ComSpec", "")]), OsString::from("/bin/sh"));
        assert_eq!(shell_program(&[]), OsString::from("/bin/sh"));
    }
}

#[cfg(test)]
mod registry_tests {
    use floti_protocol::BackendId;
    use floti_protocol::channels::sessions::EffortLevel;

    use super::*;
    use crate::agent::claude_code::{MODELS, efforts as claude_efforts};
    use crate::testkit::{FakeOpenCode, TestDirs};

    fn ids(backends: &[Arc<dyn AgentBackend>]) -> Vec<String> {
        backends
            .iter()
            .map(|backend| backend.id().as_str().to_owned())
            .collect()
    }

    /// The backend `id` among `backends`, named rather than counted to, so
    /// a backend added beside it moves nothing a test reads.
    fn backend<'a>(backends: &'a [Arc<dyn AgentBackend>], id: &str) -> &'a Arc<dyn AgentBackend> {
        backends
            .iter()
            .find(|backend| backend.id().as_str() == id)
            .unwrap_or_else(|| panic!("the host has {id}: {:?}", ids(backends)))
    }

    #[test]
    fn the_host_lists_its_agents_claude_code_first_and_the_default_then_the_shell() {
        let dirs = TestDirs::new();
        let env = dirs.user_env();
        let agents = agent_backends(&env);
        assert_eq!(
            ids(&agents),
            [
                BackendId::CLAUDE_CODE,
                "codex",
                "antigravity",
                "pi",
                "opencode"
            ]
        );
        let all = host_backends(&env);
        assert_eq!(
            ids(&all),
            [
                BackendId::CLAUDE_CODE,
                "codex",
                "antigravity",
                "pi",
                "opencode",
                "shell"
            ]
        );
        // The first is what a launch naming no backend gets.
        assert_eq!(all[0].id(), &BackendId::claude_code());
    }

    #[test]
    fn a_drive_windows_host_lists_the_other_fake_agent_after_claude_code_with_its_own_choices() {
        let dirs = TestDirs::new();
        let mut env = dirs.user_env();
        env.vars.insert(
            crate::session::env::DRIVE_AGENT_ENV.into(),
            dirs.folder("drive other agent").into_os_string(),
        );
        let all = host_backends(&env);
        let listed = ids(&all);
        // Claude Code stays first, the default, and the shell last; the
        // other agent is listed between them, after Claude Code.
        assert_eq!(
            listed.first().map(String::as_str),
            Some(BackendId::CLAUDE_CODE)
        );
        assert_eq!(listed.last().map(String::as_str), Some("shell"));
        let other_at = listed
            .iter()
            .position(|id| id == crate::testkit::OtherAgentBackend::ID)
            .unwrap_or_else(|| panic!("the other agent is listed: {listed:?}"));
        assert!(0 < other_at && other_at < listed.len() - 1, "{listed:?}");
        // It offers its own models, with the provider and the favorites it
        // names, no effort and no Auto.
        let other = backend(&all, crate::testkit::OtherAgentBackend::ID).capabilities();
        assert!(other.models.contains(&"ollama/qwen2.5-coder:7b".to_owned()));
        assert_eq!(
            other.model_providers,
            [("in-house".to_owned(), "Company".to_owned())].into()
        );
        assert_eq!(
            other.favorite_models,
            [
                "ollama/qwen2.5-coder:7b",
                "anthropic/claude-large",
                "openai/gpt-codex"
            ]
        );
        assert!(other.efforts.is_empty());
        assert!(!other.auto);
    }

    #[test]
    fn with_no_home_to_find_an_agent_from_the_host_runs_the_shell_alone() {
        let env = UserEnv {
            home: None,
            vars: Default::default(),
        };
        assert!(agent_backends(&env).is_empty());
        assert_eq!(ids(&host_backends(&env)), ["shell"]);
    }

    #[test]
    fn claude_codes_descriptor_lists_its_models_every_effort_and_auto_and_the_shells_none() {
        let dirs = TestDirs::new();
        let all = host_backends(&dirs.user_env());
        let claude = backend(&all, BackendId::CLAUDE_CODE).capabilities();
        assert_eq!(claude.models, MODELS);
        assert!(claude.model_providers.is_empty());
        assert!(claude.favorite_models.is_empty());
        assert_eq!(claude.efforts, claude_efforts());
        assert_eq!(claude.efforts.first(), Some(&EffortLevel::new("low")));
        assert!(claude.auto);
        assert!(!claude.sandbox_runs_workspace_actions);
        let shell = backend(&all, "shell").capabilities();
        assert!(shell.models.is_empty() && shell.efforts.is_empty() && !shell.auto);
    }

    #[test]
    fn codexs_descriptor_offers_auto_and_says_its_sandbox_runs_workspace_actions() {
        let dirs = TestDirs::new();
        // A test's user names no PATH, so no codex is found to ask for its
        // catalog: no model to offer, and the whole ladder for Codex to
        // decide.
        let all = host_backends(&dirs.user_env());
        let codex = backend(&all, "codex");
        assert_eq!(codex.name(), "Codex");
        let codex = codex.capabilities();
        assert!(codex.auto, "0.174.0 has --approve-for-me");
        assert!(codex.sandbox_runs_workspace_actions);
        assert!(codex.models.is_empty());
        assert_eq!(codex.efforts, claude_efforts());
    }

    #[test]
    fn codexs_descriptor_lists_the_models_its_catalog_lists_and_their_levels() {
        let dirs = TestDirs::new();
        let codex = crate::testkit::FakeCodex::install(&dirs);
        let mut env = dirs.user_env();
        env.vars
            .insert("PATH".into(), codex.bin_folder().as_os_str().to_owned());
        env.vars
            .insert("CODEX_HOME".into(), codex.home().as_os_str().to_owned());
        let all = host_backends(&env);
        // The catalog is read off the caller's thread; a welcome made once
        // it has been read lists it.
        let agent = backend(&all, "codex");
        agent.read_choices_ahead();
        agent.choices_read_within(crate::testkit::PATIENCE);
        let descriptor = agent.capabilities();
        assert_eq!(descriptor.models, ["gpt-6-luna", "gpt-5.6-luna"]);
        assert_eq!(descriptor.efforts, claude_efforts());
        // Both listed models take the same levels, so none is named apart.
        assert!(descriptor.model_efforts.is_empty());
    }

    /// Every agent backend the host has names its config folder and its
    /// credential paths, and none of its readers answers with anything a
    /// credential path holds: a reader that opened one would carry the marker
    /// planted in each.
    #[test]
    fn every_agent_names_its_config_folder_and_credentials_and_no_reader_carries_one() {
        const MARKER: &str = "MARKER-credential-registry-41c9";
        let dirs = TestDirs::new();
        let env = dirs.user_env();
        let mut agents = agent_backends(&env);
        // OpenCode's reader is its own server, so there has to be one to ask.
        let fake = FakeOpenCode::install(&dirs);
        fake.write("config/opencode/service.json", "{}");
        fake.keep_session(&serde_json::json!({
            "id": "ses_a", "title": "Read by its reader", "directory": "/w", "created": 1, "updated": 2,
            "messages": [{ "id": "msg_1", "type": "user", "text": "hello", "time": { "created": 1 } }],
        }));
        let opencode: Arc<dyn AgentBackend> = Arc::new(fake.backend());
        let own = agents
            .iter_mut()
            .find(|agent| agent.id() == opencode.id())
            .expect("the host has OpenCode");
        *own = opencode;
        for backend in &agents {
            backend.use_data_folder(&dirs.data);
            let name = backend.name();
            let executable = backend
                .executable()
                .unwrap_or_else(|| panic!("{name} has an executable to find"));
            assert!(
                executable.config_dir().is_some(),
                "{name} names its config folder"
            );
            let credentials = backend.credential_paths();
            assert!(!credentials.is_empty(), "{name} names its credential paths");
            for path in &credentials {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, format!("{{\"token\":\"{MARKER}\"}}")).unwrap();
                assert!(path.is_absolute(), "{name}: {}", path.display());
            }
            let project = dirs.root().join("project");
            std::fs::create_dir_all(&project).unwrap();
            let answers = format!(
                "{:?}{:?}{:?}{:?}",
                backend.registry(),
                backend.history().map(|history| {
                    history.look();
                    let found = history.conversations().unwrap();
                    let said: Vec<_> = found
                        .iter()
                        .map(|each| history.transcript(&each.id))
                        .collect();
                    (found, said)
                }),
                backend
                    .config()
                    .map(|config| config.config_files(Some(&project))),
                backend.sign_in().map(|check| check.signed_in()),
            );
            assert!(!answers.contains(MARKER), "{name} carried a credential");
            if backend.id().as_str() == "opencode" {
                assert!(answers.contains("Read by its reader"), "{answers}");
            }
        }
    }
}
