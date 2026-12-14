//! A `git:refresh` never holds up the connection that asked for it. While
//! the host's `git` is held, the same connection answers other requests and
//! carries the keys typed into a session and the session's output; once
//! `git` is let go, the refresh answers, and a refresh asked for meanwhile
//! is answered by one more read of git, not two.
//!
//! The host is a `floti host` process of its own, so the `git` it finds on
//! its `PATH` is the test's stand-in and no other test's: a copy of
//! `floti-fake-program` named `git`, which records each run and waits while
//! the test's hold file exists.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use floti_host::fake_agent;
use floti_host::testkit::{
    FakeAgent, HostProcess, PATIENCE, TestClient, TestDirs, record_test_host,
};
use floti_protocol::channel::{RequestChannel, from_payload, to_payload};
use floti_protocol::channels::sessions::{SessionStart, StartSessionRequest};
use floti_protocol::channels::workspace::{
    DiscoveryResult, GitState, HostSettings, HostSettingsPatch, ReadSettings, RefreshGit,
    ScanForProjects, ScanRequest, WriteSettings,
};

const TERMINAL: &[&str] = &["terminal"];

const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// The test's `git`: where it is, the record of its runs, and the file that
/// holds a run while it exists.
struct GitStandIn {
    folder: PathBuf,
    record: PathBuf,
    hold: PathBuf,
}

impl GitStandIn {
    fn new(dirs: &TestDirs) -> Self {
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

    fn hold(&self) {
        std::fs::write(&self.hold, "").expect("hold git");
    }

    fn release(&self) {
        std::fs::remove_file(&self.hold).expect("let git go");
    }

    /// How many `git status` runs have started: one per refresh of the one
    /// project. A session's start asks git for its branch too, and that run
    /// is not counted.
    fn status_runs(&self) -> usize {
        std::fs::read_to_string(&self.record)
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                let run: serde_json::Value = serde_json::from_str(line).expect("a recorded run");
                run["args"]
                    .as_array()
                    .is_some_and(|args| args.iter().any(|arg| arg == "status"))
            })
            .count()
    }

    /// Waits until `runs` `git status` runs have started.
    async fn until_status_runs(&self, runs: usize) {
        let deadline = Instant::now() + PATIENCE;
        while self.status_runs() < runs {
            assert!(
                Instant::now() < deadline,
                "git status did not run {runs} times within {PATIENCE:?}"
            );
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    }
}

/// `floti host` over `dirs`, finding the stand-in first on its `PATH`, with
/// the fake agent's runs recorded.
fn host(dirs: &TestDirs, agent: &FakeAgent, git: &GitStandIn) -> HostProcess {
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

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A project the host knows: a repository folder in a scan root, scanned
/// without git.
async fn a_project(dirs: &TestDirs, client: &mut TestClient) -> String {
    let root = dirs.folder("scan root");
    let project = root.join("a project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    let _: HostSettings = client
        .request::<WriteSettings>(&HostSettingsPatch {
            scan_roots: Some(vec![text(&root)]),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the root is kept");
    let scanned: DiscoveryResult = client
        .request::<ScanForProjects>(&ScanRequest {
            include_git: Some(false),
        })
        .await
        .expect("a scan answers");
    let project = text(&project);
    assert!(
        scanned.projects.iter().any(|found| found.path == project),
        "the scan found {:?}",
        scanned.projects
    );
    project
}

/// A shell session on stream 1 with the fake agent running in it, which has
/// answered a first line.
async fn a_session_running_the_fake_agent(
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

async fn refresh_answer(client: &mut TestClient, id: u64) -> Vec<(String, Option<GitState>)> {
    let answer = client
        .answer_to(id, RefreshGit::NAME)
        .await
        .expect("the refresh answers");
    let states: std::collections::BTreeMap<String, Option<GitState>> =
        from_payload(&answer).unwrap();
    states.into_iter().collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_git_refresh_holds_up_nothing_else_on_its_connection_and_a_refresh_asked_meanwhile_reads_git_once_more()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let git = GitStandIn::new(&dirs);
    let host = host(&dirs, &agent, &git);
    let mut client = TestClient::connect(&dirs.floti_endpoint(), TERMINAL).await;
    let project = a_project(&dirs, &mut client).await;
    a_session_running_the_fake_agent(&dirs, &agent, &mut client).await;

    git.hold();
    let first = client
        .send_request(RefreshGit::NAME, to_payload(&()).unwrap())
        .await;
    git.until_status_runs(1).await;

    // git is held: the same connection answers, and carries what is typed
    // into the session and what the session writes back.
    let settings: HostSettings = client.request::<ReadSettings>(&()).await.unwrap();
    assert_eq!(settings.scan_roots.len(), 1);
    client.type_into(1, b"while git runs\r").await;
    client
        .read_stream_until(1, |bytes| {
            String::from_utf8_lossy(bytes).contains("echo: while git runs")
        })
        .await;
    let second = client
        .send_request(RefreshGit::NAME, to_payload(&()).unwrap())
        .await;
    assert_eq!(
        git.status_runs(),
        1,
        "git ran again while the first was held"
    );

    git.release();
    // Read once git was let go, by the run the test held: not stopped for
    // taking too long, which is all a refresh that held up its connection
    // could have come to before the test let it go.
    let read = refresh_answer(&mut client, first).await;
    assert_eq!(read.len(), 1, "{read:?}");
    assert_eq!(read[0].0, project);
    let state = read[0].1.as_ref().expect("the project is a repository");
    assert_eq!(state.error, None, "{state:?}");
    // The second ask was answered by one more read, which started after it.
    let again = refresh_answer(&mut client, second).await;
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(git.status_runs(), 2);

    host.stop(client).await;
}
