//! `floti setup`: run from the floti in the user's own folder, on the
//! computer that is to be a host, usually through ssh by the desktop that
//! installed it there.
//!
//! It makes the data folder and the host's key when they are absent. Then,
//! how the host starts depends on the OS ([`HostStart`]):
//!
//! - On macOS and Linux it writes the start-at-sign-in definition for this
//!   floti (the LaunchAgent `dev.floti.host` or the user unit
//!   `floti.service`), registers it with the OS's per-user mechanism,
//!   replacing its own entry when there is one, and starts the host through
//!   that mechanism in the user's signed-in session ([`register`]). With
//!   nobody signed in, it starts nothing. Replacing a loaded LaunchAgent
//!   ends the host it runs, so the running host is first asked to hand its
//!   sessions to its keeper and exit, with the restart frame a desktop sends
//!   for an update ([`LocalHost`]); the host the new agent starts takes them
//!   back, and running setup again ends no session.
//! - On Windows it registers nothing and starts nothing: the host starts
//!   when a client needs one, the desktop app when no host answers it, or
//!   `floti connect`, each with no console. A host setup started would have
//!   no `--desktop`, and since every install runs setup through
//!   `floti install-self`, the desktop app would find it running and never
//!   show its notification area icon. Setup deletes the logon task "Floti
//!   host" an earlier floti registered, and its XML, and says so in one
//!   line ([`register::leftovers_line`]); a host that task started runs on.
//!   A task Task Scheduler will not delete is a warning on that line, never
//!   a failure: install-self, the installer and an install over ssh must
//!   not fail on a cleanup.
//!
//! It never starts the host as its own child, so a setup run over ssh
//! leaves no host under ssh, which on macOS and Linux
//! [`launch_refusal`](crate::platform::startup::launch_refusal) refuses
//! anyway; on Windows `floti connect` starts it, detached.
//!
//! On Linux it first turns lingering on for a server, a computer that does
//! not boot to a desktop, so the user's service manager runs the unit from
//! boot with nobody signed in; a computer that boots to a desktop keeps
//! lingering as it is. `floti setup --linger` turns it on either way and
//! `--no-linger` leaves it as it is ([`Linger`]); the desktop's install
//! passes neither. It is turned on with the user's own `loginctl`, never
//! sudo, and a refusal fails setup before anything is registered.
//!
//! First it checks every agent the host has an adapter for, Claude Code
//! first: that it is installed, its version is in the range its backend
//! was tested with and, where its backend can ask, that it is signed in,
//! found and asked (for Claude Code, `claude --version`; for Codex,
//! `codex --version` and `codex login status`) the backend's own way and
//! without reading a credential ([`this_computer::agents_here`]). It lists
//! each installed agent with its version, and whether it is signed in, in a
//! line of its own. Claude Code, the default, missing is a problem; another
//! agent that is not installed is said to be, which is no problem. For each problem, or where something could not be told,
//! setup says so on standard output in one sentence naming what to run, and
//! goes on with everything else: an agent missing, out of range or signed
//! out changes neither what setup does nor its exit status.
//!
//! Then, when this floti is the one in the user's own folder, where the
//! install scripts and `floti install-self` put it
//! ([`Standalone::binary`](crate::platform::standalone::Standalone::binary)),
//! and that folder is not on the user's `PATH`,
//! it puts it there ([`user_path::put_on_path`]) and says so in one line: on
//! Windows in the user's `Path` value, and on macOS and Linux by appending
//! floti's line to the startup file the user's shell reads, the one
//! `floti doctor` names, which the line names. So every way floti is
//! installed, `curl | sh`, `irm | iex`, the desktop's installer and the
//! desktop's install over ssh, ends with floti on `PATH`. A shell floti knows
//! no startup file of is told to add the folder itself, and a `PATH` that
//! could not be changed is said in one line with doctor's line; neither
//! changes setup's exit status. A floti anywhere else, such as a build run
//! from its own folder, changes nothing, and so does a setup that refuses to
//! run as root or a Windows service account.
//!
//! It ends with one line on standard output and an exit status for each
//! outcome:
//!
//! - [`RUNNING_LINE`], status 0: the host is running and answers on its
//!   socket.
//! - [`KEEPS_RUNNING_LINE`], status 0: the same, on a computer where it
//!   keeps running with nobody signed in (the Linux unit with lingering on).
//! - [`AT_NEXT_SIGN_IN_LINE`], status [`AT_NEXT_SIGN_IN_EXIT`]: registered,
//!   and nobody is signed in, so the host starts at the next sign-in (macOS
//!   and Linux).
//! - [`WHEN_NEEDED_LINE`], status 0: on Windows, nothing registered or
//!   started; the host starts when Floti or a connection needs it. What
//!   setup said of the leftover task, if anything, comes on the line
//!   before.
//! - [`START_ON_CONNECT_LINE`], status 0: in a WSL distro whose systemd user
//!   manager does not answer (`systemctl --user show-environment`), so no
//!   unit would ever run. Nothing is registered or started; setup records
//!   [`START_ON_CONNECT_FILE`] in the data folder, and `floti connect` starts
//!   the host when a client connects. In a distro where the user manager
//!   answers, the unit is registered as on any Linux computer, and the
//!   record is removed.
//! - [`NOT_ANSWERING_EXIT`]: registered and started, and the host did not
//!   answer within [`ANSWER_DEADLINE`]. One line on standard error starting
//!   `floti setup: `, naming the host's log. A host that answers by refusing
//!   setup's hello, as an older host refuses a newer floti's, has answered:
//!   it runs, and it picks up this floti when it is next started.
//! - A failure: one line on standard error starting `floti setup: `, with
//!   the last line the failing OS command wrote, unedited, and status 1. A
//!   refused lingering also names the fix: an administrator there runs
//!   `sudo loginctl enable-linger <user>`.
//!
//! Then, once the host is set up, and only when setting it up did not fail,
//! the desktop app ([`desktop`]): asked about only where setup can ask (a
//! terminal on standard input and output, in the foreground) and the app is
//! offered (a display, somebody signed in, not WSL), and installed through
//! `floti add desktop`;
//! `--desktop` and `--no-desktop` answer in advance. What that step did
//! never changes the exit status above.
//!
//! [`register`]: crate::platform::startup::register

pub mod desktop;

use std::io::{IsTerminal, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use floti_protocol::Message;
use floti_protocol::message::{ClientInfo, ClientKind, Restart, Welcome};
use floti_protocol::noise::{KeyPair, PublicKey};

use crate::add;
use crate::client::{self, ClientError};
pub use crate::connect::START_ON_CONNECT_FILE;
use crate::host_log::LOG_FILE;
use crate::keys::load_or_create_key_pair;
use crate::platform::command_shell::{CommandShell, Native as NativeShell};
use crate::platform::folders::{self, Folders, UserEnv};
use crate::platform::installs;
use crate::platform::socket::Endpoint;
pub use crate::platform::startup::register::Linger;
use crate::platform::startup::register::{
    self, HandedOver, HostHandOver, NativeSystem, SignInSystem, Started, register_and_start,
    user_manager_answers,
};
use crate::platform::startup::{self, Account, HostStart, HostStartup, StartupKind};
use crate::platform::terminal_size::{Foreground, Native as NativeTerminal};
use crate::platform::user_path::{self, UserPath};
use crate::server::{HOST_KEY_FILE, host_exited_within, local_endpoint};
use crate::this_computer::{self, Finding};
pub use desktop::DesktopChoice;
use desktop::DesktopStep;

/// What `floti setup` prints once the host is running.
pub const RUNNING_LINE: &str = "The Floti host is running, and starts at each sign-in.";

/// What `floti setup` prints once the host is running where it keeps running
/// with nobody signed in.
pub const KEEPS_RUNNING_LINE: &str =
    "The Floti host is running, and keeps running with nobody signed in.";

/// What `floti setup` prints in a WSL distro whose systemd user manager does
/// not answer, where the host starts when a client connects.
pub const START_ON_CONNECT_LINE: &str = "The Floti host starts when a client connects.";

/// What `floti setup` prints when nobody is signed in to start it in.
pub const AT_NEXT_SIGN_IN_LINE: &str = "The Floti host starts at the next sign-in.";

/// What `floti setup` prints on Windows, where nothing starts the host at
/// sign-in.
pub const WHEN_NEEDED_LINE: &str = "The Floti host starts when Floti or a connection needs it.";

/// The exit status when the host was registered but nobody is signed in.
pub const AT_NEXT_SIGN_IN_EXIT: u8 = 10;

/// The exit status when the host was registered and started but did not
/// answer in time.
pub const NOT_ANSWERING_EXIT: u8 = 11;

/// How long setup waits for the host it started to answer.
pub const ANSWER_DEADLINE: Duration = Duration::from_secs(60);

/// How often it looks.
const LOOK_AGAIN: Duration = Duration::from_millis(100);

/// The name the host's log sees setup's one connection as.
const CLIENT_NAME: &str = "floti setup";

/// How long setup waits for a running host it asked to hand its sessions
/// over to answer, and then to exit: it hands them to its keeper, then
/// releases its store and its data folder.
const HAND_OVER_DEADLINE: Duration = Duration::from_secs(60);

/// How setup ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupOutcome {
    /// The host is registered, started, and answers.
    Running,
    /// The host is registered, started, and answers, and keeps running with
    /// nobody signed in.
    KeepsRunning,
    /// The host is registered and starts at the next sign-in.
    AtNextSignIn,
    /// Nothing is registered: in a WSL distro with no systemd user manager,
    /// `floti connect` starts the host when a client connects.
    StartsOnConnect,
    /// Nothing is registered or started: on Windows a client starts the host
    /// when it needs one. With what was said of the logon task an earlier
    /// floti registered: that it was deleted, or a warning that it was not.
    StartsWhenNeeded(Option<String>),
    /// The host is registered and started, and did not answer in time: one
    /// line naming its log.
    NotAnswering(String),
    /// Why it failed, as one line.
    Failed(String),
}

impl SetupOutcome {
    /// Whether setup goes on to the desktop app: the host is set up, running
    /// or not.
    pub fn offers_desktop(&self) -> bool {
        !matches!(self, Self::Failed(_) | Self::NotAnswering(_))
    }

    /// What setup says on standard output before [`Self::printed`]'s line:
    /// what it did of the logon task an earlier floti registered.
    pub fn said_first(&self) -> Option<&str> {
        match self {
            Self::StartsWhenNeeded(said) => said.as_deref(),
            _ => None,
        }
    }

    /// Whether setup found nobody signed in here, so the desktop app is not
    /// offered: only where the host waits for the next sign-in.
    pub fn found_nobody_signed_in(&self) -> bool {
        matches!(self, Self::AtNextSignIn)
    }

    /// The process's exit status.
    pub fn code(&self) -> u8 {
        match self {
            Self::Running
            | Self::KeepsRunning
            | Self::StartsOnConnect
            | Self::StartsWhenNeeded(_) => 0,
            Self::AtNextSignIn => AT_NEXT_SIGN_IN_EXIT,
            Self::NotAnswering(_) => NOT_ANSWERING_EXIT,
            Self::Failed(_) => 1,
        }
    }

    /// The one line on standard output, or `None` for a failure, which goes
    /// to standard error.
    pub fn printed(&self) -> Option<&'static str> {
        match self {
            Self::Running => Some(RUNNING_LINE),
            Self::KeepsRunning => Some(KEEPS_RUNNING_LINE),
            Self::AtNextSignIn => Some(AT_NEXT_SIGN_IN_LINE),
            Self::StartsOnConnect => Some(START_ON_CONNECT_LINE),
            Self::StartsWhenNeeded(_) => Some(WHEN_NEEDED_LINE),
            Self::NotAnswering(_) | Self::Failed(_) => None,
        }
    }
}

/// What `floti setup` was told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetupOptions {
    pub linger: Linger,
    pub desktop: DesktopChoice,
}

/// What follows `setup` on the command line: at most one of `--linger` and
/// `--no-linger`, and at most one of `--desktop` and `--no-desktop`, in any
/// order. `None` for anything else, both of a pair or one given twice
/// included.
pub fn parse(args: &[&str]) -> Option<SetupOptions> {
    fn once<T>(slot: &mut Option<T>, value: T) -> Option<()> {
        match slot {
            Some(_) => None,
            None => {
                *slot = Some(value);
                Some(())
            }
        }
    }
    let (mut linger, mut desktop) = (None, None);
    for arg in args {
        match *arg {
            "--linger" => once(&mut linger, Linger::On)?,
            "--no-linger" => once(&mut linger, Linger::AsItIs)?,
            "--desktop" => once(&mut desktop, DesktopChoice::Install)?,
            "--no-desktop" => once(&mut desktop, DesktopChoice::Skip)?,
            _ => return None,
        }
    }
    Some(SetupOptions {
        linger: linger.unwrap_or_default(),
        desktop: desktop.unwrap_or_default(),
    })
}

/// Runs `floti setup` for the floti this process is, as `options` say, says
/// how it ended, then settles the desktop app when the host is set up, and
/// answers the host's exit status.
pub fn run_setup(options: SetupOptions) -> u8 {
    let linger = options.linger;
    let env = UserEnv::from_process();
    // Root, or a Windows service account, is refused below before anything
    // is set up, and its PATH is left as it is too.
    let refused = matches!(startup::account(), Account::Privileged(_));
    let path = if refused {
        None
    } else {
        native_path_sentence(&env)
    };
    for sentence in agent_sentences(&env).into_iter().chain(path) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{sentence}").and_then(|()| out.flush());
    }
    let outcome = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime.block_on(native_setup(linger)),
        Err(err) => SetupOutcome::Failed(format!("could not start: {err}")),
    };
    match &outcome {
        SetupOutcome::Failed(why) | SetupOutcome::NotAnswering(why) => {
            let line = why.replace(['\r', '\n'], " ");
            let mut err = std::io::stderr().lock();
            let _ = writeln!(err, "floti setup: {line}").and_then(|()| err.flush());
        }
        done => {
            let mut out = std::io::stdout().lock();
            for line in done.said_first().into_iter().chain(done.printed()) {
                let line = line.replace(['\r', '\n'], " ");
                let _ = writeln!(out, "{line}");
            }
            let _ = out.flush();
        }
    }
    if outcome.offers_desktop() {
        // Where nothing waits for a sign-in, whether a person is at this
        // session is the display check's: an ssh login to Windows has none.
        native_desktop(options.desktop, !outcome.found_nobody_signed_in());
    }
    outcome.code()
}

/// Setup's desktop step on this computer, for this process's user, asking on
/// its own standard input and output; `signed_in` is whether setup found
/// somebody signed in.
fn native_desktop(choice: DesktopChoice, signed_in: bool) {
    let env = UserEnv::from_process();
    let stdin = std::io::stdin();
    let terminal = desktop::can_ask(
        stdin.is_terminal(),
        std::io::stdout().is_terminal(),
        NativeTerminal.owns_standard_input(),
    );
    DesktopStep {
        choice,
        installs: &installs::Native,
        env: &env,
        signed_in,
        terminal,
        input: &mut stdin.lock(),
        out: &mut std::io::stdout(),
        err: &mut std::io::stderr(),
        add: &mut add::add_desktop_here,
    }
    .run();
}

/// What setup says of every agent the host has an adapter for, for the user
/// `env` describes, in the order the host lists them: one sentence listing
/// each installed agent with its version (and that it is signed in, where
/// its backend can ask), and one sentence naming what to run for each that
/// is missing, outside its tested range or not signed in.
pub fn agent_sentences(env: &UserEnv) -> Vec<String> {
    this_computer::agents_here(env, NativeShell.family())
        .iter()
        .filter_map(Finding::sentence)
        .map(|sentence| sentence.replace(['\r', '\n'], " "))
        .collect()
}

/// What setup says of putting `floti`, this program's own path, on the
/// `PATH` of the user `env` describes through `path`, when it is `own`, the
/// floti in the user's own folder: the line [`user_path::Added::sentence`]
/// says, or why the `PATH` could not be changed and the line that changes
/// it. `None` when nothing was changed, or `floti` is not `own`. The folder
/// is `own`'s, as the user's home names it, not `floti`'s, which the OS may
/// give with every link resolved (`/var/home` for `/home`): `floti
/// uninstall` finds the line by that same folder.
pub fn path_sentence(
    path: &dyn UserPath,
    env: &UserEnv,
    floti: &Path,
    own: Option<&Path>,
) -> Option<String> {
    if !own.is_some_and(|own| crate::install_self::same_file(own, floti)) {
        return None;
    }
    let own = own?;
    let folder = own.parent()?;
    match user_path::put_on_path(path, env, own) {
        Ok(added) => added.sentence(folder),
        Err(why) => Some(format!(
            "Floti could not put {} on your PATH: {}; this puts it there: {}",
            folder.display(),
            why.replace(['\r', '\n'], " "),
            path.fix(env, folder)
        )),
    }
}

/// Setup's `PATH` step on this computer, for the floti this process is.
#[cfg(not(feature = "testkit"))]
fn native_path_sentence(env: &UserEnv) -> Option<String> {
    use crate::platform::standalone::{Native as NativeStandalone, Standalone};
    let floti = std::env::current_exe().ok()?;
    let own = NativeStandalone.binary(env);
    path_sentence(&user_path::Native, env, &floti, own.as_deref())
}

/// In a test build of floti, which the crate's tests run as a program, the
/// user's `PATH` is never changed: the step itself is tested against a fake
/// `PATH` ([`path_sentence`]).
#[cfg(feature = "testkit")]
fn native_path_sentence(_env: &UserEnv) -> Option<String> {
    None
}

async fn native_setup(linger: Linger) -> SetupOutcome {
    if let Account::Privileged(name) = startup::account() {
        return SetupOutcome::Failed(format!(
            "The Floti host starts at your sign-in as you, not as {name}; run floti setup as yourself."
        ));
    }
    let binary = match std::env::current_exe() {
        Ok(binary) => binary,
        Err(err) => {
            return SetupOutcome::Failed(format!("could not tell where this floti is: {err}"));
        }
    };
    let start = match startup::Native.host_start(&binary) {
        Ok(start) => start,
        Err(err) => return SetupOutcome::Failed(err.to_string()),
    };
    setup(
        &UserEnv::from_process(),
        &NativeSystem,
        &start,
        linger,
        ANSWER_DEADLINE,
    )
    .await
}

/// Sets up the host for the user `env` describes as `start` says: for a
/// start at sign-in, registers its definition through `system` with
/// lingering settled as `linger` says, and, once it is started, waits up to
/// `answer_within` for it to answer; for a start when needed, takes out
/// what an earlier floti registered and starts nothing.
pub async fn setup(
    env: &UserEnv,
    system: &dyn SignInSystem,
    start: &HostStart,
    linger: Linger,
    answer_within: Duration,
) -> SetupOutcome {
    let folders = match folders::resolve(env) {
        Ok(folders) => folders,
        Err(err) => return SetupOutcome::Failed(err.to_string()),
    };
    let home = match env.require_home() {
        Ok(home) => home.to_path_buf(),
        Err(err) => return SetupOutcome::Failed(err.to_string()),
    };
    let key = match data_folder_and_key(&folders.data) {
        Ok(key) => key,
        Err(why) => return SetupOutcome::Failed(why),
    };
    let on_connect = folders.data.join(START_ON_CONNECT_FILE);
    if let HostStart::AtSignIn(definition) = start
        && definition.kind == StartupKind::SystemdUserUnit
        && system.inside_wsl()
        && !user_manager_answers(system)
    {
        // Nothing would start a unit here: `floti connect` starts the host.
        return match std::fs::write(&on_connect, START_ON_CONNECT_LINE) {
            Ok(()) => SetupOutcome::StartsOnConnect,
            Err(err) => {
                SetupOutcome::Failed(format!("could not write {}: {err}", on_connect.display()))
            }
        };
    }
    if let Err(err) = std::fs::remove_file(&on_connect)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return SetupOutcome::Failed(format!("could not remove {}: {err}", on_connect.display()));
    }
    let definition = match start {
        HostStart::AtSignIn(definition) => definition,
        HostStart::WhenNeeded { .. } => {
            return SetupOutcome::StartsWhenNeeded(register::leftovers_line(
                system,
                start,
                &folders.data,
            ));
        }
    };
    let host = LocalHost {
        folders: &folders,
        key: &key,
    };
    match register_and_start(system, &host, definition, &home, linger) {
        Ok(Started::AtNextSignIn) => SetupOutcome::AtNextSignIn,
        Ok(started @ (Started::Running | Started::KeepsRunning)) => {
            if !answers(&folders, &key, answer_within).await {
                SetupOutcome::NotAnswering(format!(
                    "the host was started but did not answer within {answer_within:?}; its log is {}",
                    folders.logs.join(LOG_FILE).display()
                ))
            } else if started == Started::KeepsRunning {
                SetupOutcome::KeepsRunning
            } else {
                SetupOutcome::Running
            }
        }
        Err(why) => SetupOutcome::Failed(why),
    }
}

/// The host on this user's folders, which proves `key`, as registering
/// meets it before it replaces the agent that runs it.
pub struct LocalHost<'a> {
    pub folders: &'a Folders,
    pub key: &'a KeyPair,
}

impl HostHandOver for LocalHost<'_> {
    /// Sends the restart frame, which a host of any protocol version since
    /// 2.0 takes in place of `hello`, from a device key made for this one
    /// connection: the host's own key is served only as its shell, which
    /// does not restart it. The host lets go of its keeper, answers what it
    /// ran, closes the connection and exits; this waits until it has let go
    /// of its data folder. On a thread and runtime of its own, since
    /// registering is synchronous and setup runs it inside a runtime.
    fn hand_over(&self) -> Result<HandedOver, String> {
        let endpoint = local_endpoint(self.folders);
        let host = self.key.public();
        let data = self.folders.data.as_path();
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|err| format!("could not start: {err}"))?;
                    let handed = runtime.block_on(async {
                        match tokio::time::timeout(HAND_OVER_DEADLINE, restart(&endpoint, &host))
                            .await
                        {
                            Ok(Ok(HandedOver::Exited)) => {
                                host_exited_within(data, HAND_OVER_DEADLINE)
                                    .await
                                    .map(|()| HandedOver::Exited)
                            }
                            Ok(other) => other,
                            Err(_) => Err(format!(
                                "the host did not answer within {HAND_OVER_DEADLINE:?}"
                            )),
                        }
                    });
                    // A wait for the host's exit that ran out may still be
                    // blocked on the lock.
                    runtime.shutdown_background();
                    handed
                })
                .join()
                .unwrap_or_else(|_| Err("the hand-over's thread panicked".to_owned()))
        })
    }
}

/// Asks the host at `endpoint`, holding it to `host`, to restart, and
/// answers once it has answered: [`HandedOver::Exited`] means it is exiting,
/// and [`HandedOver::NoHost`] that none answered on its socket.
async fn restart(endpoint: &Endpoint, host: &PublicKey) -> Result<HandedOver, String> {
    let device =
        KeyPair::generate().map_err(|err| format!("could not make a device key: {err}"))?;
    let mut connection = match client::connect(endpoint, &device, host).await {
        Ok(connection) => connection,
        Err(ClientError::Unreachable { .. }) => return Ok(HandedOver::NoHost),
        Err(err) => return Err(err.to_string()),
    };
    let asked = connection
        .send(&Message::Restart(Restart {
            client: ClientInfo {
                name: CLIENT_NAME.to_owned(),
                kind: ClientKind::Other,
                device_name: None,
            },
        }))
        .await;
    let answer = match asked {
        Ok(()) => connection.next().await,
        Err(err) => Err(err),
    };
    connection.close().await;
    match answer {
        Ok(Some(Message::RestartState(_))) => Ok(HandedOver::Exited),
        Ok(Some(_)) => Err("the host answered the restart with another message".to_owned()),
        Ok(None) | Err(_) => {
            Err("the host closed the connection without answering the restart".to_owned())
        }
    }
}

/// Makes the data folder and the host's key when they are absent, and
/// answers the key, which the host proves when it answers.
fn data_folder_and_key(data: &Path) -> Result<KeyPair, String> {
    std::fs::create_dir_all(data)
        .map_err(|err| format!("could not make {}: {err}", data.display()))?;
    load_or_create_key_pair(&data.join(HOST_KEY_FILE)).map_err(|err| err.to_string())
}

/// Whether the host on `folders` answers within `within`: it takes a
/// connection proving its own `key`, the one setup made, and answers its
/// hello ([`answered`]).
async fn answers(folders: &Folders, key: &KeyPair, within: Duration) -> bool {
    let endpoint = local_endpoint(folders);
    let deadline = Instant::now() + within;
    loop {
        if let Ok(mut connection) = client::connect(&endpoint, key, &key.public()).await {
            let said = connection.say_hello(CLIENT_NAME, ClientKind::Other).await;
            connection.close().await;
            if answered(&said) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(LOOK_AGAIN).await;
    }
}

/// Whether a host that proved setup's key answered its hello: a welcome,
/// or a refusal, which an older host still running gives a newer floti's
/// setup (an update runs setup before that host is next started). Either
/// way the host runs.
pub(crate) fn answered(said: &Result<Welcome, client::ClientError>) -> bool {
    matches!(said, Ok(_) | Err(client::ClientError::Refused(_)))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::*;
    use crate::platform::links::{FolderLinks, Native as NativeLinks};
    use crate::platform::user_path::{Added, TakesEffect};
    use crate::testkit::TestDirs;

    #[test]
    fn a_host_that_refuses_setup_s_hello_has_answered_and_one_that_did_not_prove_its_key_has_not() {
        let refused = Err(client::ClientError::Refused(
            "This client speaks Floti protocol 4.13 and the host speaks 4.3. Update the host."
                .to_owned(),
        ));
        assert!(answered(&refused));
        let closed = Err(client::ClientError::Io(
            std::io::ErrorKind::UnexpectedEof.into(),
        ));
        assert!(!answered(&closed));
        let unproven = Err(client::ClientError::HostNotProven {
            at: "socket".to_owned(),
            pinned: "key".to_owned(),
        });
        assert!(!answered(&unproven));
    }

    /// A user `PATH` that holds floti's folder when `on`, and records what
    /// it was asked to add.
    struct FakePath {
        on: bool,
        refused: Option<&'static str>,
        added: RefCell<Vec<PathBuf>>,
    }

    impl FakePath {
        fn new(on: bool) -> Self {
            Self {
                on,
                refused: None,
                added: RefCell::new(Vec::new()),
            }
        }
    }

    impl UserPath for FakePath {
        fn has(&self, _env: &UserEnv, _floti: &Path) -> Result<bool, String> {
            Ok(self.on)
        }

        fn fix(&self, _env: &UserEnv, folder: &Path) -> String {
            format!("add {}", folder.display())
        }

        fn add(&self, _env: &UserEnv, folder: &Path) -> Result<Added, String> {
            if let Some(why) = self.refused {
                return Err(why.to_owned());
            }
            self.added.borrow_mut().push(folder.to_path_buf());
            Ok(Added::Put {
                file: Some(folder.join("startup file")),
                takes: TakesEffect::Now,
            })
        }

        fn remove(&self, _env: &UserEnv, _folder: &Path) -> Result<bool, String> {
            unreachable!("setup never takes floti off PATH")
        }
    }

    /// floti in the user's own folder of the test's tree.
    fn own_floti(dirs: &TestDirs) -> PathBuf {
        let folder = dirs.home.join(".local").join("bin");
        std::fs::create_dir_all(&folder).unwrap();
        let floti = folder.join("floti");
        std::fs::write(&floti, b"floti").unwrap();
        floti
    }

    #[test]
    fn setup_puts_the_users_own_floti_on_path_and_says_which_file() {
        let dirs = TestDirs::new();
        let floti = own_floti(&dirs);
        let folder = floti.parent().unwrap();
        let path = FakePath::new(false);
        let said = path_sentence(&path, &dirs.user_env(), &floti, Some(&floti));
        assert_eq!(*path.added.borrow(), [folder.to_path_buf()]);
        assert_eq!(
            said,
            Some(format!(
                "Put {} on your PATH in {}, for terminals and logins started from now on.",
                folder.display(),
                folder.join("startup file").display()
            ))
        );
    }

    #[test]
    fn a_floti_the_os_names_through_a_link_gets_the_folder_its_home_names() {
        // The OS gives this program's path with links resolved, as Linux
        // does for a home under /var/home reached as /home: the line names
        // the folder as the home does, the one floti uninstall looks for.
        let dirs = TestDirs::new();
        let real = own_floti(&dirs);
        let linked_home = dirs.root().join("linked home");
        NativeLinks
            .link_folder(&dirs.home, &linked_home)
            .expect("link the home");
        let own = linked_home.join(".local").join("bin").join("floti");
        let path = FakePath::new(false);
        let said = path_sentence(&path, &dirs.user_env(), &real, Some(&own)).unwrap();
        let folder = own.parent().unwrap();
        assert_eq!(*path.added.borrow(), [folder.to_path_buf()]);
        assert!(
            said.starts_with(&format!("Put {} on your PATH", folder.display())),
            "{said}"
        );
    }

    #[test]
    fn setup_adds_nothing_where_floti_is_on_path_already_or_is_not_the_users_own() {
        let dirs = TestDirs::new();
        let floti = own_floti(&dirs);
        let on = FakePath::new(true);
        assert_eq!(
            path_sentence(&on, &dirs.user_env(), &floti, Some(&floti)),
            None
        );
        assert!(on.added.borrow().is_empty());

        // A floti elsewhere, such as a build run from its own folder.
        let elsewhere = dirs.folder("a build").join("floti");
        std::fs::write(&elsewhere, b"floti").unwrap();
        let off = FakePath::new(false);
        for own in [Some(floti.as_path()), None] {
            assert_eq!(path_sentence(&off, &dirs.user_env(), &elsewhere, own), None);
        }
        assert!(off.added.borrow().is_empty());
    }

    #[test]
    fn a_path_that_could_not_be_changed_is_one_line_with_the_fix() {
        let dirs = TestDirs::new();
        let floti = own_floti(&dirs);
        let folder = floti.parent().unwrap();
        let path = FakePath {
            refused: Some("could not add to ~/.profile:\nread-only"),
            ..FakePath::new(false)
        };
        assert_eq!(
            path_sentence(&path, &dirs.user_env(), &floti, Some(&floti)),
            Some(format!(
                "Floti could not put {} on your PATH: could not add to ~/.profile: read-only; this puts it there: add {}",
                folder.display(),
                folder.display()
            ))
        );
    }
}
