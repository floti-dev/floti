//! A host for the phone core to reach the way a phone does: an isolated host
//! running the fake Claude Code, and in front of it an SSH server on loopback that
//! runs the `floti` built here. The machine's own SSH server, `~/.ssh` and
//! the installed Floti are never used.
//!
//! `floti` belongs to `floti-host`, so a targeted run builds it first:
//! `cargo build -p floti-host --bin floti`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use floti_host::agent::AgentBackend;
use floti_host::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use floti_host::platform::process_tree::Native as NativeTree;
use floti_host::push::PUSH_PHONES_FILE;
use floti_host::server::{HostConfig, HostRun, local_endpoint};
use floti_host::testkit::{RunningHost, TestClient, TestDirs, node, path_without_agents};
use floti_mobile_core::floti::SYSTEM_LINE;
use floti_protocol::Message;
use floti_protocol::channel::{EventChannel, from_payload, to_payload};
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::phones::{
    AddedPhone, PhonesChanged, PhonesCode, PhonesRemove, RemovePhone,
};
use floti_protocol::channels::plugins::{
    PluginAddRequest, PluginRemoveRequest, PluginsAdd, PluginsRemove,
};
use floti_protocol::channels::route::RouteNewAddress;
use floti_protocol::channels::sessions::{
    EnqueueMessageRequest, PtermClose, PtermCloseRequest, PtermOpen, PtermOpenRequest,
    PtermStreamOpen, SessionEnqueue, SessionList, SessionStart, StartSessionRequest,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{self, Auth, Msg, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::process::ChildStdin;
use tokio::sync::watch;
use tokio::task::JoinSet;

/// The file in the world's folder holding the keys its SSH server accepts,
/// one `authorized_keys` line each, read at every login.
const AUTHORIZED_KEYS: &str = "authorized keys";

/// The password of whoever signs in to its SSH server.
pub const PASSWORD: &str = "correct horse 7$";

/// An isolated host behind an SSH server.
pub struct World {
    ssh: SshServer,
    /// `None` once it was stopped.
    host: Option<RunningHost>,
    dirs: TestDirs,
}

impl World {
    /// A host over folders of its own, with the SSH server on loopback at
    /// `port`, or at a free one for 0.
    pub async fn start(port: u16) -> Self {
        let dirs = TestDirs::new();
        let root = dirs.root();
        let floti = built("floti");
        let host = running_host(&dirs);
        let command = {
            let env = dirs.floti_command(&floti);
            Arc::new(move |args: &[&str]| copy_of(&env, args))
        };
        let shell = {
            let dirs = isolated_env(&dirs);
            let program_data = program_data(root);
            Arc::new(move |line: &str| in_shell(line, &dirs, &program_data))
        };
        let keys = vec![
            root.join(AUTHORIZED_KEYS),
            user_keys(&dirs.home),
            administrators_keys(&program_data(root)),
        ];
        let ssh = SshServer::start(port, keys, command, shell).await;
        Self {
            ssh,
            host: Some(host),
            dirs,
        }
    }

    /// Has the host's address lead to its SSH server, and with `relay` be
    /// reached through it from now on.
    pub async fn be_reached(&self, relay: Option<&str>) {
        self.client()
            .await
            .request::<WriteSettings>(&HostSettingsPatch {
                reach_ssh_port: Some(self.ssh.port()),
                reach_anywhere: relay.map(|_| true),
                reach_relay: relay.map(str::to_owned),
                ..HostSettingsPatch::default()
            })
            .await
            .expect("change the settings");
    }

    /// Has the host send what is for a phone's notifications to `relay`.
    #[allow(dead_code, reason = "the proof host uses it")]
    pub async fn push_through(&self, relay: &str) {
        self.client()
            .await
            .request::<WriteSettings>(&HostSettingsPatch {
                push_relay: Some(relay.to_owned()),
                ..HostSettingsPatch::default()
            })
            .await
            .expect("change the settings");
    }

    pub fn ssh(&self) -> &SshServer {
        &self.ssh
    }

    /// Where the SSH server reads the keys it accepts.
    pub fn authorized_keys(&self) -> PathBuf {
        self.dirs.root().join(AUTHORIZED_KEYS)
    }

    /// The folder of the user who signs in, and the computer's `ProgramData`.
    pub fn key_folders(&self) -> [PathBuf; 2] {
        [self.dirs.home.clone(), program_data(self.dirs.root())]
    }

    /// The folder of a plugin with `manifest` and `files`, for a host to add.
    pub fn plugin_folder(&self, manifest: &Value, files: &[(&str, &[u8])]) -> PathBuf {
        let name = manifest["id"].as_str().expect("a plugin's id");
        let folder = self.dirs.plugin_folder(name, &manifest.to_string(), &[]);
        for (path, content) in files {
            let path = folder.join(path);
            std::fs::create_dir_all(path.parent().expect("a file's folder"))
                .expect("create a plugin's folder");
            std::fs::write(path, content).expect("write a plugin's file");
        }
        folder
    }

    /// Has the host run the plugin in `folder`.
    #[allow(dead_code, reason = "the proof host uses it")]
    pub async fn add_plugin(&self, folder: &Path) {
        let added = self
            .client()
            .await
            .request::<PluginsAdd>(&PluginAddRequest {
                path: folder.to_string_lossy().into_owned(),
            })
            .await
            .expect("add a plugin");
        assert!(added.error.is_none(), "{:?}", added.error);
    }

    /// Has the host run the plugin in `folder` no more.
    #[allow(dead_code, reason = "the proof host uses it")]
    pub async fn remove_plugin(&self, folder: &Path) {
        self.client()
            .await
            .request::<PluginsRemove>(&PluginRemoveRequest {
                path: folder.to_string_lossy().into_owned(),
                delete_secrets: Vec::new(),
            })
            .await
            .expect("remove a plugin");
    }

    /// Starts a session of the fake Claude Code in a folder named `folder`.
    pub async fn start_session(&self, folder: &str) -> SessionRecord {
        self.start_named(folder, None).await
    }

    /// [`World::start_session`], called `name`.
    pub async fn start_named(&self, folder: &str, name: Option<&str>) -> SessionRecord {
        self.client()
            .await
            .request::<SessionStart>(&StartSessionRequest {
                name: name.map(str::to_owned),
                cwd: self.dirs.folder(folder).to_string_lossy().into_owned(),
                cols: 80,
                rows: 24,
                ..StartSessionRequest::default()
            })
            .await
            .expect("start a session")
    }

    /// [`World::start_session`], with `prompt` said to it.
    pub async fn start_conversation(&self, folder: &str, prompt: &str) -> SessionRecord {
        let session = self.start_session(folder).await;
        self.say(&session, prompt).await;
        session
    }

    /// Says `text` to `session`: the fake answers what is typed, and not a
    /// prompt it starts with.
    pub async fn say(&self, session: &SessionRecord, text: &str) {
        self.say_to(session.id, text).await;
    }

    /// [`World::say`], to the session with this number.
    pub async fn say_to(&self, session: u64, text: &str) {
        self.client()
            .await
            .request::<SessionEnqueue>(&EnqueueMessageRequest {
                host_session_id: session,
                text: text.to_owned(),
                pictures: Vec::new(),
                once: None,
            })
            .await
            .expect("queue a message");
    }

    /// Presses `keys` in the terminal of the session with this number.
    #[allow(dead_code, reason = "the proof host has it")]
    pub async fn press(&self, session: u64, keys: &str) {
        let mut client = self.client().await;
        client.attach(1, session).await;
        client.type_into(1, keys.as_bytes()).await;
        // The host has read them once it answers what was asked after them.
        client.request::<SessionList>(&()).await.expect("list");
    }

    /// Opens a plain terminal in the folder named `folder`, as a person at the
    /// computer would, types `line` into it and answers its number.
    #[allow(dead_code, reason = "the proof host has it")]
    pub async fn open_terminal(&self, folder: &str, line: &str) -> u64 {
        let mut client = self.client().await;
        let opened = client
            .request::<PtermOpen>(&PtermOpenRequest {
                path: self.dirs.folder(folder).to_string_lossy().into_owned(),
                cols: 100,
                rows: 30,
                shell: None,
                separate: true,
            })
            .await
            .expect("open a terminal");
        let stream = PtermStreamOpen {
            id: opened.id,
            watch: false,
            follow: None,
        };
        let params = to_payload(&stream).expect("encode stream params");
        client.open_on(1, "pterm:data", params).await;
        client.type_into(1, format!("{line}\r").as_bytes()).await;
        client.request::<SessionList>(&()).await.expect("list");
        opened.id
    }

    /// Closes the plain terminal with this number.
    #[allow(dead_code, reason = "the proof host has it")]
    pub async fn close_terminal(&self, id: u64) {
        let mut client = self.client().await;
        let closed = client
            .request::<PtermClose>(&PtermCloseRequest { id })
            .await;
        closed.expect("close the terminal");
    }

    /// The host's sessions, as it lists them to any client.
    #[allow(dead_code, reason = "the proof host has no use for it")]
    pub async fn list(&self) -> Vec<SessionRecord> {
        let mut client = self.client().await;
        client.request::<SessionList>(&()).await.expect("list")
    }

    /// Whether a device has said that Floti is used on it, by what the host
    /// keeps.
    #[allow(dead_code, reason = "the proof host has no use for it")]
    pub fn was_used(&self) -> bool {
        let kept = std::fs::read(self.dirs.data.join(PUSH_PHONES_FILE)).unwrap_or_default();
        let kept: Value = serde_json::from_slice(&kept).unwrap_or_default();
        kept["lastUsed"].is_string()
    }

    async fn client(&self) -> TestClient {
        TestClient::connect(&local_endpoint(&self.dirs.folders()), &["terminal"]).await
    }

    /// Stops the host and leaves its SSH server serving.
    pub async fn stop_host(&mut self) {
        if let Some(host) = self.host.take() {
            host.stop(HostStopReason::Stop).await;
        }
    }

    /// Starts the host again, over the same folders.
    #[allow(dead_code, reason = "the proof host uses it")]
    pub fn start_host(&mut self) {
        let dirs = &self.dirs;
        self.host.get_or_insert_with(|| running_host(dirs));
    }

    /// Gives the host another address to be reached by from anywhere.
    #[allow(dead_code, reason = "the proof host uses it")]
    pub async fn new_address(&self) {
        let mut client = self.client().await;
        let made = client.request::<RouteNewAddress>(&()).await;
        made.expect("make a new address");
    }

    /// A code that adds one phone, as text, and the client that asked for it:
    /// it works only while that is connected.
    pub async fn phone_code(&self) -> (TestClient, String) {
        let mut client = self.client().await;
        let shown = client.request::<PhonesCode>(&()).await;
        let text = shown.expect("make a code").text;
        (client, text)
    }

    /// The device keys of the phones on the host's list, as it names them.
    #[allow(dead_code, reason = "the proof host uses it")]
    pub async fn phones(&self) -> Vec<String> {
        let mut client = self.client().await;
        let Message::Snapshot(list) = client.subscribe_on(1, PhonesChanged::NAME).await else {
            panic!("the list of phones starts with its state");
        };
        let phones: Vec<AddedPhone> = from_payload(&list.state).expect("the list of phones");
        phones.into_iter().map(|phone| phone.id).collect()
    }

    /// Takes the phone with the device key `id` off the host's list.
    pub async fn remove_phone(&self, id: &str) {
        let mut client = self.client().await;
        let removed = client
            .request::<PhonesRemove>(&RemovePhone { id: id.to_owned() })
            .await;
        removed.expect("remove the phone");
    }

    pub async fn stop(mut self) {
        self.stop_host().await;
        self.ssh.stop().await;
        drop(self.dirs);
    }
}

fn running_host(dirs: &TestDirs) -> RunningHost {
    RunningHost::start(HostConfig {
        run: HostRun {
            node: Some(node().to_path_buf()),
            ..HostRun::default()
        },
        folders: dirs.folders(),
        endpoint: local_endpoint(&dirs.folders()),
        backends: vec![Arc::new(claude_code(dirs)) as Arc<dyn AgentBackend>],
        inherited_env: isolated_env(dirs),
    })
}

/// Claude Code as the host runs it, on the fake `claude` with a config folder
/// under `dirs`.
fn claude_code(dirs: &TestDirs) -> ClaudeCodeBackend {
    let fake = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test/fake-agents/claude-code.mjs")
        .canonicalize()
        .expect("the fake claude");
    let settings = ClaudeCodeSettings {
        search_first: Vec::new(),
        program: node().into(),
        leading_args: vec![plain(fake).into_os_string()],
        config_dir: dirs.folder("claude config"),
        pass_config_dir: true,
        sign_in_var: Some("ANTHROPIC_API_KEY"),
    };
    ClaudeCodeBackend::new(settings, Arc::new(NativeTree))
}

/// `path` without Windows' `\\?\` prefix, which Node does not take.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

/// This process's environment with `dirs`' home in place of the user's, and
/// no agent to be found.
pub fn isolated_env(dirs: &TestDirs) -> Vec<(OsString, OsString)> {
    let own = [
        ("PATH", path_without_agents()),
        ("HOME", dirs.home.clone().into_os_string()),
        ("USERPROFILE", dirs.home.clone().into_os_string()),
        ("LOCALAPPDATA", dirs.local_app_data().into_os_string()),
    ];
    std::env::vars_os()
        .filter(|(name, _)| {
            let name = name.to_string_lossy();
            !own.iter().any(|(own, _)| name.eq_ignore_ascii_case(own))
        })
        .chain(own.clone().map(|(name, value)| (name.into(), value)))
        .collect()
}

/// The folder standing in for Windows' `ProgramData` under `root`.
fn program_data(root: &Path) -> PathBuf {
    root.join("program data")
}

/// The keys of the user whose folder is `home`.
pub fn user_keys(home: &Path) -> PathBuf {
    home.join(".ssh").join("authorized_keys")
}

/// The keys of Windows' administrators.
pub fn administrators_keys(program_data: &Path) -> PathBuf {
    program_data
        .join("ssh")
        .join("administrators_authorized_keys")
}

/// `line` in the shell an SSH login runs it in on this OS, with `env` and
/// `program_data` in place of the computer's own.
pub fn in_shell(
    line: &str,
    env: &[(OsString, OsString)],
    program_data: &Path,
) -> tokio::process::Command {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/c")
    } else {
        ("sh", "-c")
    };
    let mut command = tokio::process::Command::new(shell);
    command
        .args([flag, line])
        .env_clear()
        .envs(env.iter().cloned())
        .env("ProgramData", program_data)
        .kill_on_drop(true);
    command
}

/// The program `name` of `floti-host`, built in this build's own folder: that
/// folder for a test or an example is one below it.
fn built(name: &str) -> PathBuf {
    let exe = std::env::current_exe().expect("this program's path");
    let folder = exe.ancestors().nth(2).expect("the build's folder");
    let program = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert!(
        program.is_file(),
        "{name} is not built: run `cargo build -p floti-host --bin floti`"
    );
    program
}

/// `command`'s program and environment again, with `args`: a `Command` does
/// not clone.
fn copy_of(command: &std::process::Command, args: &[&str]) -> tokio::process::Command {
    let mut copy = std::process::Command::new(command.get_program());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => copy.env(name, value),
            None => copy.env_remove(name),
        };
    }
    copy.args(args);
    copy.into()
}

type FlotiCommand = Arc<dyn Fn(&[&str]) -> tokio::process::Command + Send + Sync>;
type ShellCommand = Arc<dyn Fn(&str) -> tokio::process::Command + Send + Sync>;

/// How somebody without a key it knows signs in to the SSH server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// Nobody does.
    KeysOnly,
    /// With [`PASSWORD`], which is `enough`, or a second factor comes after.
    Password { enough: bool },
    /// By answering these prompts, round after round. Each is what it says
    /// and whether what is typed may be seen. A hidden one wants
    /// [`PASSWORD`].
    Asks(&'static [&'static [(&'static str, bool)]]),
}

impl SignIn {
    fn methods(self) -> MethodSet {
        let other = match self {
            Self::KeysOnly => return MethodSet::from(&[MethodKind::PublicKey][..]),
            Self::Password { .. } => MethodKind::Password,
            Self::Asks(_) => MethodKind::KeyboardInteractive,
        };
        MethodSet::from(&[MethodKind::PublicKey, other][..])
    }

    fn refuses(self, partial_success: bool) -> Auth {
        Auth::Reject {
            proceed_with_methods: Some(self.methods()),
            partial_success,
        }
    }

    /// What it answers once `round` rounds were answered well.
    fn asks(self, round: usize) -> Auth {
        let Self::Asks(rounds) = self else {
            return self.refuses(false);
        };
        let Some(prompts) = rounds.get(round) else {
            return Auth::Accept;
        };
        Auth::Partial {
            name: "".into(),
            instructions: "".into(),
            prompts: prompts
                .iter()
                .map(|&(prompt, echo)| (prompt.into(), echo))
                .collect(),
        }
    }
}

/// What the SSH server does that is out of the ordinary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behaviour {
    /// Nothing.
    Ordinary,
    /// It drops the connection when it is asked to log somebody in.
    EndsLogin,
    /// Its host closes each connection before it answers, as one that is
    /// restarting does.
    HostCloses,
    /// Its host answers a handshake with something else, and says it is known
    /// by this key, or does not say.
    Impostor(Option<&'static str>),
    /// Its logins' PATH has no floti, which is where the install script put
    /// it: at this path, on Linux.
    OffPath(&'static str),
}

/// What it does with a line it is asked to run.
enum Does {
    Runs(Vec<String>),
    /// Runs it in a shell.
    InShell,
    Says {
        out: String,
        err: &'static str,
        status: u32,
    },
    Refuses,
}

impl Behaviour {
    fn with(self, line: &str) -> Does {
        let words = |rest: &str| Does::Runs(rest.split_whitespace().map(str::to_owned).collect());
        let says = |out: String, err, status| Does::Says { out, err, status };
        let on_path = line.strip_prefix("floti ");
        match self {
            Self::OffPath(path) => {
                if let Some(rest) = line.strip_prefix(&format!("\"{path}\" ")) {
                    words(rest)
                } else if line.starts_with("uname ") {
                    says("Linux x86_64\n".to_owned(), "", 0)
                } else if line.starts_with("echo ") {
                    let version = "floti 3.0.0 protocol 3.0 linux x64";
                    says(format!("{path}\n{version}\n"), "", 0)
                } else {
                    says(String::new(), "sh: 1: not found\n", 127)
                }
            }
            Self::HostCloses if on_path == Some("connect") => says(String::new(), "", 0),
            Self::Impostor(_) if on_path == Some("connect") => {
                says("not the pinned host\n".to_owned(), "", 0)
            }
            Self::Impostor(known_by) if on_path == Some("connect --host-key") => match known_by {
                Some(key) => says(format!("{key}\n"), "", 0),
                None => says(String::new(), "it has no key\n", 1),
            },
            _ if line == SYSTEM_LINE || line == "sh" || line.starts_with("powershell.exe ") => {
                Does::InShell
            }
            _ => on_path.map_or(Does::Refuses, words),
        }
    }
}

/// An SSH server on loopback that lets in the holders of the keys in its files,
/// and whoever signs in as its [`SignIn`] has it. It runs `floti` lines and what
/// adds a key for them, and nothing else. Every connection and
/// every program it runs ends with it.
pub struct SshServer {
    address: SocketAddr,
    key: PublicKey,
    behaviour: Arc<Mutex<Behaviour>>,
    sign_in: Arc<Mutex<SignIn>>,
    given: Arc<Mutex<Vec<String>>>,
    lines: Arc<watch::Sender<Vec<String>>>,
    stop: tokio::sync::oneshot::Sender<()>,
    serving: tokio::task::JoinHandle<()>,
}

impl SshServer {
    pub async fn start(
        port: u16,
        authorized_keys: Vec<PathBuf>,
        floti: FlotiCommand,
        shell: ShellCommand,
    ) -> Self {
        let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
            .expect("make the SSH server's key");
        let public = key.public_key().clone();
        let config = Arc::new(server::Config {
            keys: vec![key],
            auth_rejection_time: std::time::Duration::ZERO,
            ..server::Config::default()
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .expect("listen on loopback");
        let address = listener.local_addr().expect("the server's address");
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let behaviour = Arc::new(Mutex::new(Behaviour::Ordinary));
        let sign_in = Arc::new(Mutex::new(SignIn::KeysOnly));
        let given = Arc::new(Mutex::new(Vec::new()));
        let lines = Arc::new(watch::Sender::default());
        let login = {
            let lines = Arc::clone(&lines);
            let behaviour = Arc::clone(&behaviour);
            let sign_in = Arc::clone(&sign_in);
            let given = Arc::clone(&given);
            move || Login {
                authorized_keys: authorized_keys.clone(),
                floti: Arc::clone(&floti),
                shell: Arc::clone(&shell),
                behaviour: Arc::clone(&behaviour),
                sign_in: *sign_in.lock().unwrap(),
                given: Arc::clone(&given),
                lines: Arc::clone(&lines),
                rounds: 0,
                inputs: HashMap::new(),
                programs: JoinSet::new(),
            }
        };
        let serving = tokio::spawn(serve(listener, config, login, stopped));
        Self {
            address,
            key: public,
            behaviour,
            sign_in,
            given,
            lines,
            stop,
            serving,
        }
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    pub fn key(&self) -> &PublicKey {
        &self.key
    }

    /// What it does from now on.
    pub fn behave(&self, behaviour: Behaviour) {
        *self.behaviour.lock().unwrap() = behaviour;
    }

    /// How it signs in whoever comes from now on.
    pub fn signs_in(&self, sign_in: SignIn) {
        *self.sign_in.lock().unwrap() = sign_in;
    }

    /// The passwords it was sent since this was last asked, oldest first.
    pub fn passwords_given(&self) -> Vec<String> {
        std::mem::take(&mut *self.given.lock().unwrap())
    }

    /// How many times it was asked to run a line ending in `what`.
    pub fn times_asked(&self, what: &str) -> usize {
        count(&self.lines.borrow(), what)
    }

    async fn stop(self) {
        let _ = self.stop.send(());
        self.serving.await.expect("the SSH server's task");
    }
}

fn count(lines: &[String], what: &str) -> usize {
    lines.iter().filter(|line| line.ends_with(what)).count()
}

async fn serve(
    listener: TcpListener,
    config: Arc<server::Config>,
    login: impl Fn() -> Login + Send,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
) {
    // Dropped at the end, it ends every connection and its programs.
    let mut connections = JoinSet::new();
    loop {
        let stream = tokio::select! {
            _ = &mut stopped => break,
            accepted = listener.accept() => accepted.expect("accept a connection").0,
        };
        let handler = login();
        let config = Arc::clone(&config);
        connections.spawn(async move {
            if let Ok((_handle, session)) = server::start_stream(config, stream, handler).await {
                // How a client leaves is not the server's to judge.
                let _ = session.await;
            }
        });
    }
    connections.shutdown().await;
}

/// One client's connection.
struct Login {
    authorized_keys: Vec<PathBuf>,
    floti: FlotiCommand,
    shell: ShellCommand,
    behaviour: Arc<Mutex<Behaviour>>,
    sign_in: SignIn,
    given: Arc<Mutex<Vec<String>>>,
    /// Every line asked for, by any client.
    lines: Arc<watch::Sender<Vec<String>>>,
    /// The rounds of prompts answered well.
    rounds: usize,
    inputs: HashMap<ChannelId, ChildStdin>,
    programs: JoinSet<()>,
}

impl server::Handler for Login {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        _user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if *self.behaviour.lock().unwrap() == Behaviour::EndsLogin {
            return Err(russh::Error::Disconnect);
        }
        let known = |file: &PathBuf| accepted(file, key.public_key);
        if self.authorized_keys.iter().any(known) {
            Ok(Auth::Accept)
        } else {
            Ok(self.sign_in.refuses(false))
        }
    }

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(self.sign_in.refuses(false))
    }

    async fn auth_password(&mut self, _user: &str, password: &str) -> Result<Auth, Self::Error> {
        self.given.lock().unwrap().push(password.to_owned());
        Ok(match self.sign_in {
            SignIn::Password { enough: true } if password == PASSWORD => Auth::Accept,
            SignIn::Password { enough: false } if password == PASSWORD => {
                self.sign_in.refuses(true)
            }
            other => other.refuses(false),
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _user: &str,
        _submethods: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let Some(response) = response else {
            self.rounds = 0;
            return Ok(self.sign_in.asks(0));
        };
        let answers: Vec<String> = response
            .map(|answer| String::from_utf8_lossy(&answer).into_owned())
            .collect();
        let right = answers.iter().all(|answer| answer == PASSWORD);
        self.given.lock().unwrap().extend(answers);
        if !right {
            return Ok(self.sign_in.refuses(false));
        }
        self.rounds += 1;
        Ok(self.sign_in.asks(self.rounds))
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        line: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let line = String::from_utf8_lossy(line).into_owned();
        self.lines.send_modify(|lines| lines.push(line.clone()));
        let behaviour = *self.behaviour.lock().unwrap();
        let mut command = match behaviour.with(&line) {
            Does::Runs(args) => (self.floti)(&args.iter().map(String::as_str).collect::<Vec<_>>()),
            Does::InShell => (self.shell)(&line),
            Does::Says { out, err, status } => {
                session.channel_success(channel)?;
                let handle = session.handle();
                self.programs.spawn(async move {
                    tokio::join!(
                        carry(out.as_bytes(), &handle, channel, None),
                        carry(err.as_bytes(), &handle, channel, Some(1)),
                    );
                    end(&handle, channel, Some(status)).await;
                });
                return Ok(());
            }
            Does::Refuses => {
                session.channel_failure(channel)?;
                return Ok(());
            }
        };
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        session.channel_success(channel)?;
        self.inputs
            .insert(channel, child.stdin.take().expect("its standard input"));
        let stdout = child.stdout.take().expect("its standard output");
        let stderr = child.stderr.take().expect("its standard error");
        let handle = session.handle();
        self.programs.spawn(async move {
            tokio::join!(
                carry(stdout, &handle, channel, None),
                carry(stderr, &handle, channel, Some(1)),
            );
            let status = child.wait().await.ok().and_then(|status| status.code());
            end(&handle, channel, status.map(i32::cast_unsigned)).await;
        });
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(input) = self.inputs.get_mut(&channel)
            && input.write_all(data).await.is_err()
        {
            // The program stopped reading; its exit says why.
            self.inputs.remove(&channel);
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.inputs.remove(&channel);
        Ok(())
    }
}

/// Copies what a program writes to the client, until either ends.
async fn carry(
    mut from: impl AsyncRead + Unpin,
    to: &server::Handle,
    channel: ChannelId,
    extended: Option<u32>,
) {
    let mut buf = vec![0; 32 * 1024];
    while let Ok(n @ 1..) = from.read(&mut buf).await {
        let data = buf[..n].to_vec();
        let sent = match extended {
            None => to.data(channel, data).await,
            Some(ext) => to.extended_data(channel, ext, data).await,
        };
        if sent.is_err() {
            return;
        }
    }
}

/// Says that the program on `channel` ended, with `status` when it had one.
async fn end(to: &server::Handle, channel: ChannelId, status: Option<u32>) {
    // Each fails once the client has gone, which nothing is left to tell.
    let _ = to.eof(channel).await;
    if let Some(status) = status {
        let _ = to.exit_status_request(channel, status).await;
    }
    let _ = to.close(channel).await;
}

/// What is in a file of keys. A real server on Windows is SYSTEM, which may
/// open the administrators' file; this one lets itself in as its owner.
pub fn read_keys(file: &Path) -> String {
    let read = std::fs::read_to_string(file);
    let shut = |err: &std::io::Error| err.kind() == std::io::ErrorKind::PermissionDenied;
    if cfg!(windows) && read.as_ref().is_err_and(shut) {
        let let_in = std::process::Command::new("icacls")
            .arg(file)
            .args(["/grant", "*S-1-1-0:F"])
            .output()
            .expect("run icacls");
        assert!(let_in.status.success(), "{let_in:?}");
        return std::fs::read_to_string(file).expect("read the administrators' keys");
    }
    read.unwrap_or_default()
}

fn accepted(authorized_keys: &Path, key: &PublicKey) -> bool {
    read_keys(authorized_keys)
        .lines()
        .filter_map(|line| line.parse::<PublicKey>().ok())
        .any(|known| known.key_data() == key.key_data())
}
