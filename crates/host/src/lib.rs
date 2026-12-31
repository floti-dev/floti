//! The Floti host: one process per user that owns the sessions on this
//! computer and serves them to clients.
//!
//! Clients connect on a local socket only this user can open, on this
//! computer or through the user's own login running `floti connect`, prove
//! their device key in a Noise handshake with the host key they pinned, and
//! speak `floti-protocol` inside that session. The login is the access:
//! whatever completes the handshake is served in full. A phone the user added
//! by a code needs no login: it is let in by its key ([`phones`]). Sessions run in ptys, each screen kept off-screen so a
//! client that attaches late draws it as it is, and they outlive their
//! clients: closing every client ends nothing. They outlive the host too:
//! their ptys and process trees are the session keeper's ([`keeper`]), a
//! second process the host starts, so a host that crashes, panics or is
//! killed takes none with it and the next host takes them back. Only a
//! deliberate stop ends them, and the keeper with them. The host owns their
//! lifetime: a client quitting ends the sessions it started only when it
//! asks to, a client crashing ends nothing, and a host a desktop started
//! exits by itself once nothing runs and nobody is attached.
//!
//! The modules, one concern each:
//!
//! - [`agent`]: the `AgentBackend` trait every agent CLI is run through.
//! - [`agent_tools`]: the loopback listener that serves Floti's agent tools
//!   to the sessions it hosts, one bearer token per session.
//! - [`agent_config`]: an agent's config files as composition reads them,
//!   through its backend and never written, served to clients as
//!   `config:scopes`, `config:tree` and `config:effective`; and the
//!   snapshot-first writer a note's save and a template's authoring share.
//! - [`platform`]: what differs by OS, behind one trait per concern. Nothing
//!   outside its per-OS files is conditional on the OS.
//! - [`store`]: `floti.db`, which only the host opens.
//! - [`history`]: the history index and the transcript archive in it.
//! - [`host_log`]: `host.log`, where `floti host` points its standard error,
//!   rotated so it stays bounded.
//! - [`resources`]: what each hosted session is holding (its process tree
//!   and listening ports), shaped from one read of the machine.
//! - [`usage`]: each backend's latest usage reading.
//! - [`workspace`]: the user's folders as the host serves them: settings,
//!   setup, discovery, profiles, templates and the Files view.
//! - [`session`]: sessions in ptys and the screens kept for them.
//! - [`keeper`]: `floti keeper`, the session keeper that holds every
//!   session's and plain terminal's pty and process tree, and the host's
//!   connection to it.
//! - [`plugins`]: registered plugin folders; each one's background script in
//!   a deno_core isolate of its own; and the call layer every `floti.*`
//!   method goes through, with `floti.exec`, `floti.fetch`, settings and the
//!   sealed secret store behind it.
//! - [`server`]: the local socket's clients, the Noise session each one
//!   opens with, and the protocol they speak inside it.
//! - [`route`]: how the host is reached from anywhere, through a relay, by
//!   who holds its address, as far as the computer's own SSH server or the
//!   host's own door.
//! - [`phones`]: the phones added by a code, which the host lets in by the
//!   key they prove, on a door of its own at that relay.
//! - [`phone_cli`]: `floti phone`, which adds, lists and removes them from a
//!   terminal.
//! - [`downloads`]: files brought from the network, each pinned by its size and
//!   SHA-256.
//! - [`local_models`]: the GGUF models on this computer, found in the
//!   folders the programs that download them keep them in.
//! - [`keys`]: the key pairs Floti keeps on disk, the host's and a
//!   client's, each in an owner-only file; never printed, logged or sent.
//! - [`client`]: a client's side, for the clients that link this crate: its
//!   device key and pinned host key on disk, and a Noise session to a host.
//! - [`bridge`]: `floti bridge`, that client side for a program that does
//!   not link this crate, relaying the protocol over its standard input and
//!   output, to the host on this computer or, through a transport such as
//!   the user's own `ssh`, to one on another.
//! - [`connect`]: `floti connect`, what a transport runs on the host's
//!   computer: it copies bytes between its standard input and output and the
//!   host's local socket, unchanged.
//! - [`add`]: `floti add desktop`, which installs the desktop app from the
//!   release of floti's own version, checked as `floti update` checks it.
//! - [`doctor`]: `floti doctor`, which asks each host this device uses
//!   whether it answers, and says how long it took or what stopped it.
//! - [`update`]: `floti update`, which replaces floti, then the desktop app,
//!   with its channel's newest release once every download has passed its
//!   signature and SHA-256 checks.
//! - [`local_models`]: the language models on this computer, and what of it
//!   they run on.
//! - [`speech`]: voice typing, whose model it downloads and whose engine it
//!   runs as a program of its own.
//! - [`qr`]: the modules of a QR code, and one drawn in a terminal.
//! - [`sha256`]: SHA-256, for config writes and update downloads.

/// Writes a line to standard error, as `eprintln!` does, then rotates the
/// host's log when that line took it past its limit ([`host_log`]). In
/// `floti host` standard error is the log; in a test process it is the test's
/// own. Every line the host writes about itself goes through here.
#[macro_export]
macro_rules! log_line {
    ($($arg:tt)*) => {{
        ::std::eprintln!($($arg)*);
        $crate::host_log::wrote();
    }};
}

pub mod add;
pub mod agent;
pub mod agent_cli;
pub mod agent_config;
pub mod agent_definitions;
pub mod agent_tools;
pub mod bridge;
pub mod carry;
pub mod client;
pub mod connect;
pub mod conversation;
pub mod desktop_cli;
pub mod doctor;
pub mod downloads;
pub mod error;
pub mod history;
pub mod host_log;
pub mod install_self;
pub mod keep_awake;
pub mod keeper;
pub mod keys;
pub mod local_models;
pub mod phone_cli;
pub mod phones;
pub mod platform;
pub mod plugins;
pub mod push;
pub mod qr;
pub mod resources;
pub mod restart;
pub mod route;
pub mod server;
pub mod session;
pub mod setup;
pub mod sha256;
pub mod shown_command;
pub mod speech;
pub mod status;
pub mod store;
pub mod this_computer;
pub mod uninstall;
pub mod update;
pub mod version;
pub mod workspace;

#[cfg(any(test, feature = "testkit"))]
pub mod testkit;

pub use error::{Error, Result};

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use floti_protocol::channels::host::HostStopReason;
use jiff::Timestamp;
use tokio::sync::{mpsc, watch};

use floti_protocol::Knowable;
use host_log::HostLog;
use platform::folders::{Folders, UserEnv};
use platform::process_tree::{self, ProcessTree};
use platform::standard_error;
use platform::startup::{self, StopAsks, StopSignals};
use platform::tray::{self, NotificationArea};
use server::idle::{FIRST_CLIENT_WAIT, until_idle};
use server::{Host, HostConfig, Occupancy, Stopper};

/// The exit status of a `floti host` that would not start because another
/// host has its data folder or socket: one that is still ending its sessions
/// holds them until it has, so the program that started it may try again.
pub const ALREADY_RUNNING_EXIT: u8 = 3;

/// How `floti host` was asked to run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostOptions {
    /// The desktop that started this host, as the command that opens it
    /// again: `floti host --desktop <program> [--desktop-arg <arg>]...`.
    /// Such a host outlives that desktop and exits by itself once it runs
    /// nothing and no client is attached ([`server::idle`]). `None` is a host
    /// started on its own, which runs until it is stopped.
    pub desktop: Option<DesktopCommand>,
    /// The host this one was relaunched in place of (`floti host ... --after
    /// <pid>`): it waits until that process has ended before it opens
    /// anything, since that host holds the data folder until it exits.
    pub after: Option<u32>,
}

impl HostOptions {
    /// The arguments after `floti host` that start a host like this one in
    /// its place, once the process `pid` has ended.
    fn relaunch_args(&self, pid: u32) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["host".into()];
        if let Some(desktop) = &self.desktop {
            args.push("--desktop".into());
            args.push(desktop.program.clone());
            for arg in &desktop.args {
                args.push("--desktop-arg".into());
                args.push(arg.clone());
            }
        }
        args.push("--after".into());
        args.push(pid.to_string().into());
        args
    }
}

/// How long a relaunched host waits for the one it replaces to end.
const PREDECESSOR_WAIT: Duration = Duration::from_secs(60);

/// How often it looks.
const PREDECESSOR_POLL: Duration = Duration::from_millis(25);

/// How long a stopped host waits for work still on its runtime's blocking
/// threads, such as an update check on a stalled connection, before it lets
/// go of it and exits or relaunches.
const RUNTIME_RELEASE: Duration = Duration::from_secs(5);

/// The program that started a host, and the arguments that open it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
}

/// Runs the host until it is stopped: by a client, or by Ctrl+C, SIGTERM or
/// the other stop requests the OS makes, each of which is a plain stop. The
/// user's session ending on Windows (signing out, shutting down, or Restart
/// Manager closing it) is a stop for an update instead, which leaves every
/// session to be offered for restore at the next start, and Windows waits,
/// for at most 20 s, until that stop is over ([`StopSignals::stopped`]).
///
/// A host a desktop started ([`HostOptions::desktop`]) also stops by itself,
/// as a plain stop, once it runs no session or plain terminal and no client
/// is attached. Nothing else about the desktop ends it: a desktop that quits
/// on purpose says first what becomes of its sessions (`host:quit`), and one
/// that crashes or is killed ends nothing, so its next start finds its
/// sessions still running. While it runs something with no client attached,
/// it shows in the notification area, with its session count, Open (that
/// desktop again) and Stop host ([`platform::tray`]).
///
/// It refuses to start from an SSH session or as root or a Windows service
/// account before it opens anything, and refuses when another host already
/// has its data folder or socket ([`Error::AlreadyRunning`]). Whatever stops
/// it before it listens, it says why on the console ([`not_started`]).
///
/// Past the refusals, the first thing it opens is its log ([`host_log`]):
/// its standard error goes there from then on, a panic's message and a
/// failed allocation's last line included, after a line naming its version,
/// process and start.
///
/// A host stopped to be relaunched ([`HostStopReason::Relaunch`]: `floti
/// update` or its own background update put a new floti where it was
/// started from) starts that floti in its place as the last thing it does,
/// with the arguments it was started with, through
/// [`ProcessTree::replace_this_process`]: the old host hands over, in the
/// user's own session, rather than anything else starting the new one. The
/// new host takes back the session keeper the old one let go of.
pub fn run_host(options: HostOptions) -> Result<()> {
    // Before an update can move or replace it: the path a relaunch starts,
    // and how it starts it.
    let program = std::env::current_exe().ok();
    let relaunch_args = options.relaunch_args(std::process::id());
    if let Some(pid) = options.after {
        wait_for_predecessor(pid, &process_tree::Native);
    }
    let env = UserEnv::from_process();
    if let Some(refusal) = startup::launch_refusal(&env, startup::account()) {
        return not_started(Err(Error::Refused(refusal)));
    }
    let mut config = not_started(HostConfig::from_env(&env))?;
    let data = config.folders.data.clone();
    config.run.desktop = options.desktop.is_some();
    let started = Timestamp::now();
    let log = open_log(&config.folders);
    host_log::note_panics();
    log_line!("{}", host_log::start_line(started));
    #[cfg(any(test, feature = "testkit"))]
    host_log::crash_if_asked(&config.folders.data);
    let runtime = not_started(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|err| Error::io("start the host's runtime", err)),
    )?;
    let reason = runtime.block_on(async {
        let mut signals = not_started(StopSignals::register())?;
        // Dropped once the stop is over, and on every way out before it: a
        // Windows session that is ending waits for it, so the host is not
        // ended before its sessions are recorded.
        let stopped = signals.stopped();
        let host = not_started(Host::start(config))?;
        if let Some(log) = log {
            own_log(log, started);
        }
        remove_leftovers_at_start(&env, data);
        say(&format!("Floti host is listening at {}.", host.endpoint()));
        let stopper = host.stopper();
        let mut area = None;
        if let Some(desktop) = options.desktop {
            area = notification_area(desktop, host.occupancy(), stopper.clone());
            let occupancy = host.occupancy();
            let stopper = stopper.clone();
            tokio::spawn(async move {
                until_idle(occupancy, FIRST_CLIENT_WAIT).await;
                if stopper.stop(HostStopReason::Stop) {
                    say("Floti host is stopping: nothing is running and no client is attached.");
                }
            });
        }
        // What the OS's stop request asked, once it is the stop carried out.
        let asked = Arc::new(OnceLock::new());
        tokio::spawn({
            let asked = Arc::clone(&asked);
            async move {
                let request = signals.recv().await;
                say(&format!("Floti host is stopping: {}.", request.what));
                // A session ending: the OS ends the sessions' processes too,
                // in no set order, so the stop is one for an update, which
                // freezes the records before it ends them, so none Windows
                // kills meanwhile is recorded as exited, and leaves every row
                // running for the next start to offer for restore once. The
                // service manager's stop hands the sessions to the keeper.
                if stopper.stop(request.reason()) {
                    let _ = asked.set(request.asks);
                }
            }
        });
        let reason = host.run_until_stopped().await;
        stopped.finish();
        if let Some(area) = area
            && let Err(err) = area.hide()
        {
            log_line!("floti host: the notification area: {err}");
        }
        reason.map(|reason| (reason, asked.get().copied()))
    });
    // Not a plain drop, which waits for every blocking task however long it
    // takes: the sessions are ended or handed to the keeper by now.
    runtime.shutdown_timeout(RUNTIME_RELEASE);
    let (reason, asked) = reason?;
    say(match (reason, asked) {
        (HostStopReason::Stop, _) => "Floti host stopped.",
        (HostStopReason::Update, Some(StopAsks::SessionEnding)) => {
            "Floti host stopped as the session ended; its next start offers its sessions for restore."
        }
        (HostStopReason::Update, _) => "Floti host stopped for an update.",
        (HostStopReason::Restart, Some(StopAsks::HandOver)) => {
            "Floti host stopped as its service manager asked; its sessions run on in the session keeper for the next host to take back."
        }
        (HostStopReason::Restart, _) => {
            "Floti host stopped to be restarted for an update; its sessions run on in the session keeper."
        }
        (HostStopReason::Relaunch, _) => {
            "Floti host stopped to start the new floti in its place; its sessions run on in the session keeper."
        }
    });
    if reason == HostStopReason::Relaunch {
        return relaunch(program.as_deref(), &relaunch_args, &process_tree::Native);
    }
    Ok(())
}

/// Takes out what an earlier floti registered at sign-in that this one does
/// not (on Windows the logon task "Floti host"), on a thread of its own so
/// the start does not wait for it, and says what it did in the log
/// ([`startup::register::leftovers_at_start`]). It never ends what the task
/// started, and asks nothing of a host run read-only beside the installed
/// Floti.
#[cfg(not(any(test, feature = "testkit")))]
fn remove_leftovers_at_start(env: &UserEnv, data: PathBuf) {
    use platform::startup::HostStartup;
    use platform::startup::register::{NativeSystem, leftovers_at_start};
    let Ok(start) = std::env::current_exe().and_then(|binary| {
        startup::Native
            .host_start(&binary)
            .map_err(|err| std::io::Error::other(err.to_string()))
    }) else {
        return;
    };
    if !matches!(start, startup::HostStart::WhenNeeded { .. }) {
        return;
    }
    let env = env.clone();
    let spawned = std::thread::Builder::new()
        .name("leftover sign-in entry".to_owned())
        .spawn(move || {
            if let Some(line) = leftovers_at_start(&NativeSystem, &start, &data, &env) {
                log_line!("floti host: {line}");
            }
        });
    if let Err(err) = spawned {
        log_line!("floti host: could not look for an earlier floti's logon task: {err}");
    }
}

/// In a test build, which the crate's tests run as a program, this
/// computer's Task Scheduler is never asked: the cleanup is tested against a
/// fake one.
#[cfg(any(test, feature = "testkit"))]
fn remove_leftovers_at_start(_env: &UserEnv, _data: PathBuf) {}

/// Starts the floti at `program` with `args` in this host's place.
fn relaunch(program: Option<&Path>, args: &[OsString], tree: &impl ProcessTree) -> Result<()> {
    let program: PathBuf = program.map(Path::to_path_buf).ok_or_else(|| {
        Error::Refused("floti cannot find its own file to start again.".to_owned())
    })?;
    let words: Vec<&str> = args
        .iter()
        .map(|arg| {
            arg.to_str().ok_or_else(|| {
                Error::Refused(format!(
                    "the argument {} is not valid Unicode, so the new host was not started.",
                    arg.display()
                ))
            })
        })
        .collect::<Result<_>>()?;
    log_line!("floti host: starting {} in its place.", program.display());
    tree.replace_this_process(&program, &words)
        .map_err(|err| Error::io("start the new floti in the host's place", err))
}

/// Waits, up to [`PREDECESSOR_WAIT`], until the host `pid` this one was
/// relaunched in place of has ended. A host relaunched by `exec` is that
/// process, and does not wait for itself. One that has not ended by then is
/// left to [`Host::start`], which refuses while it holds the data folder.
fn wait_for_predecessor(pid: u32, tree: &impl ProcessTree) {
    if pid == std::process::id() {
        return;
    }
    let deadline = Instant::now() + PREDECESSOR_WAIT;
    while tree.is_alive(pid) == Knowable::Known(true) && Instant::now() < deadline {
        std::thread::sleep(PREDECESSOR_POLL);
    }
}

/// Opens the host's log in its logs folder and points standard error at it,
/// before anything else the host opens, so that whatever it writes from here
/// to its end is kept. A host that cannot open it says so where standard
/// error still goes, and runs on without one.
fn open_log(folders: &Folders) -> Option<&'static HostLog> {
    match host_log::install(
        &folders.logs,
        host_log::log_limit(&folders.data),
        standard_error::Native,
    ) {
        Ok(log) => Some(log),
        Err(err) => {
            log_line!("floti host: it keeps no log file: {err}");
            None
        }
    }
}

/// Once the host holds its data folder, no other host writes its log: one
/// past its limit is rotated now, and the new file opens with the start line
/// again.
fn own_log(log: &HostLog, started: Timestamp) {
    match log.own() {
        Ok(true) => log_line!("{}", host_log::start_line(started)),
        Ok(false) => {}
        Err(err) => log_line!("floti host: the log was not rotated: {err}"),
    }
}

/// Shows a host a desktop started in the notification area, as
/// [`tray::run`] decides, for as long as the host runs. `None` where the OS
/// has no notification area Floti draws in, or it could not be reached: the
/// host runs on as it would have.
fn notification_area(
    desktop: DesktopCommand,
    occupancy: watch::Receiver<Occupancy>,
    stopper: Stopper,
) -> Option<Arc<tray::Native>> {
    let (picked, picks) = mpsc::unbounded_channel();
    let area = match tray::Native::start(move |item| {
        let _ = picked.send(item);
    }) {
        Ok(area) => Arc::new(area),
        Err(Error::Unsupported { .. }) => return None,
        Err(err) => {
            log_line!("floti host: it shows no icon in the notification area: {err}");
            return None;
        }
    };
    tokio::spawn(tray::run(
        Arc::clone(&area),
        desktop,
        occupancy,
        picks,
        move || {
            if stopper.stop(HostStopReason::Stop) {
                say("Floti host is stopping: it was stopped from the notification area.");
            }
        },
    ));
    Some(area)
}

/// Says why the host did not start, on the console beside the line it
/// prints once it listens, where the desktop that started it reads it and
/// shows it. Standard error says it too, but nobody need be reading that.
fn not_started<T>(result: Result<T>) -> Result<T> {
    if let Err(err) = &result {
        say(&format!("Floti host did not start: {err}"));
    }
    result
}

/// A line on the console, where there is one. A host started at sign-in may
/// have nowhere to print, and the desktop that started one stops reading once
/// it is listening and may have gone since; neither is a reason to fail.
fn say(line: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}
