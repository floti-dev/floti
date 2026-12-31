//! Sharing sessions' web pages on the tailnet, through a running host: a page
//! a session serves has an address while `sharePages` is on, and nothing
//! runs for it while it is off. The `tailscale` is the fake in
//! `test/fake-tailscale`, run by Node; no test runs the real one, and a host
//! that is given none here finds none.

use std::ffi::OsString;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::server::{HostConfig, HostRun, TailscaleAt, TailscaleProgram};
use floti_host::testkit::{FakeAgent, RunningHost, TestClient, TestDirs, eventually};
use floti_protocol::Message;
use floti_protocol::channel::from_payload;
use floti_protocol::channels::artifacts::{ArtifactShareRequest, ArtifactsShare};
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{
    CloseSessionRequest, SessionClose, SessionStart, StartSessionRequest,
};
use floti_protocol::channels::shares::{
    ArtifactShareLink, SharePhase, ShareSource, SharesAsk, SharesAskRequest, SharesState,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};
use serde_json::{Value, json};

const SHARES: u64 = 40;
const SCREEN: u64 = 1;
const NAME: &str = "computer.example.ts.net";
const VITE_HOST: &str = "__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS";

/// The fake Tailscale's folder in `dirs`.
fn tailnet(dirs: &TestDirs) -> PathBuf {
    let folder = dirs.root().join("a tailnet");
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn stands(dirs: &TestDirs, state: &Value) {
    std::fs::write(tailnet(dirs).join("state.json"), state.to_string()).unwrap();
}

/// Every command the host ran of it.
fn runs(dirs: &TestDirs) -> Vec<Vec<String>> {
    std::fs::read_to_string(tailnet(dirs).join("runs.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a run's arguments"))
        .collect()
}

fn config(dirs: &TestDirs, agent: &FakeAgent) -> HostConfig {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fake-tailscale/tailscale.mjs");
    HostConfig {
        run: HostRun {
            tailscale: TailscaleAt::Program(TailscaleProgram {
                program: floti_host::testkit::node().as_os_str().to_owned(),
                args: vec![script.into_os_string()],
                env: vec![(
                    OsString::from("FAKE_TAILSCALE_DIR"),
                    tailnet(dirs).into_os_string(),
                )],
            }),
            ..HostRun::default()
        },
        folders: dirs.folders(),
        endpoint: dirs.endpoint(),
        backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
        inherited_env: std::env::vars_os()
            .filter(|(key, _)| key != "SHELL" && key != VITE_HOST)
            .chain([(OsString::from("SHELL"), OsString::from("/bin/sh"))])
            .collect(),
    }
}

async fn start_session(client: &mut TestClient, folder: &Path) -> SessionRecord {
    client
        .request::<SessionStart>(&StartSessionRequest {
            cwd: folder.to_string_lossy().into_owned(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .expect("the session starts")
}

/// Has session `id` serve a page, and the port it is on.
async fn serve_in(client: &mut TestClient, stream: u64, id: u64) -> u16 {
    fn served(bytes: &[u8]) -> Option<u16> {
        let text = String::from_utf8_lossy(bytes);
        let at = text.find("serving ")? + "serving ".len();
        let (port, _) = text[at..].split_once('\r')?;
        port.parse().ok()
    }
    client.attach(stream, id).await;
    client.type_into(stream, b"/serve 0\r").await;
    let bytes = client
        .read_stream_until(stream, |bytes| served(bytes).is_some())
        .await;
    served(&bytes).unwrap()
}

async fn share_pages(client: &mut TestClient, on: bool) {
    client
        .request::<WriteSettings>(&HostSettingsPatch {
            share_pages: Some(on),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the setting is kept");
}

/// The address of session `id`'s `port`, once the host says it is shared.
async fn address_of(client: &mut TestClient, id: u64, port: u16) -> String {
    let state = client
        .event_on(SHARES, "the page to be shared", |state: &SharesState| {
            state.shares.iter().any(|share| {
                share.phase == SharePhase::Shared
                    && share.source == ShareSource::SessionPort { session: id, port }
            })
        })
        .await;
    state
        .shares
        .into_iter()
        .find_map(|share| share.address)
        .expect("a shared page has an address")
}

/// The fake, to be run with `args` as its own command.
fn fake(dirs: &TestDirs, args: &[&str]) -> Command {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fake-tailscale/tailscale.mjs");
    let mut command = Command::new(floti_host::testkit::node());
    command
        .arg(script)
        .args(args)
        .env("FAKE_TAILSCALE_DIR", tailnet(dirs));
    command
}

/// What the fake lists as shared, through its own command.
fn listed(dirs: &TestDirs) -> Value {
    let output = fake(dirs, &["serve", "status", "--json"])
        .output()
        .expect("run the fake");
    serde_json::from_slice(&output.stdout).expect("what is shared")
}

#[test]
fn a_share_that_ended_is_not_listed_once_another_process_has_its_pid() {
    let dirs = TestDirs::new();
    let mut share = fake(&dirs, &["serve", "--https=7440", "http://127.0.0.1:1"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("run the fake");
    let said = BufReader::new(share.stdout.take().unwrap());
    let is_up = said
        .lines()
        .map_while(Result::ok)
        .any(|line| line.starts_with("Press Ctrl+C"));
    let shared = listed(&dirs);
    share.kill().unwrap();
    share.wait().unwrap();
    assert!(is_up);
    assert_eq!(shared["Foreground"].as_object().unwrap().len(), 1);

    // This test's own pid stands for the one the OS gave out again.
    let file = |pid: u32| tailnet(&dirs).join(format!("{pid}.fg"));
    std::fs::rename(file(share.id()), file(std::process::id())).unwrap();
    assert_eq!(listed(&dirs), json!({}));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_has_an_address_while_sharing_is_on_and_nothing_runs_for_it_while_it_is_off() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let config = config(&dirs, &agent);
    let endpoint = config.endpoint.clone();
    // The user's own share, which stays as it is throughout.
    let own = json!({ "TCP": { "443": { "HTTPS": true } } });
    stands(&dirs, &json!({ "serve": own }));
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let Message::Snapshot(first) = client.subscribe_on(SHARES, "shares:state").await else {
        panic!("shares:state starts with its state");
    };
    assert_eq!(
        from_payload::<SharesState>(&first.state).unwrap(),
        SharesState::default()
    );

    let before = dirs.folder("before");
    let session = start_session(&mut client, &before).await;
    let port = serve_in(&mut client, SCREEN, session.id).await;
    let refused = client
        .request::<SharesAsk>(&SharesAskRequest {
            session: session.id,
            port,
            share: true,
            public: None,
        })
        .await
        .unwrap_err();
    assert_eq!(refused.message, "Sharing web pages is off.");
    assert_eq!(runs(&dirs), Vec::<Vec<String>>::new());

    share_pages(&mut client, true).await;
    client
        .event_on(
            SHARES,
            "sharing to be on, with nothing shared yet",
            |state: &SharesState| state.on && state.shares.is_empty(),
        )
        .await;
    assert_eq!(
        address_of(&mut client, session.id, port).await,
        format!("https://{NAME}:{port}")
    );
    let shares: Vec<Vec<String>> = runs(&dirs)
        .into_iter()
        .filter(|args| args[0] == "serve" && args[1] != "status")
        .collect();
    assert_eq!(
        shares,
        [[
            "serve".to_owned(),
            format!("--https={port}"),
            format!("http://127.0.0.1:{port}")
        ]]
    );

    // The session ends, and its share with it.
    client
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id,
            force: true,
        })
        .await
        .unwrap();
    client
        .event_on(SHARES, "the share to end", |state: &SharesState| {
            state.on && state.shares.is_empty()
        })
        .await;
    assert_eq!(listed(&dirs), own);

    // And with the setting, at once.
    let session = start_session(&mut client, &dirs.folder("after")).await;
    let port = serve_in(&mut client, SCREEN + 1, session.id).await;
    address_of(&mut client, session.id, port).await;
    share_pages(&mut client, false).await;
    client
        .event_on(SHARES, "sharing to be off", |state: &SharesState| {
            *state == SharesState::default()
        })
        .await;
    assert_eq!(listed(&dirs), own);
    client
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id,
            force: true,
        })
        .await
        .unwrap();
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_host_leaves_nothing_shared_and_why_it_cannot_share_is_told() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let config = config(&dirs, &agent);
    let endpoint = config.endpoint.clone();
    stands(&dirs, &json!({ "certDomains": null }));
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(SHARES, "shares:state").await;
    share_pages(&mut client, true).await;
    let state = client
        .event_on(SHARES, "why it cannot share", |state: &SharesState| {
            state.problem.is_some()
        })
        .await;
    assert!(
        state
            .problem
            .unwrap()
            .starts_with("HTTPS is off in your tailnet."),
        "in one short line"
    );

    // Put right, it shares, and the host's stop ends it.
    stands(&dirs, &json!({}));
    share_pages(&mut client, false).await;
    share_pages(&mut client, true).await;
    let session = start_session(&mut client, &dirs.folder("a project")).await;
    let port = serve_in(&mut client, SCREEN, session.id).await;
    address_of(&mut client, session.id, port).await;
    host.stop(HostStopReason::Stop).await;
    eventually("nothing to be shared", || {
        (listed(&dirs) == json!({})).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_public_link_is_a_command_of_its_own_and_where_none_may_be_made_the_page_to_allow_it() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let config = config(&dirs, &agent);
    let endpoint = config.endpoint.clone();
    stands(&dirs, &json!({ "funnel": false }));
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(SHARES, "shares:state").await;
    share_pages(&mut client, true).await;
    let session = start_session(&mut client, &dirs.folder("a project")).await;
    let port = serve_in(&mut client, SCREEN, session.id).await;
    address_of(&mut client, session.id, port).await;
    let ask = |share| SharesAskRequest {
        session: session.id,
        port,
        share,
        public: Some(true),
    };
    let link = |state: &SharesState| state.shares.first().and_then(|share| share.public.clone());

    client.request::<SharesAsk>(&ask(true)).await.unwrap();
    let state = client
        .event_on(SHARES, "where to allow it", |state: &SharesState| {
            link(state).is_some()
        })
        .await;
    assert_eq!(
        link(&state).unwrap().allow_at.as_deref(),
        Some("https://login.tailscale.com/f/funnel?node=n1")
    );
    // The command that names it leads to no server of anybody's.
    let asked = runs(&dirs).into_iter().rfind(|args| args[0] == "funnel");
    assert_ne!(asked.unwrap()[3], format!("http://127.0.0.1:{port}"));

    stands(&dirs, &json!({}));
    client.request::<SharesAsk>(&ask(true)).await.unwrap();
    let state = client
        .event_on(SHARES, "the public link", |state: &SharesState| {
            link(state).is_some_and(|link| link.address.is_some())
        })
        .await;
    assert_eq!(
        link(&state).unwrap().address,
        Some(format!("https://{NAME}"))
    );
    let made = runs(&dirs).into_iter().rfind(|args| args[0] == "funnel");
    assert_eq!(
        made.unwrap(),
        [
            "funnel",
            "--yes",
            "--https=443",
            &format!("http://127.0.0.1:{port}")
        ]
    );

    // Its own stop leaves the one on the tailnet, and the host's stop none.
    client.request::<SharesAsk>(&ask(false)).await.unwrap();
    let left = listed(&dirs);
    let left: Vec<&Value> = left["Foreground"].as_object().unwrap().values().collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["AllowFunnel"], Value::Null);
    client.request::<SharesAsk>(&ask(true)).await.unwrap();
    client
        .event_on(SHARES, "the public link again", |state: &SharesState| {
            link(state).is_some_and(|link| link.address.is_some())
        })
        .await;
    host.stop(HostStopReason::Stop).await;
    eventually("nothing to be shared", || {
        (listed(&dirs) == json!({})).then_some(())
    })
    .await;
}

/// The address and what is behind it of each link of `artifact`, the
/// tailnet's first, once both are up.
async fn links_of(client: &mut TestClient, stream: u64, artifact: &str) -> [String; 2] {
    let up = |link: &Option<ArtifactShareLink>| link.as_ref().and_then(|link| link.address.clone());
    let state = client
        .state_on(
            stream,
            "shares:state",
            "both links to be up",
            |state: &SharesState| {
                (state.artifacts.iter())
                    .any(|share| up(&share.tailnet).is_some() && up(&share.public).is_some())
            },
        )
        .await;
    let share = state
        .artifacts
        .into_iter()
        .find(|share| share.artifact == artifact)
        .expect("the artifact is shared");
    [up(&share.tailnet).unwrap(), up(&share.public).unwrap()]
}

/// The status and body of `address`, asked for where the fake would lead its
/// visitor: the listener shared at that address's port.
fn open(dirs: &TestDirs, address: &str) -> (u16, String) {
    let below = address.strip_prefix("https://").unwrap();
    let (host, path) = below.split_once('/').unwrap();
    let port = host.split_once(':').map_or("443", |(_, port)| port);
    let listed = listed(dirs);
    let target = listed["Foreground"]
        .as_object()
        .into_iter()
        .flat_map(|running| running.values())
        .find_map(|share| share["Web"][format!("{NAME}:{port}")]["Handlers"]["/"]["Proxy"].as_str())
        .expect("something is shared there");
    let mut stream = TcpStream::connect(target.strip_prefix("http://").unwrap()).unwrap();
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
    (status, answer)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_artifacts_links_open_it_and_are_the_same_after_a_restart_until_they_are_stopped() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let artifact = super::artifacts::kept_before(&dirs, b"big");
    stands(&dirs, &json!({}));
    let share = |share, public| ArtifactShareRequest {
        artifact: artifact.clone(),
        share,
        public,
    };
    let started = config(&dirs, &agent);
    let endpoint = started.endpoint.clone();
    let host = RunningHost::start(started);
    let mut client = TestClient::connect(&endpoint, &[]).await;
    let refused = client
        .request::<ArtifactsShare>(&share(true, None))
        .await
        .unwrap_err();
    assert_eq!(refused.message, "Sharing web pages is off.");
    share_pages(&mut client, true).await;
    for public in [None, Some(true)] {
        client
            .request::<ArtifactsShare>(&share(true, public))
            .await
            .unwrap();
    }
    let links = links_of(&mut client, SHARES, &artifact).await;
    for link in &links {
        let (status, page) = open(&dirs, link);
        assert!(
            status == 200 && page.contains("<title>Page</title>"),
            "{page}"
        );
    }
    drop(client);
    host.stop(HostStopReason::Stop).await;

    let again = config(&dirs, &agent);
    let endpoint = again.endpoint.clone();
    let host = RunningHost::start(again);
    let mut client = TestClient::connect(&endpoint, &[]).await;
    assert_eq!(links_of(&mut client, SHARES, &artifact).await, links);
    let [tailnet, public] = links;
    assert_eq!(open(&dirs, &tailnet).0, 200);
    // Each opens only what is shared for it.
    let id = |link: &str| {
        link.trim_end_matches('/')
            .rsplit_once('/')
            .unwrap()
            .1
            .to_owned()
    };
    assert_eq!(
        open(&dirs, &tailnet.replace(&id(&tailnet), &id(&public))).0,
        404
    );
    client
        .request::<ArtifactsShare>(&share(false, Some(true)))
        .await
        .unwrap();
    assert_eq!(listed(&dirs)["Foreground"].as_object().unwrap().len(), 1);
    assert_eq!(open(&dirs, &tailnet).0, 200);
    client
        .request::<ArtifactsShare>(&share(false, None))
        .await
        .unwrap();
    assert_eq!(listed(&dirs)["Foreground"], Value::Null);
    drop(client);
    host.stop(HostStopReason::Stop).await;
}
