//! A phone added by a code, end to end: a real host joined to a relay on
//! loopback, a client beside it that shows the code, and the phone's end,
//! which dials the host's own door.
//!
//! Who is let in and until when is `src/phones/tests.rs`'s to show, and what
//! somebody there must say first `src/route/gate.rs`'s. No test reaches a
//! public relay.

use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use floti_host::agent::AgentBackend;
use floti_host::agent_cli::{SESSIONS_URL_VAR, TOKEN_VAR, URL_VAR};
use floti_host::client::{ClientError, ClientKeys, Connection};
use floti_host::fake_agent;
use floti_host::phones::PHONES_FILE;
use floti_host::platform::computer_name::{self, ComputerName};
use floti_host::push::PUSH_PHONES_FILE;
use floti_host::route::UNPROVEN_MAX;
use floti_host::server::{HostConfig, Occupancy, local_endpoint};
use floti_host::session::{LAUNCH_DIR_ENV, SESSION_ENV};
use floti_host::testkit::{
    FakeAgent, PATIENCE, RunningHost, TestClient, TestDirs, eventually, run_floti,
};
use floti_protocol::channel::{EventChannel, from_payload, to_payload};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::phones::{
    AddedPhone, PhonesChanged, PhonesCode, PhonesRemove, RemovePhone,
};
use floti_protocol::channels::push::{PushAddress, PushRegister, PushRegistration};
use floti_protocol::channels::route::{HostWire, RouteNewAddress, RouteState, RouteStateChanged};
use floti_protocol::channels::sessions::{
    PtermOpen, PtermOpenRequest, PtermStreamOpen, SessionList,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};
use floti_protocol::noise::KeyPair;
use floti_protocol::phone_code::PhoneCode;
use floti_protocol::{Bytes, Message};
use floti_route::testkit::{Relay, Strangers};
use floti_route::{Closing, DoorRefusal, Trying, dial_host};
use tokio::sync::watch;

/// The subscriptions of the client beside the host.
const ROUTE: u64 = 1;
const PHONES: u64 = 2;

struct World {
    client: TestClient,
    route: RouteState,
    phones: Vec<AddedPhone>,
    occupancy: watch::Receiver<Occupancy>,
    host: RunningHost,
    _relay: Relay,
    /// In place until the host that uses it has stopped.
    _agent: FakeAgent,
    dirs: TestDirs,
}

/// A phone, with its key and the host it pinned in a folder of its own.
struct Phone {
    keys: ClientKeys,
    name: &'static str,
    /// What it reaches the host by: the code it was shown.
    code: PhoneCode,
}

impl Phone {
    fn new(dirs: &TestDirs, name: &'static str, code: &PhoneCode) -> Self {
        let mut keys = ClientKeys::open(&dirs.folder(name)).unwrap();
        keys.pin_host(code.host).unwrap();
        Self {
            keys,
            name,
            code: code.clone(),
        }
    }

    /// Comes to the host's door, with the code's secret or without it: its
    /// handshake, and how its connection ends.
    async fn comes(&self, coded: bool) -> (Result<Connection, ClientError>, Closing) {
        let PhoneCode {
            endpoint,
            relays,
            secret,
            ..
        } = &self.code;
        let dialled = dial_host(endpoint, relays, coded.then_some(secret), Trying::default());
        let stream = tokio::time::timeout(PATIENCE, dialled)
            .await
            .expect("the dial comes to something")
            .map_err(|err| err.to_string())
            .unwrap();
        let closing = stream.closing();
        let connected = self.keys.connect_over(Box::pin(stream), "the door").await;
        (connected, closing)
    }

    async fn gets_in(&self, coded: bool) -> (TestClient, Closing) {
        let (connected, closing) = self.comes(coded).await;
        let connection = connected.unwrap_or_else(|err| panic!("{err}: {:?}", closing.refusal()));
        let client = TestClient::over_named(connection, Some(self.name), &[]).await;
        (client, closing)
    }

    /// Why it is not let in, before the host has answered its handshake.
    async fn refused(&self, coded: bool) -> Option<DoorRefusal> {
        let (connected, closing) = self.comes(coded).await;
        assert!(connected.is_err(), "the host answered");
        closing.refusal()
    }
}

impl World {
    async fn start() -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let relay = Relay::start().await;
        let endpoint = local_endpoint(&dirs.folders());
        let config = HostConfig {
            run: Default::default(),
            folders: dirs.folders(),
            endpoint: endpoint.clone(),
            backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
            inherited_env: inherited_env(&dirs),
        };
        let (host, occupancy) = RunningHost::start_with(config, |host| host.occupancy());
        let mut client = TestClient::connect(&endpoint, &[]).await;
        for (subscription, channel) in [
            (ROUTE, RouteStateChanged::NAME),
            (PHONES, PhonesChanged::NAME),
        ] {
            let Message::Snapshot(_) = client.subscribe_on(subscription, channel).await else {
                panic!("{channel} starts with its state");
            };
        }
        let mut world = Self {
            client,
            route: RouteState::default(),
            phones: Vec::new(),
            occupancy,
            host,
            _relay: relay,
            _agent: agent,
            dirs,
        };
        let relay = world._relay.url().to_owned();
        world
            .set(HostSettingsPatch {
                reach_relay: Some(relay),
                ..HostSettingsPatch::default()
            })
            .await;
        world
    }

    async fn set(&mut self, patch: HostSettingsPatch) {
        let written = self.client.request::<WriteSettings>(&patch).await;
        written.expect("change the settings");
    }

    /// Follows the route and the list until they are what `wanted` takes.
    async fn until(&mut self, wanted: impl Fn(&RouteState, &[AddedPhone]) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !wanted(&self.route, &self.phones) {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.client.next(left).await {
                Some(Message::Event(event)) if event.subscription == ROUTE => {
                    self.route = from_payload(&event.payload).unwrap();
                }
                Some(Message::Event(event)) if event.subscription == PHONES => {
                    self.phones = from_payload(&event.payload).unwrap();
                }
                Some(_) => {}
                None => panic!("it stays at {:?} and {:?}", self.route.joined, self.phones),
            }
        }
    }

    /// Until the list is these phones, each connected or not.
    async fn until_listed(&mut self, wanted: &[(&str, bool)]) {
        self.until(|_, phones| {
            let now = phones.iter().map(|p| (p.name.as_str(), p.connected));
            now.eq(wanted.iter().copied())
        })
        .await;
    }

    /// The code the client beside the host is shown, once a phone can come
    /// with it.
    async fn code(&mut self) -> PhoneCode {
        let shown = self.client.request::<PhonesCode>(&()).await.unwrap();
        self.until(|route, _| route.joined).await;
        assert!(shown.rows.len() > 40);
        PhoneCode::parse(&shown.text).expect("a code")
    }

    async fn turn(&mut self, on: bool) {
        self.set(HostSettingsPatch {
            reach_anywhere: Some(on),
            ..HostSettingsPatch::default()
        })
        .await;
        self.until(|route, _| route.joined == on && route.address.is_some() == on)
            .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_lets_one_phone_in_which_then_comes_back_without_it_and_nobody_else_gets_in() {
    let mut world = World::start().await;
    // Asking turned the setting on.
    let code = world.code().await;
    assert_eq!(code.relays, [world._relay.url()]);
    let pixel = Phone::new(&world.dirs, "Pixel", &code);
    let other = Phone::new(&world.dirs, "Other", &code);
    assert_eq!(pixel.refused(false).await, Some(DoorRefusal::NotLetIn));

    let (mut inside, _) = pixel.gets_in(true).await;
    assert!(inside.welcome.away);
    assert_eq!(inside.welcome.computer, computer_name::Native.read());
    assert!(inside.request::<SessionList>(&()).await.unwrap().is_empty());
    world.until_listed(&[("Pixel", true)]).await;
    assert_eq!(
        Some(&world.phones[0].id),
        inside.welcome.device.as_ref(),
        "by its key"
    );
    assert_eq!(other.refused(true).await, Some(DoorRefusal::CodeSpent));
    assert_eq!(other.refused(false).await, Some(DoorRefusal::NotLetIn));

    drop(inside);
    world.until_listed(&[("Pixel", false)]).await;
    drop(pixel.gets_in(false).await);

    // Those who come and say nothing keep nobody out.
    let address = world.route.address.clone().unwrap();
    let strangers = Strangers::come(&address, HostWire::PROTOCOL, UNPROVEN_MAX).await;
    drop(pixel.gets_in(false).await);
    drop(strangers);

    // A code goes with the connection that asked for it.
    let endpoint = local_endpoint(&world.dirs.folders());
    let mut asker = TestClient::connect_device(&endpoint, &KeyPair::generate().unwrap(), &[]).await;
    let shown = asker.request::<PhonesCode>(&()).await.unwrap();
    let late = Phone::new(&world.dirs, "Late", &PhoneCode::parse(&shown.text).unwrap());
    drop(asker);
    let alone = world.occupancy.wait_for(|now| now.clients == 1);
    tokio::time::timeout(PATIENCE, alone)
        .await
        .expect("the asker has gone")
        .unwrap();
    assert_eq!(late.refused(true).await, Some(DoorRefusal::CodeSpent));
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phone_is_put_out_at_once_and_kept_out_and_told_of_nothing_more() {
    let mut world = World::start().await;
    let code = world.code().await;
    let pixel = Phone::new(&world.dirs, "Pixel", &code);
    let (mut inside, closing) = pixel.gets_in(true).await;
    let registered = inside
        .request::<PushRegister>(&PushRegistration {
            address: PushAddress {
                kind: "test".into(),
                value: "nowhere".into(),
            },
            key: Bytes(vec![7; 32]),
        })
        .await;
    registered.expect("registered");
    let push = world.dirs.data.join(PUSH_PHONES_FILE);
    let key = pixel.keys.device_key().to_hex();
    let told = |file: &std::path::Path| std::fs::read_to_string(file).unwrap().contains(&key);
    assert!(told(&push));
    // One that has got in and not said a word since.
    let (early, early_closing) = pixel.comes(false).await;
    let mut early = early.expect("let in");
    world.until_listed(&[("Pixel", true)]).await;

    let id = world.phones[0].id.clone();
    let phone = RemovePhone { id };
    let removed = world.client.request::<PhonesRemove>(&phone).await;
    removed.expect("removed");
    assert!(inside.wait_closed(PATIENCE).await);
    let ended = tokio::time::timeout(PATIENCE, early.next()).await;
    assert!(!matches!(ended.expect("it ends"), Ok(Some(_))));
    assert_eq!(closing.refusal(), Some(DoorRefusal::NotLetIn));
    assert_eq!(early_closing.refusal(), Some(DoorRefusal::NotLetIn));
    world.until_listed(&[]).await;
    assert_eq!(pixel.refused(false).await, Some(DoorRefusal::NotLetIn));
    assert_eq!(pixel.refused(true).await, Some(DoorRefusal::CodeSpent));
    eventually("its notifications are forgotten", || {
        (!told(&push)).then_some(())
    })
    .await;
    assert!(!told(&world.dirs.data.join(PHONES_FILE)));
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_added_phone_gets_in_after_off_and_on_and_after_a_new_address() {
    let mut world = World::start().await;
    let code = world.code().await;
    let pixel = Phone::new(&world.dirs, "Pixel", &code);
    let (mut inside, closing) = pixel.gets_in(true).await;

    // A new address leaves it where it is.
    let next = world.client.request::<RouteNewAddress>(&()).await.unwrap();
    assert!(next.joined && next.address != world.route.address);
    inside.request::<SessionList>(&()).await.unwrap();
    drop(pixel.gets_in(false).await);

    world.turn(false).await;
    assert!(inside.wait_closed(PATIENCE).await);
    assert_eq!(closing.refusal(), None, "it may try again");
    world.turn(true).await;
    drop(pixel.gets_in(false).await);
    world.host.stop(HostStopReason::Stop).await;
}

/// What the host's sessions and terminals inherit: this test's own folders,
/// `floti` on `PATH`, and the mark of a session the host was started in.
fn inherited_env(dirs: &TestDirs) -> Vec<(OsString, OsString)> {
    let floti = Path::new(env!("CARGO_BIN_EXE_floti"));
    let own = dirs.floti_command(floti);
    let mut env: Vec<(OsString, OsString)> = (own.get_envs())
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
        .map(|(name, value)| {
            if name != "PATH" {
                return (name, value);
            }
            let first = floti.parent().unwrap().to_owned();
            let all = std::iter::once(first).chain(std::env::split_paths(&value));
            (name, std::env::join_paths(all).unwrap())
        })
        .collect();
    let set = |name: &OsString| env.iter().any(|(own, _)| own.eq_ignore_ascii_case(name));
    let rest: Vec<_> = std::env::vars_os().filter(|(name, _)| !set(name)).collect();
    env.extend(rest);
    env.push((SESSION_ENV.into(), "outside".into()));
    env
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_terminal_may_run_floti_phone() {
    let world = World::start().await;
    let endpoint = local_endpoint(&world.dirs.folders());
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let opened = client
        .request::<PtermOpen>(&PtermOpenRequest {
            path: world.dirs.folder("a project").display().to_string(),
            cols: 120,
            rows: 24,
            shell: None,
            separate: false,
        })
        .await
        .unwrap();
    assert_eq!(opened.problem, None);
    let stream = to_payload(&PtermStreamOpen {
        id: opened.id,
        watch: false,
        follow: None,
    })
    .unwrap();
    client.open_on(11, "pterm:data", stream).await;
    client.type_into(11, b"floti phone remove nobody\r").await;
    client
        .read_stream_until(11, |bytes| {
            let said = String::from_utf8_lossy(bytes);
            assert!(!said.contains("agent's session"), "{said}");
            said.contains("no phone is called nobody")
        })
        .await;
    world.host.stop(HostStopReason::Stop).await;
}

/// `floti phone` with `args`, in a terminal of the user's own.
fn floti_phone(dirs: &TestDirs, args: &[&str]) -> Command {
    let mut command = dirs.floti_command(env!("CARGO_BIN_EXE_floti"));
    for name in [
        SESSION_ENV,
        LAUNCH_DIR_ENV,
        TOKEN_VAR,
        URL_VAR,
        SESSIONS_URL_VAR,
    ] {
        command.env_remove(name);
    }
    command.arg("phone").args(args);
    command
}

#[tokio::test(flavor = "multi_thread")]
async fn floti_phone_adds_lists_and_removes_a_phone_and_not_from_an_agents_session() {
    let mut world = World::start().await;
    let mut inside = floti_phone(&world.dirs, &["add"]);
    inside.env(SESSION_ENV, "1");
    let refused = run_floti(inside).await;
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("agent's session"));

    let mut adding = floti_phone(&world.dirs, &["add"]).spawn().unwrap();
    let mut said = BufReader::new(adding.stdout.take().unwrap()).lines();
    let (text, said) = tokio::task::spawn_blocking(move || {
        let text = said.find_map(|line| line.ok().filter(|line| line.starts_with("floti:")));
        (text.expect("the code as text"), said)
    })
    .await
    .unwrap();
    world.until(|route, _| route.joined).await;
    let code = PhoneCode::parse(&text).unwrap();
    let (_inside, _) = Phone::new(&world.dirs, "Pixel", &code).gets_in(true).await;
    let rest = tokio::task::spawn_blocking(move || {
        let rest: Vec<String> = said.map_while(Result::ok).collect();
        (rest, adding.wait().unwrap())
    });
    let (rest, status) = tokio::time::timeout(PATIENCE, rest)
        .await
        .expect("it ends")
        .unwrap();
    assert!(status.success());
    assert_eq!(rest.last().map(String::as_str), Some("Added Pixel."));

    let listed = run_floti(floti_phone(&world.dirs, &["list"])).await;
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(
        listed.contains("Pixel") && listed.contains("Connected"),
        "{listed}"
    );
    let removed = run_floti(floti_phone(&world.dirs, &["remove", "pixel"])).await;
    assert_eq!(String::from_utf8_lossy(&removed.stdout), "Removed Pixel.\n");
    world.until_listed(&[]).await;
    world.host.stop(HostStopReason::Stop).await;
}
