//! A launch measured as it will start, through the host: a session whose
//! command line would be past what the OS starts is refused with its
//! backend's sentence, and nothing is started for it. Driven against the fake
//! Codex (`test/fake-agents/codex.mjs`), which takes a session's instructions
//! on its command line.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::server::HostConfig;
use floti_host::testkit::{FakeCodex, PATIENCE, RunningHost, TestClient, TestDirs};
use floti_protocol::BackendId;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{LaunchSessionRequest, SessionLaunch, SessionList};
use serde_json::json;

use crate::common::paths::resolved;

const TERMINAL: &[&str] = &["terminal"];

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// An overlay whose AGENTS.md, which Codex's own walk does not reach and so
/// is given as `developer_instructions`, is past what any of Windows, macOS
/// (1 MiB for everything) or Linux (128 KiB for one argument) starts.
const INSTRUCTIONS: usize = 1_536 * 1024;

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_launch_past_the_os_limit_is_refused_with_its_sentence_and_nothing_starts() {
    let dirs = TestDirs::new();
    let endpoint = dirs.endpoint();
    let codex = FakeCodex::install(&dirs);
    let project = resolved(&dirs.folder("my project"));
    let overlay = resolved(&dirs.folder("long notes"));
    std::fs::write(overlay.join("AGENTS.md"), "x".repeat(INSTRUCTIONS)).unwrap();

    let backends: Vec<Arc<dyn AgentBackend>> = vec![Arc::new(codex.backend())];
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends,
        inherited_env: std::env::vars_os()
            .filter(|(key, _)| key != "SHELL")
            .chain([(OsString::from("SHELL"), OsString::from("/bin/sh"))])
            .collect(),
    });
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;

    let db = rusqlite::Connection::open(dirs.data.join("floti.db")).expect("open floti.db");
    db.busy_timeout(PATIENCE).unwrap();
    db.execute(
        "INSERT INTO profiles (name, root, overlays, access) VALUES (?1, ?2, ?3, '[]')",
        rusqlite::params!["long", text(&project), json!([text(&overlay)]).to_string()],
    )
    .expect("insert a profile");
    let profile = u64::try_from(db.last_insert_rowid()).unwrap();

    let refused = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            cwd: text(&project),
            project_path: None,
            name: Some("too long".into()),
            profile_id: Some(profile),
            permission_mode: None,
            resume: None,
            backend: Some(BackendId::new("codex")),
            agent: None,
            chosen: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect_err("a launch past the OS's limit is refused");
    for part in [
        "Codex cannot start this session",
        "instructions",
        "the projects",
        "too long for Codex",
    ] {
        assert!(
            refused.message.contains(part),
            "{part} in {}",
            refused.message
        );
    }

    let sessions = client
        .request::<SessionList>(&())
        .await
        .expect("the sessions are listed");
    assert!(sessions.is_empty(), "no session was started: {sessions:?}");
    assert!(
        codex.logs().is_empty(),
        "Codex was never started for a session: {:?}",
        codex.logs()
    );
    drop(client);
    host.stop(HostStopReason::Stop).await;
}
