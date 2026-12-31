//! `floti setup`, against a fake OS: the data folder and host key it makes,
//! the start-at-sign-in entry it writes and registers with each OS's
//! per-user mechanism, and the host it starts through that mechanism; on
//! Windows, that it registers and starts nothing, and deletes the logon task
//! an earlier floti registered without ending the host that task started.
//!
//! Nothing here registers anything on this computer. Every OS command setup
//! runs goes to a [`FakeOs`] that records it and plays Task Scheduler (only
//! for what an earlier floti left there), launchd or systemd's user manager: it keeps their entries in memory, and
//! "starts the host" by starting a real one in-process on the test's own
//! folders, so setup's wait for it to answer meets a real host. For Linux it
//! also plays `systemctl get-default` (a desktop, a server, or a computer
//! that cannot tell) and logind's lingering through `loginctl show-user` and
//! `loginctl enable-linger` (off, on, or refused). Every
//! folder is in the test's temporary tree, the home folder included, and
//! all three OSes are played on every OS.
//!
//! The desktop step runs in-process too, through `floti add desktop`'s own
//! code against a loopback server serving floti's own release, signed with a
//! key made in the test (as `tests/it/add.rs` serves it), with this OS's
//! installs looking only in the test's Applications folder and installing
//! nothing: what would be installed is recorded.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::common::{Served, Server, Signer};
use floti_host::add;
use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::install_self::SETUP_ARGS;
use floti_host::platform::folders::{
    CONFIG_DIR_VAR, DATA_DIR_VAR, LOG_DIR_VAR, RUNTIME_DIR_VAR, UserEnv,
};
use floti_host::platform::installs::{
    DESKTOP_DIR_VAR, DISPLAY_TEST_VAR, Desktop, FakeDesktop, Installs, Native as NativeInstalls,
};
use floti_host::platform::launcher::{Native as NativeLauncher, ProgramLauncher};
use floti_host::platform::process_table::ProcessRow;
use floti_host::platform::startup::register::linger_refused_line;
use floti_host::platform::startup::register::{OsCommand, Ran, SignInSystem};
use floti_host::platform::startup::{HostStart, StartupDefinition, linux, macos, windows};
use floti_host::server::{
    HOST_KEY_FILE, HostConfig, LOCK_FILE as HOST_LOCK_FILE, host_public_key, local_endpoint,
};
use floti_host::setup::agent_sentences;
use floti_host::setup::desktop::{DesktopOutcome, DesktopStep, question};
use floti_host::setup::{
    AT_NEXT_SIGN_IN_EXIT, AT_NEXT_SIGN_IN_LINE, DesktopChoice, KEEPS_RUNNING_LINE, Linger,
    NOT_ANSWERING_EXIT, RUNNING_LINE, START_ON_CONNECT_FILE, START_ON_CONNECT_LINE, SetupOptions,
    SetupOutcome, WHEN_NEEDED_LINE, parse, setup,
};
use floti_host::testkit::{
    FakeAgent, FakeCodex, FakePi, PATIENCE, RunningHost, TestClient, TestDirs, run_floti,
};
use floti_host::this_computer::{Finding, SETUP_FIX, sign_in_finding, start_at_sign_in};
use floti_host::update::signature::TEST_UPDATE_MARKER;
use floti_host::version::FLOTI_VERSION;
use floti_protocol::channels::common::SessionStatus;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{SessionList, SessionStart, StartSessionRequest};

const UNIX_FLOTI: &str = "/home/me/.local/bin/floti";
const UID: &str = "501";

/// The user setup runs as: the test's home, and every Floti folder moved
/// into the test's tree.
fn user(dirs: &TestDirs) -> UserEnv {
    let mut env = dirs.user_env();
    for (name, folder) in [
        (DATA_DIR_VAR, &dirs.data),
        (LOG_DIR_VAR, &dirs.logs),
        (CONFIG_DIR_VAR, &dirs.config),
        (RUNTIME_DIR_VAR, &dirs.runtime),
    ] {
        env.vars
            .insert(name.into(), folder.clone().into_os_string());
    }
    env
}

/// What each host the fake OS starts runs with: the test's folders and the
/// fake agent, its sessions in a session keeper as an installed host's are.
fn host_configs(dirs: &TestDirs, agent: &FakeAgent) -> HostConfigs {
    let folders = dirs.folders();
    let backend: Arc<dyn AgentBackend> = Arc::new(agent.backend(Vec::<&str>::new()));
    Box::new(move || HostConfig {
        run: Default::default(),
        endpoint: local_endpoint(&folders),
        folders: folders.clone(),
        backends: vec![Arc::clone(&backend)],
        inherited_env: std::env::vars_os().collect(),
    })
}

type HostConfigs = Box<dyn Fn() -> HostConfig + Send + Sync>;

/// What the fake OS's mechanisms hold.
#[derive(Default)]
struct OsState {
    /// Every command run, as its command line.
    runs: Vec<String>,
    /// Task Scheduler's tasks, by name: the XML an earlier floti imported.
    tasks: BTreeMap<String, Vec<u8>>,
    /// launchd's agents loaded in the GUI domain, by label: the property
    /// list it was given.
    loaded: BTreeMap<String, Vec<u8>>,
    /// The user units systemd's user manager has enabled.
    enabled: BTreeSet<String>,
    /// Whether lingering is on for the user, as logind keeps it.
    lingering: bool,
    /// How many times the mechanism started the host.
    starts: usize,
    /// The host it started, running on the test's folders.
    host: Option<RunningHost>,
    /// The hosts launchd's bootout took, each with whether it still held
    /// the data folder then: a bootout sends a running host SIGTERM.
    booted_out: Vec<(RunningHost, bool)>,
}

/// What `loginctl enable-linger` writes where policy lets only an
/// administrator turn lingering on.
const LINGER_REFUSED: &str = "Could not enable linger: Access denied";

/// The user `id -un` names.
const USER_NAME: &str = "me";

/// An OS that is signed in to or not, plays Task Scheduler, launchd and
/// systemd's user manager in memory, and starts the host when one of them
/// is asked to. On Linux it also plays `systemctl get-default`, answering
/// `default_target` (or failing, when it is `None`, as a computer that cannot
/// tell), and logind's lingering through `loginctl`.
struct FakeOs {
    signed_in: bool,
    /// A command line that starts with this fails, writing `fails_with`.
    fails: Option<(String, String)>,
    default_target: Option<String>,
    /// `loginctl enable-linger` is refused, writing [`LINGER_REFUSED`].
    linger_refused: bool,
    /// Runs inside a WSL distro; `Some(answers)` says whether systemd.s user
    /// manager answers there (`systemctl --user show-environment`).
    wsl: Option<bool>,
    /// The mechanism starts no host, as one that hangs before its socket
    /// opens.
    silent: bool,
    config: HostConfigs,
    /// The data folder, whose lock says whether a host runs.
    data: PathBuf,
    state: Mutex<OsState>,
}

impl FakeOs {
    /// A computer that boots to a desktop, with lingering off.
    fn new(dirs: &TestDirs, agent: &FakeAgent, signed_in: bool) -> Self {
        Self {
            signed_in,
            fails: None,
            default_target: Some("graphical.target".to_owned()),
            linger_refused: false,
            wsl: None,
            silent: false,
            config: host_configs(dirs, agent),
            data: dirs.data.clone(),
            state: Mutex::new(OsState::default()),
        }
    }

    /// A Linux computer that boots to no desktop, signed in to over ssh,
    /// with lingering off.
    fn server(dirs: &TestDirs, agent: &FakeAgent) -> Self {
        Self::new(dirs, agent, true).booting_to(Some("multi-user.target"))
    }

    fn failing(mut self, line: &str, says: &str) -> Self {
        self.fails = Some((line.to_owned(), says.to_owned()));
        self
    }

    fn booting_to(mut self, target: Option<&str>) -> Self {
        self.default_target = target.map(str::to_owned);
        self
    }

    fn lingering(self) -> Self {
        self.state.lock().unwrap().lingering = true;
        self
    }

    /// Inside a WSL distro, whose systemd user manager answers or not.
    fn in_wsl(mut self, user_manager_answers: bool) -> Self {
        self.wsl = Some(user_manager_answers);
        self
    }

    fn starting_a_silent_host(mut self) -> Self {
        self.silent = true;
        self
    }

    fn refusing_linger(mut self) -> Self {
        self.linger_refused = true;
        self
    }

    fn lingers(&self) -> bool {
        self.state.lock().unwrap().lingering
    }

    fn enabled(&self) -> Vec<String> {
        self.state.lock().unwrap().enabled.iter().cloned().collect()
    }

    fn runs(&self) -> Vec<String> {
        self.state.lock().unwrap().runs.clone()
    }

    fn starts(&self) -> usize {
        self.state.lock().unwrap().starts
    }

    /// Starts the host, as the mechanism would in the signed-in session; a
    /// host already running is left as it is.
    fn start_host(&self, state: &mut OsState) {
        state.starts += 1;
        if !self.silent && state.host.is_none() {
            state.host = Some(RunningHost::start((self.config)()));
        }
    }

    /// Whether a host holds the data folder now.
    fn host_holds_the_data_folder(&self) -> bool {
        std::fs::File::options()
            .read(true)
            .open(self.data.join(HOST_LOCK_FILE))
            .is_ok_and(|file| file.try_lock().is_err())
    }

    /// How each host launchd's bootout took had stopped, with whether it
    /// still ran when it was booted out.
    async fn booted_out(&self) -> Vec<(HostStopReason, bool)> {
        let taken = std::mem::take(&mut self.state.lock().unwrap().booted_out);
        let mut stopped = Vec::new();
        for (host, running) in taken {
            stopped.push((host.stop(HostStopReason::Stop).await, running));
        }
        stopped
    }

    async fn stop(&self) {
        let host = self.state.lock().unwrap().host.take();
        if let Some(host) = host {
            host.stop(HostStopReason::Stop).await;
        }
        self.booted_out().await;
    }
}

fn ok(stdout: &str) -> io::Result<Ran> {
    Ok(Ran {
        success: true,
        stdout: stdout.to_owned(),
        stderr: String::new(),
    })
}

fn failed(stderr: &str) -> io::Result<Ran> {
    Ok(Ran {
        success: false,
        stdout: String::new(),
        stderr: stderr.to_owned(),
    })
}

impl SignInSystem for FakeOs {
    fn run(&self, command: &OsCommand) -> io::Result<Ran> {
        let line = command.described();
        let mut state = self.state.lock().unwrap();
        state.runs.push(line.clone());
        if let Some((prefix, says)) = &self.fails
            && line.starts_with(prefix.as_str())
        {
            return failed(says);
        }
        let args: Vec<String> = command
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match (command.program.as_str(), args.as_slice()) {
            ("schtasks", ["/Query", "/FO", "CSV", "/NH"]) => {
                if state.tasks.is_empty() {
                    return ok(
                        "INFO: There are no scheduled tasks presently available at your access level.\r\n",
                    );
                }
                let rows: String = state
                    .tasks
                    .keys()
                    .map(|name| format!("\"\\{name}\",\"N/A\",\"Ready\"\r\n"))
                    .collect();
                ok(&rows)
            }
            // Deleting a task leaves whatever it started running.
            ("schtasks", ["/Delete", "/TN", name, "/F"]) if state.tasks.contains_key(*name) => {
                state.tasks.remove(*name);
                ok("SUCCESS: The scheduled task \"Floti host\" was successfully deleted.")
            }
            ("id", ["-u"]) => ok(&format!("{UID}\n")),
            ("launchctl", ["print", domain]) if *domain == format!("gui/{UID}") => {
                if self.signed_in {
                    ok("gui/501 = {}")
                } else {
                    failed("Bad request.\nCould not find domain for user gui: 501")
                }
            }
            ("launchctl", ["print", service]) => match service.strip_prefix("gui/501/") {
                Some(label) if self.signed_in && state.loaded.contains_key(label) => ok("{}"),
                _ => failed("Bad request.\nCould not find service in domain for user gui: 501"),
            },
            ("launchctl", ["bootout", service]) => {
                let label = service.strip_prefix("gui/501/").unwrap_or_default();
                state.loaded.remove(label);
                if let Some(host) = state.host.take() {
                    let running = self.host_holds_the_data_folder();
                    state.booted_out.push((host, running));
                }
                ok("")
            }
            ("launchctl", ["bootstrap", "gui/501", file]) => {
                let plist = std::fs::read(file)?;
                let label = Path::new(file)
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if state.loaded.contains_key(&label) {
                    return failed("Bootstrap failed: 5: Input/output error");
                }
                state.loaded.insert(label, plist);
                // RunAtLoad: launchd starts it as it loads it.
                self.start_host(&mut state);
                ok("")
            }
            ("launchctl", ["kickstart", service]) => {
                let label = service.strip_prefix("gui/501/").unwrap_or_default();
                if !state.loaded.contains_key(label) {
                    return failed("Could not find service in domain");
                }
                self.start_host(&mut state);
                ok("")
            }
            ("id", ["-un"]) => ok(&format!("{USER_NAME}\n")),
            ("systemctl", ["get-default"]) => match &self.default_target {
                Some(target) => ok(&format!("{target}\n")),
                None => failed(
                    "System has not been booted with systemd as init system (PID 1). Can't operate.\nFailed to connect to bus: Host is down",
                ),
            },
            ("loginctl", ["show-user", uid, "--property=Linger", "--value"]) if *uid == UID => {
                ok(if state.lingering { "yes\n" } else { "no\n" })
            }
            ("loginctl", ["enable-linger"]) => {
                if self.linger_refused {
                    return failed(&format!("{LINGER_REFUSED}\n"));
                }
                state.lingering = true;
                ok("")
            }
            ("systemctl", ["--user", "show-environment"]) if self.wsl != Some(false) => {
                ok("HOME=/home/me
")
            }
            ("systemctl", ["--user", "daemon-reload"]) => ok(""),
            ("systemctl", ["--user", "enable", unit]) => {
                state.enabled.insert((*unit).to_owned());
                ok("")
            }
            ("systemctl", ["--user", "is-enabled", unit]) => {
                if state.enabled.contains(*unit) {
                    ok("enabled\n")
                } else {
                    Ok(Ran {
                        success: false,
                        stdout: "disabled\n".to_owned(),
                        stderr: String::new(),
                    })
                }
            }
            ("systemctl", ["--user", "start", unit]) if state.enabled.contains(*unit) => {
                self.start_host(&mut state);
                ok("")
            }
            _ => failed(&format!("the fake OS does not know `{line}`")),
        }
    }

    fn desktop_session(&self) -> io::Result<bool> {
        Ok(self.signed_in)
    }

    fn inside_wsl(&self) -> bool {
        self.wsl.is_some()
    }
}

/// Runs setup for `definition` as the test's user against `os`, with no
/// flag, as the desktop's install runs it.
async fn run_setup(dirs: &TestDirs, os: &FakeOs, definition: &StartupDefinition) -> SetupOutcome {
    run_setup_with(dirs, os, definition, Linger::ByComputer).await
}

async fn run_setup_with(
    dirs: &TestDirs,
    os: &FakeOs,
    definition: &StartupDefinition,
    linger: Linger,
) -> SetupOutcome {
    let start = HostStart::AtSignIn(definition.clone());
    setup(&user(dirs), os, &start, linger, PATIENCE).await
}

/// How the host starts on Windows: when a client needs it.
fn when_needed() -> HostStart {
    HostStart::WhenNeeded {
        leftover: windows::LEFTOVER_TASK,
    }
}

/// Runs setup as it runs on Windows.
async fn run_windows_setup(dirs: &TestDirs, os: &FakeOs) -> SetupOutcome {
    setup(
        &user(dirs),
        os,
        &when_needed(),
        Linger::ByComputer,
        PATIENCE,
    )
    .await
}

/// Where an earlier floti kept its logon task's XML.
fn task_file(dirs: &TestDirs) -> PathBuf {
    dirs.data.join("startup").join("Floti host.xml")
}

const QUERY: &str = "schtasks /Query /FO CSV /NH";
const DELETE: &str = "schtasks /Delete /TN Floti host /F";

fn plist_file(dirs: &TestDirs) -> PathBuf {
    dirs.home
        .join("Library")
        .join("LaunchAgents")
        .join("dev.floti.host.plist")
}

fn unit_file(dirs: &TestDirs) -> PathBuf {
    dirs.home
        .join(".config")
        .join("systemd")
        .join("user")
        .join("floti.service")
}

/// Asserts no command asked for admin rights or a system-wide entry.
fn assert_per_user_only(runs: &[String]) {
    for run in runs {
        for word in [
            "sudo",
            "runas",
            "/RU",
            "SYSTEM",
            "--system",
            "LaunchDaemons",
            "/etc/",
        ] {
            assert!(!run.contains(word), "{run:?} names {word}");
        }
    }
}

/// Asserts the host setup made a key for answers on the test's folders,
/// with that key.
async fn assert_host_answers_with_the_key_setup_made(dirs: &TestDirs) {
    assert!(dirs.data.join(HOST_KEY_FILE).is_file());
    let key = host_public_key(&dirs.data)
        .unwrap()
        .expect("setup made the host key");
    let client =
        floti_host::testkit::TestClient::connect(&local_endpoint(&dirs.folders()), &[]).await;
    assert_eq!(client.host_key(), key);
}

// ---------------------------------------------------------------------------
// S4: registered with the OS's per-user mechanism, started in the signed-in
// session through it, and said to be running on one line
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s4_on_windows_setup_registers_nothing_starts_no_host_and_says_the_host_starts_when_needed()
{
    for signed_in in [true, false] {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let os = FakeOs::new(&dirs, &agent, signed_in);

        let outcome = run_windows_setup(&dirs, &os).await;

        assert_eq!(outcome, SetupOutcome::StartsWhenNeeded(None));
        assert_eq!(outcome.code(), 0, "never {AT_NEXT_SIGN_IN_EXIT}");
        assert_eq!(outcome.printed(), Some(WHEN_NEEDED_LINE));
        assert!(!WHEN_NEEDED_LINE.contains('\n'));
        assert!(!outcome.found_nobody_signed_in());
        // It only looked for what an earlier floti left.
        assert_eq!(os.runs(), [QUERY]);
        assert!(os.state.lock().unwrap().tasks.is_empty());
        assert_eq!(os.starts(), 0, "no host was started");
        assert!(!dirs.data.join("startup").exists());
        // The data folder and its key are there for the host a client starts.
        assert!(host_public_key(&dirs.data).unwrap().is_some());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn on_windows_setup_deletes_the_logon_task_an_earlier_floti_registered_and_its_xml_and_the_host_it_started_runs_on()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    // What preview.12's setup left: the task, its XML, and the host the task
    // started at sign-in, running.
    let xml = task_file(&dirs);
    std::fs::create_dir_all(xml.parent().unwrap()).unwrap();
    std::fs::write(&xml, b"<Task/>").unwrap();
    {
        let mut state = os.state.lock().unwrap();
        state
            .tasks
            .insert("Floti host".to_owned(), b"<Task/>".to_vec());
        os.start_host(&mut state);
    }

    let outcome = run_windows_setup(&dirs, &os).await;

    assert_eq!(
        outcome.said_first(),
        Some(
            "Deleted the logon task \"Floti host\" an earlier floti registered; the Floti host starts when Floti or a connection needs it."
        )
    );
    assert_eq!(outcome.printed(), Some(WHEN_NEEDED_LINE));
    assert_eq!(outcome.code(), 0);
    assert_eq!(os.runs(), [QUERY, DELETE]);
    assert!(os.state.lock().unwrap().tasks.is_empty());
    assert!(!xml.exists());
    assert!(!dirs.data.join("startup").exists(), "its emptied folder");
    // Never `schtasks /End`: the host the task started still answers, and
    // nothing started another.
    assert_eq!(os.starts(), 1);
    assert_host_answers_with_the_key_setup_made(&dirs).await;

    // Run again, as the next update does: nothing left to delete or say.
    assert_eq!(
        run_windows_setup(&dirs, &os).await,
        SetupOutcome::StartsWhenNeeded(None)
    );
    assert_eq!(os.runs(), [QUERY, DELETE, QUERY]);
    os.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_macos_a_host_started_that_does_not_answer_in_time_is_its_own_outcome_and_status() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true).starting_a_silent_host();
    let definition = macos::launch_agent(Path::new(UNIX_FLOTI)).unwrap();
    let start = HostStart::AtSignIn(definition);

    // No time to wait: the one look finds no host.
    let outcome = setup(
        &user(&dirs),
        &os,
        &start,
        Linger::ByComputer,
        std::time::Duration::ZERO,
    )
    .await;

    let SetupOutcome::NotAnswering(line) = &outcome else {
        panic!("{outcome:?}");
    };
    assert!(line.contains("did not answer"), "{line}");
    assert_eq!(outcome.code(), NOT_ANSWERING_EXIT);
    assert!(!outcome.offers_desktop());
    assert!(os.starts() > 0, "the host was started");
}

#[tokio::test(flavor = "multi_thread")]
async fn s4_on_macos_setup_writes_the_launch_agent_loads_it_in_the_gui_domain_and_says_the_host_is_running()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    let definition = macos::launch_agent(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::Running);
    let plist = plist_file(&dirs);
    assert_eq!(std::fs::read(&plist).unwrap(), definition.file_bytes());
    assert_eq!(
        os.runs(),
        [
            "id -u".to_owned(),
            "launchctl print gui/501".to_owned(),
            "launchctl print gui/501/dev.floti.host".to_owned(),
            format!("launchctl bootstrap gui/501 {}", plist.display()),
            "launchctl kickstart gui/501/dev.floti.host".to_owned(),
        ]
    );
    assert_per_user_only(&os.runs());
    assert!(definition.contents.contains("<string>Aqua</string>"));
    assert_host_answers_with_the_key_setup_made(&dirs).await;
    os.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s4_on_linux_setup_writes_the_user_unit_enables_and_starts_it_with_the_user_manager_and_says_the_host_is_running()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::Running);
    assert_eq!(
        std::fs::read(unit_file(&dirs)).unwrap(),
        definition.file_bytes()
    );
    // A computer that boots to a desktop: lingering is left as it is, never
    // asked about, and the host runs in the desktop session.
    assert_eq!(
        os.runs(),
        [
            "systemctl get-default",
            "systemctl --user daemon-reload",
            "systemctl --user enable floti.service",
            "systemctl --user start floti.service",
        ]
    );
    assert_eq!(outcome.printed(), Some(RUNNING_LINE));
    assert!(!os.lingers());
    assert_per_user_only(&os.runs());
    assert_host_answers_with_the_key_setup_made(&dirs).await;
    os.stop().await;
}

// ---------------------------------------------------------------------------
// A Linux server: lingering on, so the host runs with nobody signed in
// ---------------------------------------------------------------------------

/// What setup runs on a Linux server with lingering off, before the unit.
fn turning_lingering_on() -> Vec<String> {
    [
        "systemctl get-default",
        "id -u",
        "loginctl show-user 501 --property=Linger --value",
        "loginctl enable-linger",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn registering_the_unit() -> Vec<String> {
    [
        "systemctl --user daemon-reload",
        "systemctl --user enable floti.service",
        "systemctl --user start floti.service",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[tokio::test(flavor = "multi_thread")]
async fn s1_on_a_linux_server_setup_turns_lingering_on_as_the_user_then_starts_the_unit_and_says_it_keeps_running_with_nobody_signed_in()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::server(&dirs, &agent);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::KeepsRunning);
    assert_eq!(outcome.code(), 0);
    assert_eq!(outcome.printed(), Some(KEEPS_RUNNING_LINE));
    assert!(!KEEPS_RUNNING_LINE.contains('\n'));
    // Lingering first, with the user's own loginctl naming no user, then the
    // unit through the user's own service manager.
    assert_eq!(
        os.runs(),
        [turning_lingering_on(), registering_the_unit()].concat()
    );
    assert_per_user_only(&os.runs());
    assert!(os.lingers());
    assert_eq!(
        std::fs::read(unit_file(&dirs)).unwrap(),
        definition.file_bytes()
    );
    assert_eq!(os.starts(), 1);
    assert_host_answers_with_the_key_setup_made(&dirs).await;
    os.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s1_a_linux_computer_that_cannot_tell_its_default_target_is_set_up_as_a_server() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true).booting_to(None);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::KeepsRunning);
    assert_eq!(
        os.runs(),
        [turning_lingering_on(), registering_the_unit()].concat()
    );
    os.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s2_on_a_linux_server_with_lingering_on_setup_run_again_for_an_update_leaves_it_and_replaces_its_one_unit()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::server(&dirs, &agent).lingering();
    let first = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();
    assert_eq!(
        run_setup(&dirs, &os, &first).await,
        SetupOutcome::KeepsRunning
    );
    let moved = linux::user_unit(Path::new("/home/me/bin/floti")).unwrap();
    assert_eq!(
        run_setup(&dirs, &os, &moved).await,
        SetupOutcome::KeepsRunning
    );

    // Asked whether it is on, each time, and never told to change it.
    let asked: Vec<String> = [
        "systemctl get-default",
        "id -u",
        "loginctl show-user 501 --property=Linger --value",
    ]
    .map(str::to_owned)
    .to_vec();
    assert_eq!(
        os.runs(),
        [
            asked.clone(),
            registering_the_unit(),
            asked,
            registering_the_unit()
        ]
        .concat()
    );
    assert!(os.lingers());
    assert_eq!(os.enabled(), ["floti.service"]);
    assert_eq!(std::fs::read(unit_file(&dirs)).unwrap(), moved.file_bytes());
    assert_eq!(
        std::fs::read_dir(unit_file(&dirs).parent().unwrap())
            .unwrap()
            .count(),
        1
    );
    assert_host_answers_with_the_key_setup_made(&dirs).await;
    os.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_where_loginctl_refuses_lingering_setup_registers_and_starts_nothing_and_fails_with_its_line_and_the_fix()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::server(&dirs, &agent).refusing_linger();
    // A unit from an earlier setup, which a refusal leaves as it was.
    let earlier = b"[Unit]\nDescription=an earlier floti host\n";
    std::fs::create_dir_all(unit_file(&dirs).parent().unwrap()).unwrap();
    std::fs::write(unit_file(&dirs), earlier).unwrap();

    let outcome = run_setup(
        &dirs,
        &os,
        &linux::user_unit(Path::new(UNIX_FLOTI)).unwrap(),
    )
    .await;

    let SetupOutcome::Failed(line) = &outcome else {
        panic!("setup did not fail: {outcome:?}");
    };
    assert_eq!(*line, linger_refused_line(LINGER_REFUSED, USER_NAME));
    assert!(line.contains(LINGER_REFUSED), "{line}");
    assert!(
        line.contains("Ask an administrator there to run sudo loginctl enable-linger me"),
        "{line}"
    );
    assert!(!line.contains('\n'), "{line}");
    assert_eq!(outcome.code(), 1);
    assert_eq!(outcome.printed(), None);
    // Nothing registered or started, and the earlier unit is as it was.
    assert_eq!(
        os.runs(),
        [turning_lingering_on(), vec!["id -un".to_owned()]].concat()
    );
    assert_per_user_only(&os.runs());
    assert!(os.enabled().is_empty());
    assert_eq!(os.starts(), 0);
    assert!(!os.lingers());
    assert_eq!(std::fs::read(unit_file(&dirs)).unwrap(), earlier);
}

#[tokio::test(flavor = "multi_thread")]
async fn s4_with_linger_a_linux_desktop_gets_lingering_on_as_a_server_does() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup_with(&dirs, &os, &definition, Linger::On).await;

    assert_eq!(outcome, SetupOutcome::KeepsRunning);
    // The flag decides: what the computer boots to is not asked.
    assert_eq!(
        os.runs(),
        [turning_lingering_on()[1..].to_vec(), registering_the_unit()].concat()
    );
    assert!(os.lingers());
    os.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s4_with_no_linger_a_linux_server_keeps_lingering_as_it_is_and_the_host_starts_at_each_sign_in()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::server(&dirs, &agent);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup_with(&dirs, &os, &definition, Linger::AsItIs).await;

    assert_eq!(outcome, SetupOutcome::Running);
    assert_eq!(outcome.printed(), Some(RUNNING_LINE));
    assert_eq!(os.runs(), registering_the_unit());
    assert!(!os.lingers());
    os.stop().await;
}

#[test]
fn floti_setup_takes_one_linger_flag_and_one_desktop_flag_in_any_order_and_nothing_else() {
    let options = |linger, desktop| Some(SetupOptions { linger, desktop });
    assert_eq!(parse(&[]), options(Linger::ByComputer, DesktopChoice::Ask));
    assert_eq!(
        parse(&["--linger"]),
        options(Linger::On, DesktopChoice::Ask)
    );
    assert_eq!(
        parse(&["--no-linger"]),
        options(Linger::AsItIs, DesktopChoice::Ask)
    );
    assert_eq!(
        parse(&["--desktop"]),
        options(Linger::ByComputer, DesktopChoice::Install)
    );
    assert_eq!(
        parse(&["--no-desktop", "--linger"]),
        options(Linger::On, DesktopChoice::Skip)
    );
    assert_eq!(
        parse(&["--no-linger", "--desktop"]),
        options(Linger::AsItIs, DesktopChoice::Install)
    );
    for refused in [
        &["--linger", "--no-linger"][..],
        &["--desktop", "--no-desktop"],
        &["--no-desktop", "--linger", "--desktop"],
        &["--desktop", "--desktop"],
        &["--sudo"],
    ] {
        assert_eq!(parse(refused), None, "{refused:?}");
    }
}

#[tokio::test]
async fn floti_setup_with_both_desktop_flags_is_a_usage_error_and_sets_nothing_up() {
    let dirs = TestDirs::new();
    let mut command = dirs.floti_command(env!("CARGO_BIN_EXE_floti"));
    command.args(["setup", "--desktop", "--no-desktop"]);
    let output = run_floti(command).await;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("floti setup [--linger | --no-linger] [--desktop | --no-desktop]"),
        "{stderr}"
    );
    assert!(output.stdout.is_empty());
    assert!(
        !dirs.data.join(HOST_KEY_FILE).exists(),
        "nothing was set up"
    );
}

// ---------------------------------------------------------------------------
// S5: with nobody signed in, registered and nothing started
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s5_on_macos_with_no_gui_domain_setup_leaves_the_agent_for_launchd_to_load_at_the_next_sign_in()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, false);
    let definition = macos::launch_agent(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::AtNextSignIn);
    assert_eq!(outcome.code(), AT_NEXT_SIGN_IN_EXIT);
    assert_eq!(outcome.printed(), Some(AT_NEXT_SIGN_IN_LINE));
    assert!(!AT_NEXT_SIGN_IN_LINE.contains('\n'));
    assert!(outcome.found_nobody_signed_in());
    assert!(plist_file(&dirs).is_file());
    assert_eq!(os.runs(), ["id -u", "launchctl print gui/501"]);
    assert_eq!(os.starts(), 0);
}

// ---------------------------------------------------------------------------
// S6: running setup again replaces its one entry, never adding a second
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s6_on_macos_setup_run_again_keeps_one_agent_reloading_it_only_when_it_changed() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    let definition = macos::launch_agent(Path::new(UNIX_FLOTI)).unwrap();
    assert_eq!(
        run_setup(&dirs, &os, &definition).await,
        SetupOutcome::Running
    );
    let before = os.runs().len();

    // The same floti again, as an update in place: the loaded agent and its
    // running host are left as they are.
    assert_eq!(
        run_setup(&dirs, &os, &definition).await,
        SetupOutcome::Running
    );
    let again: Vec<String> = os.runs()[before..].to_vec();
    assert!(
        !again.iter().any(|run| run.contains("bootout")),
        "{again:?}"
    );
    assert!(
        !again.iter().any(|run| run.contains("bootstrap")),
        "{again:?}"
    );

    // A floti somewhere else, while the host runs a session: the agent is
    // replaced, never added beside, and only once the running host has
    // handed its session to its keeper and exited; the host the new agent
    // starts takes it back.
    let endpoint = local_endpoint(&dirs.folders());
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: client.plain_backend(),
            cwd: dirs.folder("a project").to_string_lossy().into_owned(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    drop(client);
    let moved = macos::launch_agent(Path::new("/Users/me/bin/floti")).unwrap();
    let before = os.runs().len();
    assert_eq!(run_setup(&dirs, &os, &moved).await, SetupOutcome::Running);
    let runs = os.runs()[before..].to_vec();
    let bootout = runs.iter().position(|run| run.contains("bootout")).unwrap();
    let bootstrap = runs
        .iter()
        .position(|run| run.contains("bootstrap"))
        .unwrap();
    assert!(bootout < bootstrap, "{runs:?}");
    assert_eq!(
        os.booted_out().await,
        [(HostStopReason::Restart, false)],
        "the host handed over and had exited before launchd booted it out"
    );
    let loaded = os.state.lock().unwrap().loaded.clone();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded["dev.floti.host"], moved.file_bytes());
    let agents: Vec<OsString> = std::fs::read_dir(plist_file(&dirs).parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(agents, ["dev.floti.host.plist"]);

    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let listed: Vec<(u64, SessionStatus)> = client
        .request::<SessionList>(&())
        .await
        .unwrap()
        .iter()
        .map(|row| (row.id, row.status))
        .collect();
    assert_eq!(listed, [(session.id, SessionStatus::Running)]);
    drop(client);
    assert_eq!(stopped_by(&dirs, session.id), None);
    os.stop().await;
}

/// Who the host's store says stopped session `id`, if anybody did.
fn stopped_by(dirs: &TestDirs, id: u64) -> Option<String> {
    let db = rusqlite::Connection::open(dirs.data.join("floti.db")).expect("open floti.db");
    db.query_row(
        "SELECT stopped_by FROM sessions WHERE id = ?1",
        [i64::try_from(id).unwrap()],
        |row| row.get(0),
    )
    .expect("the session's row")
}

#[tokio::test(flavor = "multi_thread")]
async fn s6_on_linux_setup_run_again_keeps_one_enabled_unit() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    let first = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();
    assert_eq!(run_setup(&dirs, &os, &first).await, SetupOutcome::Running);
    let moved = linux::user_unit(Path::new("/home/me/bin/floti")).unwrap();
    assert_eq!(run_setup(&dirs, &os, &moved).await, SetupOutcome::Running);

    assert_eq!(
        os.state.lock().unwrap().enabled.iter().collect::<Vec<_>>(),
        ["floti.service"]
    );
    assert_eq!(std::fs::read(unit_file(&dirs)).unwrap(), moved.file_bytes());
    assert_eq!(
        std::fs::read_dir(unit_file(&dirs).parent().unwrap())
            .unwrap()
            .count(),
        1
    );
    os.stop().await;
}

// ---------------------------------------------------------------------------
// A failing registration says the OS's last line and starts nothing
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_registration_the_os_refuses_fails_with_its_last_line_unedited_and_starts_nothing() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true).failing(
        "systemctl --user enable",
        "Failed to enable unit: Access denied\n",
    );

    let outcome = run_setup(
        &dirs,
        &os,
        &linux::user_unit(Path::new(UNIX_FLOTI)).unwrap(),
    )
    .await;

    assert_eq!(
        outcome,
        SetupOutcome::Failed("Failed to enable unit: Access denied".to_owned())
    );
    assert_eq!(outcome.code(), 1);
    assert_eq!(outcome.printed(), None);
    assert_eq!(os.starts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn on_windows_a_leftover_task_task_scheduler_will_not_delete_is_a_warning_and_setup_still_succeeds()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true).failing(DELETE, "ERROR: Access is denied.\r\n");
    os.state
        .lock()
        .unwrap()
        .tasks
        .insert("Floti host".to_owned(), b"<Task/>".to_vec());

    let outcome = run_windows_setup(&dirs, &os).await;

    // A cleanup never fails an install: install-self, the installer and an
    // install over ssh go on.
    assert_eq!(
        outcome,
        SetupOutcome::StartsWhenNeeded(Some(
            "Warning: the logon task \"Floti host\" an earlier floti registered was not deleted (ERROR: Access is denied.); schtasks /Delete /TN \"Floti host\" /F deletes it."
                .to_owned()
        ))
    );
    assert_eq!(outcome.code(), 0);
    assert!(outcome.offers_desktop());
    assert_eq!(os.starts(), 0);
}

// ---------------------------------------------------------------------------
// WSL: a distro with no systemd starts the host when a client connects
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s9_in_a_wsl_distro_with_no_systemd_setup_registers_nothing_and_says_the_host_starts_when_a_client_connects()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true).in_wsl(false);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::StartsOnConnect);
    assert_eq!(outcome.code(), 0);
    assert_eq!(outcome.printed(), Some(START_ON_CONNECT_LINE));
    assert_eq!(os.runs(), ["systemctl --user show-environment"]);
    assert!(!unit_file(&dirs).exists(), "no unit is written");
    assert!(os.enabled().is_empty());
    assert_eq!(os.starts(), 0, "setup starts no host");
    assert!(dirs.data.join(START_ON_CONNECT_FILE).is_file());
    // The key is made, so a client can learn it before the host first runs.
    assert!(host_public_key(&dirs.data).unwrap().is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_wsl_distro_whose_systemd_user_manager_answers_setup_registers_the_unit_and_forgets_starting_on_connect()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    std::fs::create_dir_all(&dirs.data).unwrap();
    std::fs::write(dirs.data.join(START_ON_CONNECT_FILE), "").unwrap();
    let os = FakeOs::new(&dirs, &agent, true).in_wsl(true);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();

    let outcome = run_setup(&dirs, &os, &definition).await;

    assert_eq!(outcome, SetupOutcome::Running);
    assert_eq!(os.runs()[0], "systemctl --user show-environment");
    assert!(os.enabled().contains(&"floti.service".to_owned()));
    assert!(!dirs.data.join(START_ON_CONNECT_FILE).exists());
    assert_host_answers_with_the_key_setup_made(&dirs).await;
    os.stop().await;
}

// ---------------------------------------------------------------------------
// `floti doctor` looks at the entry setup registers, with setup's own code,
// and changes nothing to look
// ---------------------------------------------------------------------------

/// The commands that only look, which doctor may run.
fn only_looks(run: &str) -> bool {
    run.starts_with("systemctl --user is-enabled ") || run == "systemctl --user show-environment"
}

#[tokio::test(flavor = "multi_thread")]
async fn on_windows_doctor_finds_no_sign_in_entry_missing_before_setup_or_after() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true);
    assert_eq!(
        sign_in_finding(&os, &when_needed(), &dirs.home, &dirs.data),
        None
    );
    assert!(os.runs().is_empty(), "{:?}", os.runs());
    assert_eq!(
        run_windows_setup(&dirs, &os).await,
        SetupOutcome::StartsWhenNeeded(None)
    );
    assert_eq!(
        sign_in_finding(&os, &when_needed(), &dirs.home, &dirs.data),
        None
    );
    assert_eq!(os.runs(), [QUERY], "doctor looked at nothing");
}

#[tokio::test(flavor = "multi_thread")]
async fn doctor_finds_no_entry_before_setup_and_the_entry_setup_registered_after_on_macos_and_linux()
 {
    for definition in [
        macos::launch_agent(Path::new(UNIX_FLOTI)).unwrap(),
        linux::user_unit(Path::new(UNIX_FLOTI)).unwrap(),
    ] {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let os = FakeOs::new(&dirs, &agent, true);

        let before = start_at_sign_in(&os, &definition, &dirs.home, &dirs.data);
        assert!(
            matches!(&before, Finding::Problem { fix, .. } if fix == SETUP_FIX),
            "{:?}: {before:?}",
            definition.kind
        );
        assert!(
            os.runs().iter().all(|run| only_looks(run)),
            "{:?}",
            os.runs()
        );

        assert_eq!(
            run_setup(&dirs, &os, &definition).await,
            SetupOutcome::Running
        );
        let registered = os.runs().len();
        let started = os.starts();
        assert_eq!(
            start_at_sign_in(&os, &definition, &dirs.home, &dirs.data),
            Finding::Fine,
            "{:?}",
            definition.kind
        );
        assert!(
            os.runs()[registered..].iter().all(|run| only_looks(run)),
            "{:?}",
            os.runs()
        );
        assert_eq!(os.starts(), started, "looking started nothing");
        os.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn doctor_finds_the_start_on_connect_record_setup_made_in_wsl_without_systemd() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let os = FakeOs::new(&dirs, &agent, true).in_wsl(false);
    let definition = linux::user_unit(Path::new(UNIX_FLOTI)).unwrap();
    assert!(start_at_sign_in(&os, &definition, &dirs.home, &dirs.data).is_problem());
    assert_eq!(
        run_setup(&dirs, &os, &definition).await,
        SetupOutcome::StartsOnConnect
    );
    assert_eq!(
        start_at_sign_in(&os, &definition, &dirs.home, &dirs.data),
        Finding::Fine
    );
    assert!(
        os.runs().iter().all(|run| only_looks(run)),
        "{:?}",
        os.runs()
    );
}

// ---------------------------------------------------------------------------
// Setup checks every agent, Claude Code among them, found and asked each
// backend's own way, with the fake CLI in place of claude
// ---------------------------------------------------------------------------

/// The fake Claude Code CLI, which reports the version a `fake-version` file
/// in its config folder names.
fn fake_claude() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fake-agents")
        .join("claude-code.mjs")
}

/// The test's user with the fake CLI installed as `claude` in their
/// `~/.local/bin`, where the backend looks before `PATH`, reporting
/// `version`, and signed in with a key.
fn user_with_claude(dirs: &TestDirs, version: &str) -> UserEnv {
    let bin = dirs.home.join(".local").join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    NativeLauncher.write_wrapper_script(
        &bin,
        "claude",
        floti_host::testkit::node(),
        &[&fake_claude()],
    );
    let config = dirs.root().join("claude config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("fake-version"), version).unwrap();
    assert_eq!(
        std::fs::read_to_string(config.join("fake-version")).unwrap(),
        version
    );
    let mut env = user(dirs);
    env.vars
        .insert("CLAUDE_CONFIG_DIR".into(), config.into_os_string());
    env.vars
        .insert("ANTHROPIC_API_KEY".into(), "set for the test".into());
    env
}

/// What setup says of the agent `name` names, of all it says.
fn sentences_of(env: &UserEnv, name: &str) -> Vec<String> {
    agent_sentences(env)
        .into_iter()
        .filter(|sentence| sentence.starts_with(name))
        .collect()
}

#[test]
fn setup_lists_claude_code_inside_the_tested_range_and_says_nothing_more_of_it() {
    let dirs = TestDirs::new();
    assert_eq!(
        sentences_of(&user_with_claude(&dirs, "2.1.300"), "Claude Code"),
        ["Claude Code 2.1.300 is installed and signed in."]
    );
}

#[test]
fn setup_says_in_one_sentence_what_to_run_for_claude_code_outside_the_tested_range() {
    let dirs = TestDirs::new();
    assert_eq!(
        sentences_of(&user_with_claude(&dirs, "2.0.9"), "Claude Code"),
        [
            "Claude Code 2.0.9 is installed and signed in.",
            "Claude Code 2.0.9 is older than Floti was tested with 2.1.277 up to but not including 2.2.0; to fix it, run: claude update"
        ]
    );
    let dirs = TestDirs::new();
    let [_listed, newer] = <[String; 2]>::try_from(sentences_of(
        &user_with_claude(&dirs, "2.3.1"),
        "Claude Code",
    ))
    .expect("its line, then one sentence");
    assert!(
        newer.starts_with("Claude Code 2.3.1 is newer than Floti was tested with")
            && newer.ends_with("; to fix it, run: claude install 2.1.277 --force")
            && !newer.contains('\n'),
        "{newer}"
    );
}

/// The test's user with the fake Codex installed as npm installs it, in a
/// folder on their `PATH`, with its own `CODEX_HOME`, beside the fake
/// Claude Code, so setup asks no real agent.
fn user_with_codex(dirs: &TestDirs) -> (UserEnv, FakeCodex) {
    let codex = FakeCodex::install(dirs);
    let mut env = user_with_claude(dirs, "2.1.300");
    env.vars
        .insert("PATH".into(), codex.bin_folder().as_os_str().to_owned());
    env.vars
        .insert("CODEX_HOME".into(), codex.home().as_os_str().to_owned());
    (env, codex)
}

#[test]
fn setup_lists_codex_with_its_version_and_that_codex_login_status_says_it_is_signed_in() {
    let dirs = TestDirs::new();
    let (env, _codex) = user_with_codex(&dirs);
    assert_eq!(
        sentences_of(&env, "Codex"),
        ["Codex 0.174.0 is installed and signed in."]
    );
}

#[test]
fn setup_says_what_to_run_for_codex_signed_out_and_outside_the_tested_range() {
    let dirs = TestDirs::new();
    let (env, codex) = user_with_codex(&dirs);
    codex.sign_out();
    codex.report_version("0.181.2");
    assert_eq!(
        sentences_of(&env, "Codex"),
        [
            "Codex 0.181.2 is installed.",
            "Codex 0.181.2 is newer than Floti was tested with 0.174.0 up to but not including 0.181.0; it still launches; to fix it, run: npm install -g @openai/codex@0.174.0",
            "Codex is not signed in; to fix it, run: codex login",
        ]
    );
}

/// Pi, installed as npm installs it on the user's `PATH`, with a folder of the
/// test's own, beside the fake Claude Code.
#[test]
fn setup_lists_pi_with_its_version_and_says_what_it_can_tell_of_its_sign_in() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs);
    let mut env = user_with_claude(&dirs, "2.1.300");
    let folder = pi.program().parent().unwrap();
    env.vars
        .insert("PATH".into(), folder.as_os_str().to_owned());
    env.vars.insert(
        "FLOTI_PI_AGENT_DIR".into(),
        pi.agent_dir().as_os_str().to_owned(),
    );
    assert_eq!(
        sentences_of(&env, "Pi"),
        ["Pi 1.12.0 is installed and signed in."]
    );

    pi.sign_out();
    pi.report_version("1.14.0");
    let said = agent_sentences(&env);
    let of_pi: Vec<&String> = said.iter().filter(|line| line.contains("Pi ")).collect();
    let [listed, version, sign_in] = of_pi.as_slice() else {
        panic!("{said:?}");
    };
    assert_eq!(*listed, "Pi 1.14.0 is installed.");
    assert!(version.starts_with("Pi 1.14.0 is newer than Floti was tested with 1.11.0"));
    assert_eq!(
        *sign_in,
        "Could not tell whether Pi is signed in: Pi has no provider set up. Run pi in a terminal, then /login."
    );
}

/// Codex, Antigravity, Pi and OpenCode are agents the user may add beside Claude Code:
/// one that is not installed is said to be, as a line that is no problem.
#[test]
fn setup_says_each_other_agent_is_not_installed_as_no_problem_beside_claude_code() {
    let dirs = TestDirs::new();
    assert_eq!(
        agent_sentences(&user_with_claude(&dirs, "2.1.300")),
        [
            "Claude Code 2.1.300 is installed and signed in.",
            "Codex is not installed.",
            "Antigravity is not installed.",
            "Pi is not installed.",
            "OpenCode is not installed.",
        ]
    );
}

// ---------------------------------------------------------------------------
// The desktop app: asked about after the host, installed by floti add desktop
// ---------------------------------------------------------------------------

/// This OS's installs, looking only in the folder the user's
/// [`DESKTOP_DIR_VAR`] names, except that installing records the release
/// file it was given and runs nothing, and no floti is carried.
#[derive(Default)]
struct RecordedInstalls {
    installed: Mutex<Vec<Vec<u8>>>,
}

impl RecordedInstalls {
    fn installed(&self) -> Vec<Vec<u8>> {
        self.installed.lock().unwrap().clone()
    }
}

impl Installs for RecordedInstalls {
    fn bundles(&self, desktop: &Desktop, running: &Path) -> bool {
        NativeInstalls.bundles(desktop, running)
    }

    fn desktop(&self, env: &UserEnv) -> Option<Desktop> {
        NativeInstalls.desktop(env)
    }

    fn desktop_target(&self, env: &UserEnv) -> Option<Desktop> {
        NativeInstalls.desktop_target(env)
    }

    fn desktop_version(&self, desktop: &Desktop) -> Option<String> {
        NativeInstalls.desktop_version(desktop)
    }

    fn carried_floti(&self, _desktop: &Desktop) -> Option<PathBuf> {
        None
    }

    fn is_desktop_process(&self, _desktop: &Desktop, _row: &ProcessRow) -> bool {
        false
    }

    fn install_desktop(&self, _target: &Desktop, release: &Path) -> floti_host::Result<()> {
        let bytes = std::fs::read(release).expect("read the release file");
        self.installed.lock().unwrap().push(bytes);
        Ok(())
    }

    fn opener(&self, desktop: &Desktop) -> (PathBuf, Vec<String>) {
        NativeInstalls.opener(desktop)
    }
}

/// A user whose Applications folder is empty and in the test's tree, and a
/// server with floti's own release on it: its desktop file, and the signed
/// list of that file's SHA-256.
struct DesktopWorld {
    _server: Server,
    apps: PathBuf,
    desktop_file: String,
    desktop: Vec<u8>,
    installs: RecordedInstalls,
    dirs: TestDirs,
}

impl DesktopWorld {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let apps = dirs.folder("apps dir");
        let server = Server::start();
        let signer = Signer::new();
        let (desktop_file, desktop) = NativeInstalls.fake_release(
            &dirs.folder("release work"),
            FLOTI_VERSION,
            Path::new(env!("CARGO_BIN_EXE_floti-fake-program")),
        );
        let list_file = format!("Floti-{FLOTI_VERSION}-desktop-SHA256SUMS");
        let list = format!(
            "{}  {desktop_file}\n",
            floti_host::sha256::hex_digest(&desktop)
        );
        for (file, bytes) in [(&list_file, list.as_bytes()), (&desktop_file, &desktop[..])] {
            let path = format!("/download/v{FLOTI_VERSION}/{file}");
            let comment = format!("floti {FLOTI_VERSION} {file}");
            server.serve(
                &format!("{path}.minisig"),
                Served::Body(signer.sign(bytes, &comment)),
            );
            server.serve(&path, Served::Body(bytes.to_vec()));
        }
        let marker = serde_json::json!({
            "releases": server.url("/download/"),
            "key": signer.public_text(),
        });
        std::fs::write(dirs.data.join(TEST_UPDATE_MARKER), marker.to_string())
            .expect("write the test's update marker");
        Self {
            _server: server,
            apps,
            desktop_file,
            desktop,
            installs: RecordedInstalls::default(),
            dirs,
        }
    }

    /// The user setup runs as, with a display (`present`) or not (`none`).
    fn user(&self, display: &str) -> UserEnv {
        let mut env = user(&self.dirs);
        env.vars
            .insert(DESKTOP_DIR_VAR.into(), self.apps.clone().into_os_string());
        env.vars.insert(DISPLAY_TEST_VAR.into(), display.into());
        env
    }

    /// Setup's desktop step as `choice` says, with standard input a terminal
    /// or not and `typed` on it, and a display or not: how it ended, and
    /// what it said on standard output and standard error.
    fn step(
        &self,
        choice: DesktopChoice,
        terminal: bool,
        typed: &str,
        display: &str,
    ) -> (DesktopOutcome, String, String) {
        let env = self.user(display);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut add = |out: &mut dyn io::Write| {
            add::add_desktop(env.clone(), self.dirs.data.clone(), &self.installs, out)
        };
        let outcome = DesktopStep {
            choice,
            installs: &self.installs,
            env: &env,
            signed_in: true,
            terminal,
            input: &mut io::Cursor::new(typed),
            out: &mut out,
            err: &mut err,
            add: &mut add,
        }
        .run();
        (
            outcome,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }
}

#[test]
fn with_a_terminal_and_a_display_setup_asks_once_and_enter_installs_this_release_s_app_through_floti_add_desktop()
 {
    let world = DesktopWorld::new();
    let (outcome, out, err) = world.step(DesktopChoice::Ask, true, "\n", "present");
    assert_eq!(outcome, DesktopOutcome::Installed, "{out}\n{err}");
    assert_eq!(world.installs.installed(), vec![world.desktop.clone()]);
    assert!(out.starts_with(&question("the Floti desktop app")), "{out}");
    assert_eq!(out.matches("[Y/n]").count(), 1, "{out}");
    assert!(
        out.contains(&format!("Downloading {}.", world.desktop_file)),
        "{out}"
    );
    assert!(out.contains(" is installed at "), "{out}");
    assert_eq!(err, "");
    assert!(
        !world.dirs.data.join(add::STAGING_FOLDER).exists(),
        "the download is removed once installed"
    );
}

#[test]
fn no_a_missing_terminal_and_a_missing_display_install_nothing() {
    let world = DesktopWorld::new();
    let (outcome, out, _) = world.step(DesktopChoice::Ask, true, "n\n", "present");
    assert_eq!(outcome, DesktopOutcome::Declined);
    assert_eq!(
        out,
        format!(
            "{}The Floti desktop app was not installed; floti add desktop installs it.\n",
            question("the Floti desktop app")
        )
    );

    let (outcome, out, err) = world.step(DesktopChoice::Ask, false, "y\n", "present");
    assert_eq!(outcome, DesktopOutcome::NoTerminal);
    assert_eq!(
        out,
        "To install the Floti desktop app as well, run floti add desktop.\n"
    );
    assert_eq!(err, "");

    let (outcome, out, err) = world.step(DesktopChoice::Ask, true, "y\n", "none");
    assert_eq!(outcome, DesktopOutcome::NotOffered);
    assert_eq!((out.as_str(), err.as_str()), ("", ""));
    assert_eq!(world.installs.installed(), Vec::<Vec<u8>>::new());
}

#[test]
fn desktop_installs_without_asking_and_is_refused_with_no_display_as_floti_add_desktop_refuses() {
    let world = DesktopWorld::new();
    let (outcome, out, err) = world.step(DesktopChoice::Install, false, "", "none");
    assert_eq!(
        outcome,
        DesktopOutcome::Failed(
            "This test's session has no display, so Floti is not installed here.".into()
        )
    );
    assert_eq!(
        err,
        "floti add desktop: This test's session has no display, so Floti is not installed here. The Floti host is set up all the same.\n"
    );
    assert_eq!(out, "");
    assert_eq!(world.installs.installed(), Vec::<Vec<u8>>::new());

    let (outcome, out, err) = world.step(DesktopChoice::Install, false, "", "present");
    assert_eq!(outcome, DesktopOutcome::Installed, "{out}\n{err}");
    assert!(!out.contains("[Y/n]"), "{out}");
    assert_eq!(world.installs.installed(), vec![world.desktop.clone()]);
}

#[test]
fn an_installed_app_is_said_in_floti_add_desktop_s_one_line_and_never_asked_about() {
    let world = DesktopWorld::new();
    NativeInstalls.fake_install(&world.apps, "1.0.0");
    for choice in [DesktopChoice::Ask, DesktopChoice::Install] {
        let (outcome, out, err) = world.step(choice, true, "n\n", "present");
        assert_eq!(outcome, DesktopOutcome::AlreadyInstalled, "{out}\n{err}");
        assert_eq!(out.lines().count(), 1, "{out}");
        assert!(out.starts_with("Floti"), "{out}");
        assert!(
            out.contains(&format!("is already installed at {}", world.apps.display())),
            "{out}"
        );
        assert!(!out.contains("[Y/n]"), "{out}");
    }
    assert_eq!(world.installs.installed(), Vec::<Vec<u8>>::new());
}

#[test]
fn install_self_runs_setup_with_no_desktop_and_only_a_set_up_host_goes_on_to_the_desktop() {
    assert_eq!(SETUP_ARGS[0], "setup");
    assert_eq!(
        parse(&SETUP_ARGS[1..]).map(|options| options.desktop),
        Some(DesktopChoice::Skip)
    );
    for outcome in [
        SetupOutcome::Running,
        SetupOutcome::KeepsRunning,
        SetupOutcome::AtNextSignIn,
        SetupOutcome::StartsOnConnect,
        SetupOutcome::StartsWhenNeeded(None),
    ] {
        assert!(outcome.offers_desktop(), "{outcome:?}");
        // Only a host waiting for the next sign-in means nobody is here.
        assert_eq!(
            outcome.found_nobody_signed_in(),
            outcome == SetupOutcome::AtNextSignIn,
            "{outcome:?}"
        );
    }
    assert!(!SetupOutcome::Failed("schtasks: Access is denied.".into()).offers_desktop());
}
