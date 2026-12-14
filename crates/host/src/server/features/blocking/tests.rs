//! A blocking route answers later and runs its work off the routing task,
//! an ordered one takes effect in the order it was routed, the first change
//! held until the test lets it go, and a keyed one in that order for each
//! thing it changes and side by side for different things.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use floti_protocol::channel::{Routed, Router, from_payload};
use floti_protocol::channels::workspace::RefreshGit;
use floti_protocol::message::Request;
use floti_protocol::{CapabilitySet, Message, Payload};

use super::{BlockingRoutes, Keyed, Ordered};
use crate::server::CATALOGUE;
use crate::testkit::PATIENCE;
use crate::workspace::discovery::GitStates;

fn request(id: u64) -> Request {
    Request {
        id,
        channel: "git:refresh".to_owned(),
        payload: Payload::Null,
    }
}

/// The answer `routed` comes to, which must be one to wait for.
async fn answer(routed: Routed) -> Result<GitStates, String> {
    let Routed::Later(answer) = routed else {
        panic!("a blocking route answered at once, on the routing task");
    };
    match answer.await {
        Message::Response(response) => Ok(from_payload(&response.payload).unwrap()),
        Message::Error(error) => Err(error.message),
        other => panic!("answered {other:?}"),
    }
}

/// A gate the test opens: work waiting at it goes on once it is opened, and
/// gives up after [`PATIENCE`] saying so.
fn gate() -> (Sender<()>, Arc<Mutex<Receiver<()>>>) {
    let (open, wait) = mpsc::channel();
    (open, Arc::new(Mutex::new(wait)))
}

fn pass(gate: &Mutex<Receiver<()>>) -> Result<(), String> {
    gate.lock()
        .unwrap()
        .recv_timeout(PATIENCE)
        .map_err(|_| "the gate was never opened: the work ran while it was routed".to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocking_route_answers_later_and_runs_its_work_off_the_routing_task() {
    let (open, held) = gate();
    let ran_on: Arc<Mutex<Option<ThreadId>>> = Arc::default();
    let mut router = Router::new(&CATALOGUE, CapabilitySet::default());
    {
        let ran_on = Arc::clone(&ran_on);
        router.handle_blocking::<RefreshGit, _>(move |()| {
            let (held, ran_on) = (Arc::clone(&held), Arc::clone(&ran_on));
            move || {
                *ran_on.lock().unwrap() = Some(std::thread::current().id());
                pass(&held)?;
                Ok(GitStates::new())
            }
        });
    }

    // Routing returns while the work is still held at the gate.
    let routed = router.route(&request(1));
    assert!(matches!(routed, Routed::Later(_)));
    open.send(()).unwrap();
    assert_eq!(answer(routed).await, Ok(GitStates::new()));
    let ran_on = ran_on.lock().unwrap().expect("the work ran");
    assert_ne!(ran_on, std::thread::current().id());
}

/// A router serving `git:refresh` as an ordered change on `queue`: the first
/// request waits at `held`, and each records its number in `effects` when it
/// takes effect.
fn ordered_router<'a>(
    queue: &'a Ordered,
    held: Arc<Mutex<Receiver<()>>>,
    effects: &Arc<Mutex<Vec<u32>>>,
) -> Router<'a> {
    let mut router = Router::new(&CATALOGUE, CapabilitySet::default());
    let effects = Arc::clone(effects);
    let mut routed = 0;
    router.handle_ordered::<RefreshGit, _>(queue, move |()| {
        routed += 1;
        let number = routed;
        let (held, effects) = (Arc::clone(&held), Arc::clone(&effects));
        move || {
            if number == 1 {
                pass(&held)?;
            }
            effects.lock().unwrap().push(number);
            Ok(GitStates::new())
        }
    });
    router
}

/// Waits until `queue` has a change waiting for its turn.
async fn one_waiting(queue: &Ordered) {
    let deadline = Instant::now() + PATIENCE;
    while queue.waiting() == 0 {
        assert!(
            Instant::now() < deadline,
            "no change waited for its turn within {PATIENCE:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ordered_changes_take_effect_in_the_order_they_were_routed_though_the_first_is_slower() {
    let queue = Ordered::default();
    let (open, held) = gate();
    let effects: Arc<Mutex<Vec<u32>>> = Arc::default();
    let mut router = ordered_router(&queue, held, &effects);

    let first = router.route(&request(1));
    let second = router.route(&request(2));
    one_waiting(&queue).await;
    assert_eq!(*effects.lock().unwrap(), Vec::<u32>::new());

    open.send(()).unwrap();
    let (first, second) = tokio::join!(answer(first), answer(second));
    assert_eq!(
        (first, second),
        (Ok(GitStates::new()), Ok(GitStates::new()))
    );
    assert_eq!(*effects.lock().unwrap(), vec![1, 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ordered_change_whose_answer_nobody_waits_for_still_takes_effect_in_its_turn() {
    let queue = Ordered::default();
    let (open, held) = gate();
    let effects: Arc<Mutex<Vec<u32>>> = Arc::default();
    let mut router = ordered_router(&queue, held, &effects);

    // Its connection has gone: the answer is dropped, the change is not.
    drop(router.route(&request(1)));
    let second = router.route(&request(2));
    one_waiting(&queue).await;
    open.send(()).unwrap();
    assert_eq!(answer(second).await, Ok(GitStates::new()));
    assert_eq!(*effects.lock().unwrap(), vec![1, 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn keyed_changes_keep_their_order_per_key_and_run_side_by_side_across_keys() {
    let queue: Keyed<&'static str> = Keyed::default();
    let (open, held) = gate();
    let effects: Arc<Mutex<Vec<u32>>> = Arc::default();
    let mut router = Router::new(&CATALOGUE, CapabilitySet::default());
    {
        let effects = Arc::clone(&effects);
        let mut routed = 0;
        // 1 and 3 change "a", the first held; 2 changes "b"; 4 changes both.
        router.handle_keyed::<RefreshGit, _, _, _>(&queue, move |()| {
            routed += 1;
            let number = routed;
            let keys = match number {
                1 | 3 => vec!["a"],
                2 => vec!["b"],
                _ => vec!["a", "b", "a"],
            };
            let (held, effects) = (Arc::clone(&held), Arc::clone(&effects));
            (keys, move || {
                if number == 1 {
                    pass(&held)?;
                }
                effects.lock().unwrap().push(number);
                Ok(GitStates::new())
            })
        });
    }

    let first = router.route(&request(1));
    let second = router.route(&request(2));
    // "b" waits on nothing: it takes effect while "a" is held.
    assert_eq!(answer(second).await, Ok(GitStates::new()));
    assert_eq!(*effects.lock().unwrap(), vec![2]);
    let third = router.route(&request(3));
    let fourth = router.route(&request(4));
    let deadline = Instant::now() + PATIENCE;
    while queue.waiting() < 2 {
        assert!(
            Instant::now() < deadline,
            "the changes to \"a\" did not wait within {PATIENCE:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(*effects.lock().unwrap(), vec![2]);

    open.send(()).unwrap();
    let (first, third, fourth) = tokio::join!(answer(first), answer(third), answer(fourth));
    assert_eq!(
        (first, third, fourth),
        (
            Ok(GitStates::new()),
            Ok(GitStates::new()),
            Ok(GitStates::new())
        )
    );
    assert_eq!(*effects.lock().unwrap(), vec![2, 1, 3, 4]);
}
