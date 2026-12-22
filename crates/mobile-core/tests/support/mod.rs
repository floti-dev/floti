//! A host for the phone core to reach the way a phone does: an isolated host
//! running the fake agents, and in front of it an SSH server on loopback that
//! runs the `floti` built here. The machine's own SSH server, `~/.ssh` and
//! the installed Floti are never used.
//!
//! `floti` and the fake agent belong to `floti-host`, so a targeted run
//! builds them first:
//! `cargo build -p floti-host --bin floti --bin floti-fake-agent`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use floti_host::platform::process_tree::Native as NativeTree;
use floti_host::server::{HostConfig, HostRun, local_endpoint};
use floti_host::testkit::{
    FakeAgent, RunningHost, TestClient, TestDirs, node, path_without_agents,
};
use floti_protocol::BackendId;
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{SessionStart, StartSessionRequest};
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{self, Auth, Msg, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::process::ChildStdin;
use tokio::task::JoinSet;

/// The file in the world's folder holding the keys its SSH server accepts,
/// one `authorized_keys` line each, read at every login.
const AUTHORIZED_KEYS: &str = "authorized keys";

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
        let floti = built("floti");
        let agent = FakeAgent::new(built("floti-fake-agent"), &dirs);
        let host = RunningHost::start(HostConfig {
            run: HostRun {
                node: Some(node().to_path_buf()),
                ..HostRun::default()
            },
            folders: dirs.folders(),
            endpoint: local_endpoint(&dirs.folders()),
            backends: vec![
                Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>,
                Arc::new(claude_code(&dirs)),
            ],
            inherited_env: isolated_env(&dirs),
        });
        let command = {
            let env = dirs.floti_command(&floti);
            Arc::new(move |args: &[&str]| copy_of(&env, args))
        };
        let ssh = SshServer::start(port, dirs.root().join(AUTHORIZED_KEYS), command).await;
        Self {
            ssh,
            host: Some(host),
            dirs,
        }
    }

    pub fn ssh(&self) -> &SshServer {
        &self.ssh
    }

    /// Where the SSH server reads the keys it accepts.
    pub fn authorized_keys(&self) -> PathBuf {
        self.dirs.root().join(AUTHORIZED_KEYS)
    }

    /// Starts a session of the fake agent in a folder named `folder`.
    pub async fn start_session(&self, folder: &str) -> SessionRecord {
        self.start(folder, StartSessionRequest::default()).await
    }

    /// Starts a session of the fake Claude Code, whose conversation Floti
    /// reads, in a folder named `folder`, saying `prompt` to it first.
    pub async fn start_conversation(&self, folder: &str, prompt: &str) -> SessionRecord {
        let request = StartSessionRequest {
            backend: Some(BackendId::new("claude-code")),
            opening_prompt: Some(prompt.to_owned()),
            ..StartSessionRequest::default()
        };
        self.start(folder, request).await
    }

    async fn start(&self, folder: &str, request: StartSessionRequest) -> SessionRecord {
        let mut client = TestClient::connect(&local_endpoint(&self.dirs.folders()), &[]).await;
        client
            .request::<SessionStart>(&StartSessionRequest {
                cwd: self.dirs.folder(folder).to_string_lossy().into_owned(),
                cols: 80,
                rows: 24,
                ..request
            })
            .await
            .expect("start a session")
    }

    /// Stops the host and leaves its SSH server serving.
    pub async fn stop_host(&mut self) {
        if let Some(host) = self.host.take() {
            host.stop(HostStopReason::Stop).await;
        }
    }

    pub async fn stop(mut self) {
        self.stop_host().await;
        self.ssh.stop().await;
        drop(self.dirs);
    }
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
fn isolated_env(dirs: &TestDirs) -> Vec<(OsString, OsString)> {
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

/// The program `name` of `floti-host`, built in this build's own folder: that
/// folder for a test or an example is one below it.
fn built(name: &str) -> PathBuf {
    let exe = std::env::current_exe().expect("this program's path");
    let folder = exe.ancestors().nth(2).expect("the build's folder");
    let program = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert!(
        program.is_file(),
        "{name} is not built: run `cargo build -p floti-host --bin floti --bin floti-fake-agent`"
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

/// An SSH server on loopback that lets in the holders of the keys in a file
/// and runs `floti` lines for them, and nothing else. Every connection and
/// every program it runs ends with it.
pub struct SshServer {
    address: SocketAddr,
    key: PublicKey,
    stop: tokio::sync::oneshot::Sender<()>,
    serving: tokio::task::JoinHandle<()>,
}

impl SshServer {
    pub async fn start(port: u16, authorized_keys: PathBuf, floti: FlotiCommand) -> Self {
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
        let serving = tokio::spawn(serve(listener, config, authorized_keys, floti, stopped));
        Self {
            address,
            key: public,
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

    async fn stop(self) {
        let _ = self.stop.send(());
        self.serving.await.expect("the SSH server's task");
    }
}

async fn serve(
    listener: TcpListener,
    config: Arc<server::Config>,
    authorized_keys: PathBuf,
    floti: FlotiCommand,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
) {
    // Dropped at the end, it ends every connection and its programs.
    let mut connections = JoinSet::new();
    loop {
        let stream = tokio::select! {
            _ = &mut stopped => break,
            accepted = listener.accept() => accepted.expect("accept a connection").0,
        };
        let handler = Login {
            authorized_keys: authorized_keys.clone(),
            floti: Arc::clone(&floti),
            inputs: HashMap::new(),
            programs: JoinSet::new(),
        };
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
    authorized_keys: PathBuf,
    floti: FlotiCommand,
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
        if accepted(&self.authorized_keys, key.public_key) {
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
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
        let mut words = line.split_whitespace();
        if words.next() != Some("floti") {
            session.channel_failure(channel)?;
            return Ok(());
        }
        let mut child = (self.floti)(&words.collect::<Vec<_>>())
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
            // Each fails once the client has gone, which nothing is left to tell.
            let _ = handle.eof(channel).await;
            if let Some(status) = status {
                let _ = handle
                    .exit_status_request(channel, status.cast_unsigned())
                    .await;
            }
            let _ = handle.close(channel).await;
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

fn accepted(authorized_keys: &Path, key: &PublicKey) -> bool {
    std::fs::read_to_string(authorized_keys)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse::<PublicKey>().ok())
        .any(|known| known.key_data() == key.key_data())
}
