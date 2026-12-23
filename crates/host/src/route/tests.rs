//! What the host tells of its address. No test here waits, so the endpoint an
//! address asks for is never opened: `tests/it/route.rs` connects to one.

use floti_protocol::channels::route::RouteAddress;

use super::*;
use crate::testkit::TestDirs;
use crate::workspace::settings::defaults;

struct World {
    route: Route,
    told: Arc<Mutex<Vec<RouteState>>>,
    file: PathBuf,
    _dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let file = dirs.data.join(ROUTE_KEY_FILE);
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&told);
        Self {
            route: Route::new(
                file.clone(),
                Box::new(move |state| lock(&heard).push(state.clone())),
            ),
            told,
            file,
            _dirs: dirs,
        }
    }

    /// Every state told since the last look.
    fn told(&self) -> Vec<RouteState> {
        std::mem::take(&mut *lock(&self.told))
    }

    fn turn(&self, on: bool) -> Option<RouteAddress> {
        self.follow(&HostSettings {
            reach_anywhere: on,
            ..defaults()
        })
    }

    /// The address of the one state told as `settings` are followed.
    fn follow(&self, settings: &HostSettings) -> Option<RouteAddress> {
        self.route.follow(settings);
        let told = self.told();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].problem, None);
        told[0].address.clone()
    }
}

#[tokio::test]
async fn a_host_never_turned_on_makes_keeps_and_opens_nothing() {
    let world = World::new();
    world.route.follow(&defaults());
    assert!(world.told().is_empty());
    assert!(!world.file.exists());
    assert!(lock(&world.route.shared.serving).is_none());
    let refused = world.route.new_address().unwrap_err().to_string();
    assert!(refused.contains("not set to be reached"), "{refused}");
    assert!(!world.file.exists());
}

#[tokio::test]
async fn the_address_stays_through_off_and_on_and_a_restart_and_a_new_one_keeps_the_key() {
    let world = World::new();
    let first = world.turn(true).unwrap();
    assert!(first.relays.len() > 1, "every relay it may be joined to");
    assert_eq!(world.turn(false), None);
    assert_eq!(world.turn(true).as_ref(), Some(&first));

    let restarted = Route::new(world.file.clone(), Box::new(|_| {}));
    restarted.follow(&HostSettings {
        reach_anywhere: true,
        ..defaults()
    });
    assert_eq!(
        lock(&restarted.shared.now).state.address,
        Some(first.clone())
    );

    let state = world.route.new_address().unwrap();
    assert_eq!(world.told(), vec![state.clone()]);
    let next = state.address.unwrap();
    assert!(next.key == first.key && next.secret != first.secret);
    assert_eq!(world.turn(false), None);
    assert_eq!(world.turn(true), Some(next));
}

#[tokio::test]
async fn a_new_address_leaves_the_endpoint_as_joined_as_it_was() {
    let world = World::new();
    world.turn(true).unwrap();
    let Want::Address(address) = world.route.shared.want.borrow().clone() else {
        panic!("an address is wanted");
    };
    world.route.told(&address, true, None);
    let state = world.route.new_address().unwrap();
    assert!(state.joined);
    // What the endpoint says of itself still counts.
    world.route.told(&address, false, None);
    let last = world.told().pop().unwrap();
    assert!(!last.joined && last.address == state.address);
}

#[tokio::test]
async fn the_way_to_the_door_is_there_while_it_is_on_and_names_no_public_relay() {
    let world = World::new();
    let off = world.route.way_to_door().unwrap_err();
    assert!(off.contains("not set to be reached"), "{off}");
    let address = world.turn(true).unwrap();
    let (endpoint, relays) = world.route.way_to_door().unwrap();
    let hex: String = endpoint.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!((hex, relays), (address.key, Vec::new()));
    world.follow(&HostSettings {
        reach_anywhere: true,
        reach_relay: "https://relay.example".into(),
        ..defaults()
    });
    let (_, relays) = world.route.way_to_door().unwrap();
    assert_eq!(relays, ["https://relay.example"]);
}

#[tokio::test]
async fn a_relay_of_the_users_own_is_the_only_one_and_another_port_tells_nobody() {
    let world = World::new();
    let first = world.turn(true).unwrap();
    let own = HostSettings {
        reach_anywhere: true,
        reach_relay: "https://relay.example".into(),
        ..defaults()
    };
    let address = world.follow(&own).unwrap();
    assert_eq!(address.relays, ["https://relay.example"]);
    assert_eq!((&address.key, &address.secret), (&first.key, &first.secret));
    world.route.follow(&HostSettings {
        reach_ssh_port: 2222,
        ..own
    });
    assert!(world.told().is_empty());
    assert_eq!(world.route.shared.ssh_port.load(Ordering::SeqCst), 2222);
}

#[tokio::test]
async fn a_file_that_holds_no_address_is_said_until_a_new_one_replaces_it() {
    let world = World::new();
    std::fs::write(&world.file, b"not one").unwrap();
    world.route.follow(&HostSettings {
        reach_anywhere: true,
        ..defaults()
    });
    let told = world.told();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].address, None);
    assert!(
        told[0]
            .problem
            .as_ref()
            .unwrap()
            .contains("Make a new address")
    );

    let state = world.route.new_address().unwrap();
    assert!(state.address.is_some() && state.problem.is_none());
}
