//! A `git:refresh` never holds up the connection that asked for it. While
//! the host's `git` is held, the same connection answers other requests and
//! carries the keys typed into a session and the session's output; once
//! `git` is let go, the refresh answers. How refreshes asked for together
//! share their reads is a unit test of `workspace::discovery::sweeps`, where
//! a caller waiting on a sweep can be seen.
//!
//! The host's `git` is the test's own stand-in ([`crate::common::held_git`]).

use floti_host::fake_agent;
use floti_host::testkit::{TestClient, TestDirs};
use floti_protocol::channel::{RequestChannel, from_payload, to_payload};
use floti_protocol::channels::workspace::{
    DiscoveryResult, GitState, HostSettings, HostSettingsPatch, ReadSettings, RefreshGit,
    ScanForProjects, ScanRequest, WriteSettings,
};

use crate::common::held_git::{GitStandIn, TERMINAL, a_session_running_the_fake_agent, host, text};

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
async fn a_git_refresh_holds_up_nothing_else_on_its_connection() {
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

    git.release();
    // Read once git was let go, by the run the test held: not stopped for
    // taking too long, which is all a refresh that held up its connection
    // could have come to before the test let it go.
    let read = refresh_answer(&mut client, first).await;
    assert_eq!(read.len(), 1, "{read:?}");
    assert_eq!(read[0].0, project);
    let state = read[0].1.as_ref().expect("the project is a repository");
    assert_eq!(state.error, None, "{state:?}");

    host.stop(client).await;
}
