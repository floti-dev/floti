//! The host reached from anywhere, end to end: a real host joined to a relay
//! on loopback, a phone's end that dials its address, and behind the host a
//! stand-in for this computer's SSH server that runs `floti connect` for each
//! connection it takes, as a login does.
//!
//! No test reaches a public relay: the relay is the host's own setting, and
//! iroh's server run here. What a phone must prove, and when it is cut off, is
//! `src/route/gate.rs`'s to show.

use std::net::Ipv4Addr;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

use floti_host::agent::AgentBackend;
use floti_host::client::ClientKeys;
use floti_host::fake_agent;
use floti_host::platform::folders::RUNTIME_DIR_VAR;
use floti_host::route::{Arrival, Door, Route, Serving, UNPROVEN_MAX};
use floti_host::server::{HostConfig, host_public_key, local_endpoint};
use floti_host::testkit::{FakeAgent, PATIENCE, RunningHost, TestClient, TestDirs};
use floti_host::workspace::settings::defaults;
use floti_protocol::Message;
use floti_protocol::channel::{EventChannel, from_payload};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::route::{
    RouteAddress, RouteNewAddress, RouteState, RouteStateChanged, RouteWire,
};
use floti_protocol::channels::sessions::SessionList;
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch, WriteSettings};
use floti_protocol::message::ClientKind;
use floti_route::testkit::{Relay, Strangers};
use floti_route::{DialError, RouteStream, Trying, dial, dial_host};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

/// The subscription each client follows the route on.
const ROUTE: u64 = 1;

/// This computer's SSH server, but for the login: every connection it takes is
/// `floti connect`'s standard input and output.
struct Sshd {
    port: u16,
    taken: mpsc::UnboundedReceiver<()>,
    serving: JoinHandle<()>,
}

impl Sshd {
    async fn start(dirs: &TestDirs) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let folders = dirs.folders();
        let connect = {
            let dirs = dirs.floti_command(env!("CARGO_BIN_EXE_floti"));
            let env: Vec<_> = dirs
                .get_envs()
                .map(|(name, value)| (name.to_owned(), value.map(ToOwned::to_owned)))
                .collect();
            move || {
                let mut command = Command::new(env!("CARGO_BIN_EXE_floti"));
                for (name, value) in &env {
                    match value {
                        Some(value) => command.env(name, value),
                        None => command.env_remove(name),
                    };
                }
                command
                    .env(RUNTIME_DIR_VAR, &folders.runtime)
                    .arg("connect");
                command
            }
        };
        let (take, taken) = mpsc::unbounded_channel();
        let serving = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let _ = take.send(());
                tokio::spawn(login(stream, connect()));
            }
        });
        Self {
            port,
            taken,
            serving,
        }
    }

    /// How many connections it has taken since the last look.
    fn taken(&mut self) -> usize {
        std::iter::from_fn(|| self.taken.try_recv().ok()).count()
    }

    /// [`Self::taken`], once it has taken `count`: a dial can be answered
    /// before its connection here is counted.
    async fn takes(&mut self, count: usize) -> usize {
        let all = async {
            for _ in 0..count {
                self.taken.recv().await.expect("it is serving");
            }
        };
        tokio::time::timeout(PATIENCE, all)
            .await
            .expect("the connections are taken");
        count + self.taken()
    }
}

async fn login(stream: TcpStream, command: Command) {
    let mut child = tokio::process::Command::from(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("run floti connect");
    let (mut read, mut write) = stream.into_split();
    let (mut to, mut from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    tokio::select! {
        _ = tokio::io::copy(&mut read, &mut to) => {}
        _ = tokio::io::copy(&mut from, &mut write) => {}
    }
}

/// A host to be reached from anywhere, and a client beside it that follows how.
struct World {
    client: TestClient,
    state: RouteState,
    sshd: Sshd,
    host: RunningHost,
    relay: Relay,
    /// Each in place until the host that uses it has stopped.
    _agent: FakeAgent,
    dirs: TestDirs,
}

impl World {
    /// With the setting on, and the host joined to its relay.
    async fn start() -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let sshd = Sshd::start(&dirs).await;
        let relay = Relay::start().await;
        let (host, client, state) = Self::host(&dirs, &agent).await;
        assert_eq!(state, RouteState::default(), "off until it is turned on");
        let mut world = Self {
            client,
            state,
            sshd,
            host,
            relay,
            _agent: agent,
            dirs,
        };
        world
            .set(HostSettingsPatch {
                reach_anywhere: Some(true),
                reach_ssh_port: Some(world.sshd.port),
                reach_relay: Some(world.relay.url().to_owned()),
                ..HostSettingsPatch::default()
            })
            .await;
        world.joined().await;
        world
    }

    async fn host(dirs: &TestDirs, agent: &FakeAgent) -> (RunningHost, TestClient, RouteState) {
        let endpoint = local_endpoint(&dirs.folders());
        let host = RunningHost::start(HostConfig {
            run: Default::default(),
            folders: dirs.folders(),
            endpoint: endpoint.clone(),
            backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
            inherited_env: std::env::vars_os().collect(),
        });
        let mut client = TestClient::connect(&endpoint, &[]).await;
        let Message::Snapshot(snapshot) = client.subscribe_on(ROUTE, RouteStateChanged::NAME).await
        else {
            panic!("route:state starts with its state");
        };
        let state = from_payload(&snapshot.state).unwrap();
        (host, client, state)
    }

    async fn set(&mut self, patch: HostSettingsPatch) {
        self.client
            .request::<WriteSettings>(&patch)
            .await
            .expect("change the settings");
    }

    /// Follows the state until it is one `wanted` takes.
    async fn until(&mut self, wanted: impl Fn(&RouteState) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !wanted(&self.state) {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.client.next(left).await {
                Some(Message::Event(event)) if event.subscription == ROUTE => {
                    self.state = from_payload(&event.payload).unwrap();
                }
                Some(_) => {}
                None => panic!("the route stays at {:?}", self.state),
            }
        }
    }

    async fn joined(&mut self) {
        self.until(|state| state.joined && state.address.is_some())
            .await;
    }

    fn address(&self) -> RouteAddress {
        self.state.address.clone().expect("an address")
    }

    async fn dial(&self, address: &RouteAddress) -> Result<RouteStream, DialError> {
        tokio::time::timeout(PATIENCE, dial(address, Trying::default()))
            .await
            .expect("the dial comes to something")
    }
}

/// Whether the host has ended what `stream` carries. What it was still sending
/// is read first.
async fn ends(stream: &mut RouteStream) {
    let read = async {
        let mut rest = Vec::new();
        let _ = stream.read_to_end(&mut rest).await;
    };
    tokio::time::timeout(PATIENCE, read)
        .await
        .expect("the stream ends");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_talks_to_the_host_through_a_relay_and_who_lacks_the_secret_reaches_nothing() {
    let mut world = World::start().await;
    let address = world.address();
    assert_eq!(address.relays, [world.relay.url()]);

    // The key alone, which others may know, is not enough to reach SSH.
    let guessed = RouteAddress {
        secret: "0".repeat(64),
        ..address.clone()
    };
    let refused = world.dial(&guessed).await.map(drop);
    assert_eq!(refused, Err(DialError::Refused));
    assert_eq!(world.sshd.taken(), 0, "nothing was connected to");

    let stream = world.dial(&address).await.map_err(|err| err.to_string());
    let mut keys = ClientKeys::open(&world.dirs.folder("a phone")).unwrap();
    keys.pin_host(host_public_key(&world.dirs.data).unwrap().unwrap())
        .unwrap();
    let mut phone = keys
        .connect_over(Box::pin(stream.unwrap()), "the route")
        .await
        .expect("the host proves its key across the route");
    phone
        .say_hello("a phone", ClientKind::Phone)
        .await
        .expect("welcomed");
    let listed = phone.request::<SessionList>(1, &()).await.unwrap();
    assert!(listed.expect("sessions listed").is_empty());
    assert_eq!(world.sshd.taken(), 1);
    phone.close().await;

    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn callers_who_say_nothing_do_not_keep_a_phone_out() {
    let mut world = World::start().await;
    let address = world.address();
    let strangers = Strangers::come(&address, RouteWire::PROTOCOL, UNPROVEN_MAX).await;
    let reached = world.dial(&address).await;
    assert_eq!(reached.as_ref().map(|_| ()), Ok(()));
    // The one who had been there longest made room.
    tokio::time::timeout(PATIENCE, strangers.connections[0].closed())
        .await
        .expect("the first stranger is let go");
    assert_eq!(world.sshd.takes(1).await, 1);
    drop(reached);
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_address_and_turning_it_off_end_what_was_carried_and_a_restart_keeps_the_address() {
    let mut world = World::start().await;
    let first = world.address();
    let mut before = world.dial(&first).await.map_err(|e| e.to_string()).unwrap();

    let answered = world.client.request::<RouteNewAddress>(&()).await.unwrap();
    let next = answered.address.expect("a new address");
    assert!(next.key == first.key && next.secret != first.secret);
    assert!(answered.joined, "the endpoint stays");
    world
        .until(|state| state.joined && state.address.as_ref() == Some(&next))
        .await;
    ends(&mut before).await;
    let refused = world.dial(&first).await.map(drop);
    assert_eq!(refused, Err(DialError::Refused));
    let mut now = world.dial(&next).await.map_err(|e| e.to_string()).unwrap();

    let turn = |on| HostSettingsPatch {
        reach_anywhere: Some(on),
        ..HostSettingsPatch::default()
    };
    world.set(turn(false)).await;
    world.until(|state| state.address.is_none()).await;
    ends(&mut now).await;
    world.set(turn(true)).await;
    world.joined().await;
    assert_eq!(world.address(), next);

    let World {
        host,
        client,
        sshd,
        relay,
        _agent: agent,
        dirs,
        ..
    } = world;
    drop(client);
    host.stop(HostStopReason::Stop).await;
    let (host, client, state) = World::host(&dirs, &agent).await;
    let mut world = World {
        client,
        state,
        sshd,
        host,
        relay,
        _agent: agent,
        dirs,
    };
    world.joined().await;
    assert_eq!(world.address(), next);
    let again = world.dial(&next).await.map(drop);
    assert_eq!(again, Ok(()));

    // The three that had the address of their time, and nobody else.
    assert_eq!(world.sshd.takes(3).await, 3);

    // A computer whose SSH server is off says so rather than nothing.
    world.sshd.serving.abort();
    let _ = (&mut world.sshd.serving).await;
    let refused = world.dial(&next).await.map(drop);
    assert_eq!(refused, Err(DialError::NoSsh));
    world.host.stop(HostStopReason::Stop).await;
}

/// Lets everybody in, says goodbye and is done, all in one go.
struct Goodbye;

impl Door for Goodbye {
    fn serve(&self, arrival: Arrival) -> Serving {
        Box::pin(async move {
            let Arrival {
                mut stream,
                mut entrance,
                ..
            } = arrival;
            let room = entrance.room().expect("room for one");
            let (_stays, removed) = oneshot::channel();
            entrance.open(room, removed);
            stream.write_all(b"bye").await.unwrap();
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn who_is_gone_as_they_are_let_in_is_still_told_all_and_a_closed_door_takes_nobody() {
    let dirs = TestDirs::new();
    let relay = Relay::start().await;
    let (tell, mut told) = watch::channel(false);
    let route = Route::new(
        dirs.data.join("route.key"),
        Box::new(move |state| {
            tell.send_replace(state.joined);
        }),
    );
    route.open_door(Arc::new(Goodbye));
    route.follow(&HostSettings {
        reach_anywhere: true,
        reach_relay: relay.url().to_owned(),
        ..defaults()
    });
    let joined = tokio::time::timeout(PATIENCE, told.wait_for(|joined| *joined));
    joined.await.expect("it joins its relay").unwrap();
    let (endpoint, relays) = route.way_to_door().unwrap();
    let heard = async || {
        let mut heard = Vec::new();
        let coming = async {
            if let Ok(mut stream) = dial_host(&endpoint, &relays, None, Trying::default()).await {
                // It ends by the stream's end or its connection's.
                let _ = stream.read_to_end(&mut heard).await;
            }
        };
        tokio::time::timeout(PATIENCE, coming)
            .await
            .expect("it ends");
        heard
    };
    assert_eq!(heard().await, b"bye");
    route.close_door();
    assert_eq!(heard().await, b"");
    route.stop().await;
}
