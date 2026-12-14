//! A session's start never holds up the connection that asked for it. While
//! a start waits on the host's `git` (it reads the folder's branch before
//! it spawns), the same connection carries the keys typed into another
//! session and that session's output, and the start has not answered; once
//! `git` is let go, the start answers with its session. A quit asked for
//! while that start waits acts after it: the session the start made ends
//! with the quit instead of outliving it.
//!
//! The host's `git` is the test's own stand-in ([`crate::common::held_git`]).

use floti_host::fake_agent;
use floti_host::testkit::{TestClient, TestDirs};
use floti_protocol::channel::{RequestChannel, from_payload, to_payload};
use floti_protocol::channels::common::{SessionRecord, SessionStatus};
use floti_protocol::channels::host::{HostQuit, HostQuitRequest};
use floti_protocol::channels::sessions::{
    SessionEnding, SessionEndings, SessionEndingsRequest, SessionStart, StartSessionRequest,
};

use crate::common::held_git::{GitStandIn, TERMINAL, a_session_running_the_fake_agent, host, text};

/// What git is asked when a session starts: the branch its folder is on.
const BRANCH_RUN: &str = "symbolic-ref";

/// Asks for a session in `folder` without waiting for the answer, and
/// waits until its start is held on git, which the test holds. Answers the
/// request's id.
async fn a_start_held_on_git(
    client: &mut TestClient,
    git: &GitStandIn,
    folder: &std::path::Path,
) -> u64 {
    git.hold();
    let branch_runs = git.runs_with(BRANCH_RUN);
    let start = client
        .send_request(
            SessionStart::NAME,
            to_payload(&StartSessionRequest {
                cwd: text(folder),
                backend: client.plain_backend(),
                cols: 80,
                rows: 24,
                ..StartSessionRequest::default()
            })
            .unwrap(),
        )
        .await;
    git.until_runs_with(BRANCH_RUN, branch_runs + 1).await;
    start
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_start_held_by_git_holds_up_no_other_sessions_typing_on_its_connection() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let git = GitStandIn::new(&dirs);
    let host = host(&dirs, &agent, &git);
    let mut client = TestClient::connect(&dirs.floti_endpoint(), TERMINAL).await;
    a_session_running_the_fake_agent(&dirs, &agent, &mut client).await;

    let folder = dirs.folder("a held start");
    let start = a_start_held_on_git(&mut client, &git, &folder).await;

    // The start waits on git: the other session's keys and output still go
    // through, and the start has not answered.
    client.type_into(1, b"while a start waits\r").await;
    client
        .read_stream_until(1, |bytes| {
            String::from_utf8_lossy(bytes).contains("echo: while a start waits")
        })
        .await;
    assert!(
        !client.has_answer(start),
        "the start answered before the other session's echo came back: it ran on the connection's task"
    );

    git.release();
    let started: SessionRecord = from_payload(
        &client
            .answer_to(start, SessionStart::NAME)
            .await
            .expect("the start answers once git is let go"),
    )
    .unwrap();
    assert_eq!(started.cwd, text(&folder));

    host.stop(client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quit_asked_while_a_start_is_held_ends_the_session_that_start_makes() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let git = GitStandIn::new(&dirs);
    let host = host(&dirs, &agent, &git);
    let mut client = TestClient::connect(&dirs.floti_endpoint(), TERMINAL).await;

    let folder = dirs.folder("a start before a quit");
    let start = a_start_held_on_git(&mut client, &git, &folder).await;
    let quit = client
        .send_request(
            HostQuit::NAME,
            to_payload(&HostQuitRequest { end: true }).unwrap(),
        )
        .await;

    git.release();
    let started: SessionRecord = from_payload(
        &client
            .answer_to(start, SessionStart::NAME)
            .await
            .expect("the start answers once git is let go"),
    )
    .unwrap();
    client
        .answer_to(quit, HostQuit::NAME)
        .await
        .expect("the quit answers");
    // The quit acted after the start it came after: the session the start
    // made is recorded as ended, not left running.
    let endings: Vec<SessionEnding> = client
        .request::<SessionEndings>(&SessionEndingsRequest {
            ids: vec![started.id],
        })
        .await
        .unwrap();
    assert_eq!(endings.len(), 1, "{endings:?}");
    assert_eq!(endings[0].status, SessionStatus::Exited, "{endings:?}");

    host.stop(client).await;
}
