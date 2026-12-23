//! The watch against a real host: what the app and it share, and what it
//! tells. What is told when is `watch::rules`'s, and tested there.

use std::sync::Arc;

use floti_mobile_core::watch::{Host, Kind, Note, Phone as WatchedPhone, Plan, Watch};
use floti_mobile_core::{
    ConnectOptions, Connection, ConnectionListener, ConnectionState, Pins, SshSigner,
    held_connection,
};
use tokio::sync::{Mutex, MutexGuard};

use super::support::World;
use super::{Followed, Phone, Tells, Told};

/// There is one registry and one app in front of it, in a process as on a
/// phone.
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

const HOST: &str = "studio";

#[derive(Debug, PartialEq)]
enum Shown {
    Note(Kind, String, String),
    Standing(String),
}

impl WatchedPhone for Tells<Shown> {
    fn post(&self, note: Note) {
        let _ = self.tell(Shown::Note(note.kind, note.title, note.body));
    }

    fn take_down(&self, _host: &str, _session: u64) {}

    fn standing(&self, text: &str) {
        let _ = self.tell(Shown::Standing(text.to_owned()));
    }

    fn awake(&self, _awake: bool) {}
}

/// A phone whose app is connected to a host, with the watch beside it.
struct Watched {
    world: World,
    phone: Phone,
    pins: Pins,
    watch: Watch,
    shown: Told<Shown>,
    app: Arc<Connection>,
    app_told: Told<ConnectionState>,
    _alone: MutexGuard<'static, ()>,
}

impl Watched {
    async fn start() -> Self {
        let alone = ONE_AT_A_TIME.lock().await;
        let world = World::start(0).await;
        let phone = Phone::new(1);
        phone.install_on(&world);
        let marks = world.authorized_keys().with_file_name("marks.json");
        let (shows, shown) = Tells::new();
        let signer = Arc::clone(&phone.keystore) as Arc<dyn SshSigner>;
        let watch = Watch::start(shows, signer, marks);
        watch.front(true);
        let (app, app_told) = phone.connection_with(ConnectOptions {
            host_id: Some(HOST.to_owned()),
            ..phone.options(world.ssh().port(), Pins::default())
        });
        let pins = app.connect().await.unwrap().pins;
        Self {
            world,
            phone,
            pins,
            watch,
            shown,
            app,
            app_told,
            _alone: alone,
        }
    }

    fn switch_on(&self) {
        self.watch.plan(Some(Plan {
            ssh_public_point: self.phone.public_point(),
            device_key: self.phone.device_key.clone(),
            capabilities: Vec::new(),
            hosts: vec![Host {
                id: HOST.to_owned(),
                name: HOST.to_owned(),
                host: "127.0.0.1".to_owned(),
                port: self.world.ssh().port(),
                user: "me".to_owned(),
                ssh_host_key: self.pins.ssh_host_key.clone().unwrap(),
                floti_host_key: self.pins.floti_host_key.clone().unwrap(),
                floti_path: None,
                route: None,
            }],
        }));
    }

    async fn stands(&mut self, text: &str) {
        let stands = |shown: &Shown| matches!(shown, Shown::Standing(now) if now == text);
        self.shown.until(|shown| stands(shown).then_some(())).await;
    }

    async fn next_note(&mut self) -> (Kind, String, String) {
        self.shown
            .until(|shown| match shown {
                Shown::Note(kind, title, body) => Some((*kind, title.clone(), body.clone())),
                _ => None,
            })
            .await
    }
}

async fn ended(states: &mut Told<ConnectionState>) {
    let closed = |state: &ConnectionState| matches!(state, ConnectionState::Closed { .. });
    states.until(|state| closed(state).then_some(())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_watch_goes_on_with_the_apps_connection_and_the_app_with_the_watchs() {
    let mut watched = Watched::start().await;
    let session = watched.world.start_named("shop", Some("checkout")).await;
    let other = watched.world.start_named("app", Some("release")).await;
    watched.switch_on();
    watched.stands("Watching 1 computer").await;
    watched.watch.front(false);
    watched.world.say(&session, "/wait").await;
    let (kind, title, _) = watched.next_note().await;
    assert_eq!(
        (kind, title.as_str()),
        (Kind::NeedsYou, "checkout needs you")
    );
    assert!(watched.app.is_open());

    // The app's connection dies with the app behind: the watch makes the next.
    watched.app.close().await;
    ended(&mut watched.app_told).await;
    watched.stands("Reconnecting").await;
    watched.stands("Watching 1 computer").await;
    watched.world.say(&other, "/wait").await;
    let (_, title, _) = watched.next_note().await;
    assert_eq!(title, "release needs you");

    watched.watch.front(true);
    let (listener, _told) = Tells::<ConnectionState>::new();
    let listener = listener as Arc<dyn ConnectionListener>;
    let held = held_connection(HOST.to_owned(), listener).expect("the watch's connection");
    assert_eq!(held.connected().unwrap().pins, watched.pins);
    assert!(held.probe(10_000).await);

    // Switched off, going behind changes nothing: the app is still told.
    watched.watch.plan(None);
    watched.watch.front(false);
    let (listener, mut activity) = Tells::new();
    held.subscribe("session:activity".to_owned(), None, listener)
        .unwrap();
    let snapshot = |told: &Followed| matches!(told, Followed::Snapshot(_)).then_some(());
    activity.until(snapshot).await;
    assert!(held.is_open());
    watched.world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_watch_starts_no_host_and_tries_again_when_it_is_woken() {
    let mut watched = Watched::start().await;
    watched.switch_on();
    watched.stands("Watching 1 computer").await;
    watched.watch.front(false);
    watched.world.stop_host().await;
    watched.stands("Reconnecting").await;
    // It asked, was told that none runs, and left it at that.
    watched.world.ssh().asked("update-stop --ask", 1).await;
    watched.watch.network(true);
    watched.world.ssh().asked("update-stop --ask", 2).await;
    assert_eq!(watched.world.ssh().times_asked("connect"), 1);
    watched.world.stop().await;
}
