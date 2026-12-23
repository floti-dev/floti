//! Reaching the server over TCP. A phone's way to it can take many seconds to
//! wake, as a VPN's does, and what was sent before then is lost. So a try is
//! begun each second beside the ones before it, and the first to connect is
//! taken. Nothing is sent on the others, which are closed at once.
//!
//! It goes on until it is dropped: how long that may take is its caller's.

use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use tokio::net::{TcpStream, lookup_host};
use tokio::time::{Interval, MissedTickBehavior, interval};

use crate::steps::{Step, Steps};

/// How long after a try the next is begun.
const ANOTHER: Duration = Duration::from_secs(1);

/// The most tries open at once. The oldest goes for a new one.
const MOST_OPEN: usize = 5;

/// A connection to `host`, which may have several addresses. An error is what
/// the computer or the lookup answered; a way there that is not up is tried
/// again.
pub async fn reach(host: &str, port: u16, steps: &Steps) -> io::Result<TcpStream> {
    let lookup = || async move { Ok(lookup_host((host, port)).await?.collect()) };
    reach_by(lookup, TcpStream::connect, steps).await
}

async fn reach_by<S, L, C>(
    lookup: impl Fn() -> L,
    connect: impl Fn(SocketAddr) -> C,
    steps: &Steps,
) -> io::Result<S>
where
    L: Future<Output = io::Result<Vec<SocketAddr>>>,
    C: Future<Output = io::Result<S>>,
{
    steps.begin(Step::Lookup);
    let addresses = look_up(lookup).await?;
    steps.begin(Step::Tcp);
    first_to_connect(addresses, connect).await
}

/// The addresses the first lookup to answer gives. A lookup that is let go
/// still has its thread until the system's resolver gives up.
async fn look_up<L>(lookup: impl Fn() -> L) -> io::Result<Vec<SocketAddr>>
where
    L: Future<Output = io::Result<Vec<SocketAddr>>>,
{
    let mut tries = Tries::<(), L>::new();
    let mut each = every_second();
    loop {
        tokio::select! {
            biased;
            ((), found) = tries.next() => {
                let addresses = found?;
                if addresses.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "could not resolve to any address",
                    ));
                }
                return Ok(addresses);
            }
            _ = each.tick() => tries.begin((), &lookup),
        }
    }
}

/// The first connection made to any of `addresses`.
async fn first_to_connect<S, C>(
    mut addresses: Vec<SocketAddr>,
    connect: impl Fn(SocketAddr) -> C,
) -> io::Result<S>
where
    C: Future<Output = io::Result<S>>,
{
    let mut tries = Tries::<SocketAddr, C>::new();
    let mut each = every_second();
    let mut refused = None;
    loop {
        tokio::select! {
            biased;
            (address, ended) = tries.next() => {
                match ended {
                    Ok(connection) => return Ok(connection),
                    Err(error) if way_not_up(&error) => {}
                    // The others may still answer.
                    Err(error) => {
                        addresses.retain(|other| *other != address);
                        tries.let_go(address);
                        refused = Some(error);
                    }
                }
                // Once the computer has answered on one address, one with no
                // way to it is not waited for.
                if tries.is_empty() && let Some(error) = refused.take() {
                    return Err(error);
                }
            }
            _ = each.tick() => {
                // With more than may be open, the next round goes on from here.
                let round = addresses.len().min(MOST_OPEN);
                for address in &addresses[..round] {
                    tries.begin(*address, || connect(*address));
                }
                addresses.rotate_left(round);
            }
        }
    }
}

/// Whether there is no way to the address as yet, rather than a no from the
/// computer at it.
fn way_not_up(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::NetworkDown
            | io::ErrorKind::TimedOut
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
    )
}

/// Ticks at once, then each second. After a phone's sleep it does not make up
/// for the ticks it missed.
fn every_second() -> Interval {
    let mut each = interval(ANOTHER);
    each.set_missed_tick_behavior(MissedTickBehavior::Delay);
    each
}

/// What is being tried, the oldest first, each about a `K`. One let go is
/// dropped here and now, which closes its socket.
struct Tries<K, F>(VecDeque<(K, Pin<Box<F>>)>);

impl<K: Copy + PartialEq, F: Future> Tries<K, F> {
    fn new() -> Self {
        Self(VecDeque::with_capacity(MOST_OPEN))
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn begin(&mut self, about: K, begin: impl FnOnce() -> F) {
        if self.0.len() == MOST_OPEN {
            self.0.pop_front();
        }
        self.0.push_back((about, Box::pin(begin())));
    }

    fn let_go(&mut self, about: K) {
        self.0.retain(|(other, _)| *other != about);
    }

    /// The next to end. It waits for as long as there is none.
    async fn next(&mut self) -> (K, F::Output) {
        poll_fn(|cx| {
            let ended = self
                .0
                .iter_mut()
                .enumerate()
                .find_map(|(index, (about, trying))| match trying.as_mut().poll(cx) {
                    Poll::Ready(output) => Some((index, *about, output)),
                    Poll::Pending => None,
                });
            match ended {
                Some((index, about, output)) => {
                    self.0.remove(index);
                    Poll::Ready((about, output))
                }
                None => Poll::Pending,
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use tokio::time::{Instant, sleep, sleep_until, timeout};

    use super::*;

    /// How an address answers a try.
    #[derive(Clone, Copy)]
    enum Way {
        /// Tries begun before this many ms are lost; one begun after connects.
        Opens(u64),
        /// Every try open at this many ms connects then.
        OpensForAll(u64),
        Fails(io::ErrorKind),
    }

    /// What was tried against addresses that answer as `ways` say.
    struct Net {
        ways: Vec<Way>,
        start: Instant,
        open: Rc<Cell<usize>>,
        most: Cell<usize>,
        begun: RefCell<Vec<u16>>,
    }

    /// One open socket.
    struct Socket(Rc<Cell<usize>>);

    impl Drop for Socket {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1);
        }
    }

    impl Net {
        fn new(ways: &[Way]) -> Self {
            Self {
                ways: ways.to_vec(),
                start: Instant::now(),
                open: Rc::default(),
                most: Cell::default(),
                begun: RefCell::default(),
            }
        }

        /// One address for each way, told apart by its port.
        fn addresses(&self) -> Vec<SocketAddr> {
            (0..self.ways.len())
                .map(|port| SocketAddr::from(([127, 0, 0, 1], u16::try_from(port).unwrap())))
                .collect()
        }

        fn connect(&self, address: SocketAddr) -> impl Future<Output = io::Result<Socket>> + use<> {
            let way = self.ways[usize::from(address.port())];
            let start = self.start;
            self.open.set(self.open.get() + 1);
            self.most.set(self.most.get().max(self.open.get()));
            self.begun.borrow_mut().push(address.port());
            let socket = Socket(Rc::clone(&self.open));
            async move {
                match way {
                    Way::Opens(ms) if start.elapsed() < Duration::from_millis(ms) => {
                        std::future::pending::<()>().await;
                    }
                    Way::Opens(_) => {}
                    Way::OpensForAll(ms) => sleep_until(start + Duration::from_millis(ms)).await,
                    Way::Fails(kind) => return Err(kind.into()),
                }
                Ok(socket)
            }
        }

        async fn reach(&self) -> io::Result<Socket> {
            first_to_connect(self.addresses(), |address| self.connect(address)).await
        }

        fn took(&self) -> Duration {
            self.start.elapsed()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_way_that_opens_late_is_taken_within_a_second_and_the_losers_are_closed() {
        for opens in [0, 14_500, 29_000] {
            let net = Net::new(&[Way::Opens(opens)]);
            let connection = net.reach().await.unwrap();
            assert!(net.took() < Duration::from_millis(opens) + ANOTHER);
            assert!(net.most.get() <= MOST_OPEN);
            assert_eq!(net.open.get(), 1, "only the winner is open");
            drop(connection);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_oldest_try_goes_for_a_new_one() {
        // The first is let go at 5 s, so the second is the first to connect.
        let net = Net::new(&[Way::OpensForAll(5_500)]);
        let _connection = net.reach().await.unwrap();
        assert_eq!(net.took(), Duration::from_millis(5_500));
        assert_eq!(net.most.get(), MOST_OPEN);
        assert_eq!(net.open.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_that_refuses_leaves_the_others_and_is_not_asked_again() {
        let refuses = Way::Fails(io::ErrorKind::ConnectionRefused);
        let net = Net::new(&[refuses, Way::Opens(1_500)]);
        net.reach().await.unwrap();
        assert_eq!(*net.begun.borrow(), [0, 1, 1, 1]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_computer_that_refuses_everywhere_it_can_be_asked_fails_at_once() {
        let refuses = Way::Fails(io::ErrorKind::ConnectionRefused);
        let no_way = Way::Fails(io::ErrorKind::NetworkUnreachable);
        for ways in [
            vec![refuses],
            vec![refuses, refuses],
            vec![refuses, no_way],
            vec![no_way, refuses],
        ] {
            let net = Net::new(&ways);
            let error = net.reach().await.map(drop).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::ConnectionRefused);
            assert_eq!((net.took(), net.open.get()), (Duration::ZERO, 0));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_way_that_is_not_up_is_tried_until_it_is_let_go() {
        for way in [
            Way::Fails(io::ErrorKind::NetworkUnreachable),
            Way::Opens(u64::MAX),
        ] {
            let net = Net::new(&[way]);
            assert!(timeout(Duration::from_secs(30), net.reach()).await.is_err());
            assert!(net.begun.borrow().len() >= 30);
            assert_eq!(net.open.get(), 0, "nothing stays open");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn more_addresses_than_may_be_open_all_have_their_turn() {
        let mut ways = vec![Way::Opens(u64::MAX); MOST_OPEN + 1];
        ways[MOST_OPEN] = Way::Opens(0);
        let net = Net::new(&ways);
        net.reach().await.unwrap();
        assert_eq!(net.took(), ANOTHER);
        assert_eq!(net.most.get(), MOST_OPEN);
    }

    #[tokio::test(start_paused = true)]
    async fn a_lookup_that_hangs_is_made_again_and_a_wrong_name_fails_at_once() {
        let steps = Steps::default();
        let asked = Cell::new(0);
        let lookup = || {
            asked.set(asked.get() + 1);
            let hangs = asked.get() < 4;
            async move {
                if hangs {
                    std::future::pending::<()>().await;
                }
                Ok(vec![SocketAddr::from(([127, 0, 0, 1], 22))])
            }
        };
        let connect = |_| async {
            sleep(Duration::from_millis(200)).await;
            Ok(())
        };
        reach_by(lookup, connect, &steps).await.unwrap();
        steps.end();
        let times = steps.times();
        assert_eq!((times.lookup_ms, times.tcp_ms), (Some(3_000), Some(200)));

        let wrong = || async { Err(io::Error::other("no such name")) };
        let start = Instant::now();
        let error = reach_by(wrong, connect, &Steps::default())
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "no such name");
        assert_eq!(start.elapsed(), Duration::ZERO);
    }
}
