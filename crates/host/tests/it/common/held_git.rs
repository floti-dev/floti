//! A `git` of the test's own, first on a `floti host`'s `PATH`: a copy of
//! `floti-fake-program` named `git`, which records each run and waits while
//! the test's hold file exists. The host is a process of its own, so the
//! `git` it finds is this test's and no other's.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use floti_host::testkit::{
    FakeAgent, HostProcess, PATIENCE, TestClient, TestDirs, record_test_host,
};
use floti_protocol::channels::sessions::{SessionStart, StartSessionRequest};

/// What a client typing into a session declares.
pub const TERMINAL: &[&str] = &["terminal"];

pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// The test's `git`: where it is, the record of its runs, and the file that
/// holds a run while it exists.
pub struct GitStandIn {
    folder: PathBuf,
    record: PathBuf,
    hold: PathBuf,
}

impl GitStandIn {
    pub fn new(dirs: &TestDirs) -> Self {
        let folder = dirs.folder("git stand in");
        std::fs::copy(
            env!("CARGO_BIN_EXE_floti-fake-program"),
            folder.join(format!("git{}", std::env::consts::EXE_SUFFIX)),
        )
        .expect("copy the fake program as git");
        Self {
            folder,
            record: dirs.root().join("git runs.jsonl"),
            hold: dirs.root().join("git held"),
        }
    }

    pub fn hold(&self) {
        std::fs::write(&self.hold, "").expect("hold git");
    }

    pub fn release(&self) {
        std::fs::remove_file(&self.hold).expect("let git go");
    }

    /// How many `git status` runs have started: one per refresh of the one
    /// project. A session's start asks git for its branch too, and that run
    /// is not counted.
    pub fn status_runs(&self) -> usize {
        self.runs_with("status")
    }

    /// How many runs have started whose arguments include `arg`.
    pub fn runs_with(&self, arg: &str) -> usize {
        let record = std::fs::read_to_string(&self.record).unwrap_or_default();
        // A last piece without its newline is a run still being written.
        let complete = record.rfind('\n').map_or("", |end| &record[..end]);
        complete
            .lines()
            .filter(|line| {
                let run: serde_json::Value = serde_json::from_str(line).expect("a recorded run");
                run["args"]
                    .as_array()
                    .is_some_and(|args| args.iter().any(|given| given == arg))
            })
            .count()
    }

    /// Waits until `runs` runs whose arguments include `arg` have started.
    pub async fn until_runs_with(&self, arg: &str, runs: usize) {
        let deadline = Instant::now() + PATIENCE;
        while self.runs_with(arg) < runs {
            assert!(
                Instant::now() < deadline,
                "git {arg} did not run {runs} times within {PATIENCE:?}"
            );
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    }

    /// Waits until `runs` `git status` runs have started.
    pub async fn until_status_runs(&self, runs: usize) {
        self.until_runs_with("status", runs).await;
    }
}

/// `floti host` over `dirs`, finding the stand-in first on its `PATH`, with
/// the fake agent's runs recorded.
pub fn host(dirs: &TestDirs, agent: &FakeAgent, git: &GitStandIn) -> HostProcess {
    record_test_host(&dirs.floti_endpoint(), &dirs.data);
    let path = dirs
        .floti_env()
        .into_iter()
        .find_map(|(name, value)| (name == "PATH").then_some(value))
        .expect("the host's PATH");
    let path = std::env::join_paths(
        std::iter::once(git.folder.clone()).chain(std::env::split_paths(&path)),
    )
    .expect("a PATH");
    let (log_var, log_dir) = agent.log_env();
    let mut command = dirs.floti_command(env!("CARGO_BIN_EXE_floti"));
    command
        .arg("host")
        .env(log_var, log_dir)
        .env("PATH", path)
        .env("FLOTI_FAKE_PROGRAM_RECORD", &git.record)
        .env("FLOTI_FAKE_PROGRAM_HOLD", &git.hold);
    HostProcess::spawn(command)
}

/// A shell session on stream 1 with the fake agent running in it, which has
/// answered a first line.
pub async fn a_session_running_the_fake_agent(
    dirs: &TestDirs,
    agent: &FakeAgent,
    client: &mut TestClient,
) {
    let folder = dirs.folder("a session");
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            cwd: text(&folder),
            backend: client.plain_backend(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    client.attach(1, session.id).await;
    client.read_stream_until(1, |bytes| !bytes.is_empty()).await;
    client
        .type_into(1, format!("\"{}\"\r", agent.exe().display()).as_bytes())
        .await;
    client.type_into(1, b"ready\r").await;
    client
        .read_stream_until(1, |bytes| {
            String::from_utf8_lossy(bytes).contains("echo: ready")
        })
        .await;
}
