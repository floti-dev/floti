//! The phone's end: one connection to a host, and the one stream on it that
//! SSH, or the host's own protocol, then has to itself.
//!
//! Its host is joined to one relay, and the first packets go through all that
//! are known, so on a slow link most of what is sent is for nothing. The relay
//! that led there last is therefore dialled first, and the others only where
//! it does not lead there soon.
//!
//! The host's own addresses go beside that relay. On the same network they
//! lead there with no relay at all, and one that leads nowhere any more holds
//! up nothing: the first packets go every way at once.
//!
//! A host the phone knows is dialled from the endpoint that led there last
//! ([`Kept`](crate::Kept)), which can take the phone's first bytes along in QUIC's own first
//! packet. Anybody on the way can send that packet again, so nothing goes in it
//! but what may come twice ([`dial_known`]).

use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::pin::{Pin, pin};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use floti_protocol::channels::route::{HostWire, RouteAddress, RouteWire};
use floti_protocol::phone_code::CODE_SECRET_LEN;
use iroh::endpoint::{
    ConnectOptions, Connection, ConnectionError, RecvStream, SendStream, WeakConnectionHandle,
    ZeroRttStatus,
};
use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};

use crate::endpoint::{BadAddress, from_hex, host_id, public_relays, relay_urls};
use crate::kept::{InUse, Visit};

/// How long after a host has ended the stream it may take to say why.
const REASON_WAIT: Duration = Duration::from_secs(2);

/// How long the relay that led to a host last has to itself, or twice what it
/// took then where that is longer, as the way there may only be slow.
const HEAD_START: Duration = Duration::from_secs(2);
const MOST_HEAD_START: Duration = Duration::from_secs(8);

/// How long the endpoint that is kept has to itself. After the app was away the
/// way to its relay may be dead without the phone knowing, and a new endpoint
/// knows of nothing that is.
const KEPT_HEAD_START: Duration = Duration::from_millis(500);

/// Why the host was not reached this way.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DialError {
    #[error(transparent)]
    BadAddress(#[from] BadAddress),
    /// It does not take the address: it has another one by now.
    #[error("the computer has a new address to be reached by from anywhere")]
    Refused,
    /// The computer was reached, and its SSH server does not answer.
    #[error("the computer's SSH server does not answer")]
    NoSsh,
    /// It may be reached at another try.
    #[error("nothing answered through the relay")]
    NotReached,
}

/// The relay that led to a host, and how long it took until the host answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastRelay {
    pub url: String,
    pub took: Duration,
}

impl LastRelay {
    fn head_start(&self) -> Duration {
        (self.took * 2).clamp(HEAD_START, MOST_HEAD_START)
    }
}

/// How a host was reached last.
#[derive(Clone, Default)]
pub struct LastTime {
    pub relay: Option<LastRelay>,
    /// The addresses of its own it was reached at with no relay between. They
    /// say where the user's computer is: never logged or shown.
    pub direct: Vec<SocketAddr>,
}

impl fmt::Debug for LastTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LastTime")
            .field("relay", &self.relay)
            .field("direct", &self.direct.len())
            .finish()
    }
}

/// How one try to reach a host goes about it.
#[derive(Clone, Copy, Default)]
pub struct Trying<'a> {
    /// The ways to go first. A relay the address no longer has is passed over.
    pub last: Option<&'a LastTime>,
    /// Told when the host itself answers, before there is a stream to hear
    /// more by. What a relay says is not told.
    pub heard: Option<&'a (dyn Fn() + Sync)>,
}

/// Which way a connection goes, for as long as there is one.
#[derive(Clone)]
pub struct Way(WeakConnectionHandle);

impl Way {
    /// Whether a relay passes it on now. It may go directly a moment later.
    pub fn is_relayed(&self) -> bool {
        self.0.upgrade().is_some_and(|connection| {
            let paths = connection.paths();
            paths
                .iter()
                .any(|path| path.is_selected() && path.is_relay())
        })
    }

    /// The host's own addresses it goes to now, the one in use first. None
    /// once the connection has ended.
    pub fn direct(&self) -> Vec<SocketAddr> {
        let Some(connection) = self.0.upgrade() else {
            return Vec::new();
        };
        let paths = connection.paths();
        let mut direct: Vec<_> = paths
            .iter()
            .filter_map(|path| match path.remote_addr() {
                TransportAddr::Ip(address) => Some((!path.is_selected(), *address)),
                _ => None,
            })
            .collect();
        direct.sort_by_key(|(unused, _)| *unused);
        direct.into_iter().map(|(_, address)| address).collect()
    }
}

/// Reaches the SSH server of the computer whose host has `address`. The key
/// this end has is made for this one connection.
pub async fn dial(address: &RouteAddress, trying: Trying<'_>) -> Result<RouteStream, DialError> {
    let relays = relay_urls(&address.relays)?;
    let host = host_id(address)?;
    let secret = from_hex(&address.secret)?;
    let Reached {
        open,
        connection,
        relay,
        ..
    } = reach(host, &relays, RouteWire::PROTOCOL, trying, None).await?;
    let answered = async {
        let (mut send, mut recv) = connection.open_bi().await.ok()?;
        send.write_all(&secret).await.ok()?;
        (recv.read_u8().await.ok()? == RouteWire::OPEN).then_some((send, recv))
    };
    let Some((send, recv)) = answered.await else {
        // The stream's end may come before the connection's, which says why.
        let ended = tokio::time::timeout(REASON_WAIT, connection.closed()).await;
        return Err(refusal(ended.ok()));
    };
    Ok(RouteStream {
        send,
        recv,
        connection,
        relay,
        ended: Arc::default(),
        _open: open,
    })
}

/// Reaches the door of the host whose end proves `endpoint`, through `relays`
/// or, with none, the public ones: as a phone it knows, or with the secret of
/// the `code` it showed. The key this end has is made for this one connection.
///
/// The host has said nothing yet when this answers. The Noise handshake goes
/// over the stream next. Should the stream end before the host has answered
/// it, [`RouteStream::closing`] has why.
pub async fn dial_host(
    endpoint: &[u8; 32],
    relays: &[String],
    code: Option<&[u8; CODE_SECRET_LEN]>,
    trying: Trying<'_>,
) -> Result<RouteStream, DialError> {
    let (host, relays) = door(endpoint, relays)?;
    let reached = reach(host, &relays, HostWire::PROTOCOL, trying, None).await?;
    let mut opening = vec![HostWire::KNOWN];
    if let Some(secret) = code {
        opening = [&[HostWire::CODE][..], secret].concat();
    }
    reached.open(&opening).await
}

/// Reaches the door of a host that knows this phone, as [`dial_host`] does with
/// no code, from the endpoint kept where `visit` is made that led there last, and
/// keeps the one that leads there now.
///
/// `first` is what the phone says first, or empty. It goes along with QUIC's
/// first packet where the host gave a ticket for it, and it may be said there
/// only if it may come to the host twice. The answer is whether it has been said:
/// where not, nothing has, and the host may still have had a copy of it, by a way
/// that was given up. So say something new then.
pub async fn dial_known(
    endpoint: &[u8; 32],
    relays: &[String],
    first: &[u8],
    visit: Visit<'_>,
    trying: Trying<'_>,
) -> Result<(RouteStream, bool), DialError> {
    let opening = if first.is_empty() {
        Vec::new()
    } else {
        [&[HostWire::KNOWN], first].concat()
    };
    dial_opening(endpoint, relays, &opening, visit, trying).await
}

/// [`dial_known`], with all that goes along on the stream, from its first byte.
pub(crate) async fn dial_opening(
    endpoint: &[u8; 32],
    relays: &[String],
    opening: &[u8],
    visit: Visit<'_>,
    trying: Trying<'_>,
) -> Result<(RouteStream, bool), DialError> {
    let (host, relays) = door(endpoint, relays)?;
    let from = visit.of(&host, &relays).map(|open| (open, opening));
    let mut reached = reach(host, &relays, HostWire::PROTOCOL, trying, from).await?;
    visit.keep(host, &reached.open);
    match reached.said.take() {
        Some(streams) => Ok((reached.stream(streams), true)),
        None => Ok((reached.open(&[HostWire::KNOWN]).await?, false)),
    }
}

/// The host whose door proves `endpoint`, and its relays: `relays`, or the public
/// ones.
fn door(endpoint: &[u8; 32], relays: &[String]) -> Result<(EndpointId, Vec<RelayUrl>), DialError> {
    let host = EndpointId::from_bytes(endpoint).map_err(|_| BadAddress)?;
    let relays = if relays.is_empty() {
        relay_urls(&public_relays())?
    } else {
        relay_urls(relays)?
    };
    Ok((host, relays))
}

type Streams = (SendStream, RecvStream);

/// A connection to a host, and the endpoint it goes from.
struct Reached {
    open: InUse,
    connection: Connection,
    relay: Option<LastRelay>,
    /// The stream it was given what comes first on, where that went along and the
    /// host took it.
    said: Option<Streams>,
}

impl Reached {
    /// Its one stream, which begins with `opening`.
    async fn open(self, opening: &[u8]) -> Result<RouteStream, DialError> {
        let opened = async {
            let (mut send, recv) = self.connection.open_bi().await.ok()?;
            send.write_all(opening).await.ok()?;
            Some((send, recv))
        };
        let streams = opened.await.ok_or(DialError::NotReached)?;
        Ok(self.stream(streams))
    }

    fn stream(self, (send, recv): Streams) -> RouteStream {
        RouteStream {
            send,
            recv,
            connection: self.connection,
            relay: self.relay,
            ended: Arc::default(),
            _open: self.open,
        }
    }
}

/// The ways to a host, those that go first and the others.
struct Ways<'a> {
    host: EndpointId,
    protocol: &'a [u8],
    first: Vec<RelayUrl>,
    others: Vec<RelayUrl>,
    direct: &'a [SocketAddr],
    head_start: Duration,
}

impl Ways<'_> {
    /// Goes them from `open`. `opening` goes along the first ways where `open`
    /// has a ticket of the host's.
    ///
    /// What connects is some kilobytes, and tries of it lie within each other
    /// here and in [`reach`]. So each is on the heap: a phone's threads have small
    /// stacks.
    async fn go(&self, open: &InUse, opening: &[u8]) -> Option<(Connection, Option<Streams>)> {
        let by_first = async {
            open.join(&self.first).await;
            Box::pin(self.connect(open, &self.first, self.direct, opening)).await
        };
        if self.others.is_empty() {
            return by_first.await;
        }
        let by_others = async {
            open.join(&self.others).await;
            // What went by the first ways may be there already.
            Box::pin(self.connect(open, &self.others, &[], &[])).await
        };
        either(by_first, self.head_start, by_others).await
    }

    async fn connect(
        &self,
        open: &InUse,
        relays: &[RelayUrl],
        direct: &[SocketAddr],
        opening: &[u8],
    ) -> Option<(Connection, Option<Streams>)> {
        let through = relays.iter().cloned().map(TransportAddr::Relay);
        let beside = direct.iter().copied().map(TransportAddr::Ip);
        let address = EndpointAddr::from_parts(self.host, through.chain(beside));
        let options = ConnectOptions::default();
        let connecting = open
            .endpoint()
            .connect_with_opts(address, self.protocol, options)
            .await
            .ok()?;
        if opening.is_empty() {
            return Some((connecting.await.ok()?, None));
        }
        let early = match connecting.into_0rtt() {
            Ok(early) => early,
            Err(connecting) => return Some((connecting.await.ok()?, None)),
        };
        let (mut send, recv) = early.open_bi().await.ok()?;
        send.write_all(opening).await.ok()?;
        match early.handshake_completed().await.ok()? {
            ZeroRttStatus::Accepted(connection) => Some((connection, Some((send, recv)))),
            // The host has not read it.
            ZeroRttStatus::Rejected(connection) => Some((connection, None)),
        }
    }
}

/// A connection to `host` for `protocol`: from the endpoint in `from`, with what
/// goes along there, or from a new one once that is late or fails.
async fn reach(
    host: EndpointId,
    relays: &[RelayUrl],
    protocol: &[u8],
    trying: Trying<'_>,
    from: Option<(InUse, &[u8])>,
) -> Result<Reached, DialError> {
    let start = Instant::now();
    let last = trying.last.and_then(|last| last.relay.as_ref());
    let last = last.filter(|last| relays.iter().any(|relay| relay.as_str() == last.url));
    let (first, others): (Vec<_>, Vec<_>) = relays
        .iter()
        .cloned()
        .partition(|relay| last.is_some_and(|last| relay.as_str() == last.url));
    // With none to go first, all do.
    let (first, others) = if first.is_empty() {
        (others, first)
    } else {
        (first, others)
    };
    let ways = Ways {
        host,
        protocol,
        first,
        others,
        direct: trying.last.map_or(&[][..], |last| &last.direct),
        head_start: last.map_or(HEAD_START, LastRelay::head_start),
    };
    let by_new = async {
        let open = Box::pin(InUse::bind(ways.first.clone())).await?;
        let (connection, said) = Box::pin(ways.go(&open, &[])).await?;
        Some((open, connection, said))
    };
    let reached = match from {
        Some((open, opening)) => {
            let by_kept = async {
                let (connection, said) = Box::pin(ways.go(&open, opening)).await?;
                Some((open, connection, said))
            };
            either(by_kept, KEPT_HEAD_START, by_new).await
        }
        None => by_new.await,
    };
    let (open, connection, said) = reached.ok_or(DialError::NotReached)?;
    if let Some(heard) = trying.heard {
        heard();
    }
    let by = relay_of(&connection);
    let same = last.filter(|last| by.as_ref().is_none_or(|by| *by == last.url));
    let relay = match same {
        // What the relay takes was not seen where the host was there without it.
        Some(last) if is_direct(&connection) => Some(last.clone()),
        _ => by.map(|url| LastRelay {
            url,
            took: start.elapsed(),
        }),
    };
    Ok(Reached {
        open,
        connection,
        relay,
        said,
    })
}

/// What `first` comes to, or `then`, whichever is there first. `then` begins
/// once `first` has had `head_start`, or has come to nothing.
async fn either<T>(
    first: impl Future<Output = Option<T>>,
    head_start: Duration,
    then: impl Future<Output = Option<T>>,
) -> Option<T> {
    let mut first = pin!(first);
    let begun = tokio::time::timeout(head_start, &mut first).await;
    let mut going = match begun {
        Ok(Some(there)) => return Some(there),
        Ok(None) => false,
        Err(_) => true,
    };
    let mut then = pin!(then);
    loop {
        tokio::select! {
            biased;
            there = &mut first, if going => match there {
                Some(there) => return Some(there),
                None => going = false,
            },
            there = &mut then => match there {
                Some(there) => return Some(there),
                None if going => return first.await,
                None => return None,
            },
        }
    }
}

/// Whether `connection` goes with no relay between.
fn is_direct(connection: &Connection) -> bool {
    let paths = connection.paths();
    paths
        .iter()
        .any(|path| path.is_selected() && !path.is_relay())
}

/// The relay `connection` goes through, or was begun through.
fn relay_of(connection: &Connection) -> Option<String> {
    let paths = connection.paths();
    let mut relays = paths.iter().filter_map(|path| match path.remote_addr() {
        TransportAddr::Relay(url) => Some((path.is_selected(), url.to_string())),
        _ => None,
    });
    let first = relays.next()?;
    let selected = relays.find(|(selected, _)| *selected);
    Some(
        if first.0 {
            first
        } else {
            selected.unwrap_or(first)
        }
        .1,
    )
}

fn refusal(reason: Option<ConnectionError>) -> DialError {
    match code_of(reason) {
        Some(RouteWire::REFUSED | RouteWire::ENDED) => DialError::Refused,
        Some(RouteWire::NO_SSH) => DialError::NoSsh,
        _ => DialError::NotReached,
    }
}

/// The code the host closed a connection with, when it was the host that did.
fn code_of(reason: Option<ConnectionError>) -> Option<u32> {
    let Some(ConnectionError::ApplicationClosed(closed)) = reason else {
        return None;
    };
    u32::try_from(closed.error_code.into_inner()).ok()
}

/// Why the host's door did not let a phone in, or put it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DoorRefusal {
    /// It is not on the host's list, or was taken off it.
    #[error("this phone was removed from the computer")]
    NotLetIn,
    #[error("the code was used or is too old")]
    CodeSpent,
    /// It may be let in at another try.
    #[error("the computer has as many connections as it takes")]
    Full,
    /// It could not read what the phone said first, which only the key the
    /// phone has pinned reads.
    #[error("the computer holds another Floti key")]
    OtherKey,
}

/// How a connection to the host's door ended, for whoever no longer has its
/// stream. It keeps nothing open.
#[derive(Clone)]
pub struct Closing {
    connection: Connection,
    ended: Arc<OnceLock<Option<ConnectionError>>>,
}

impl Closing {
    /// Why the host closed it, once a read of the stream has failed. `None`
    /// while it is open, and when it ended any other way: the phone may try
    /// again.
    pub fn refusal(&self) -> Option<DoorRefusal> {
        match self.code()? {
            HostWire::NOT_LET_IN => Some(DoorRefusal::NotLetIn),
            HostWire::CODE_SPENT => Some(DoorRefusal::CodeSpent),
            HostWire::FULL => Some(DoorRefusal::Full),
            HostWire::OTHER_KEY => Some(DoorRefusal::OtherKey),
            _ => None,
        }
    }

    /// Whether the host closed it, for whatever reason, rather than the way there
    /// breaking.
    pub fn by_host(&self) -> bool {
        self.code().is_some()
    }

    fn code(&self) -> Option<u32> {
        let ended = self.ended.get().cloned();
        code_of(ended.unwrap_or_else(|| self.connection.close_reason()))
    }
}

/// The way to a computer's SSH server or its host, as a TCP connection to it
/// would be. Dropping it ends it.
pub struct RouteStream {
    send: SendStream,
    recv: RecvStream,
    connection: Connection,
    relay: Option<LastRelay>,
    /// Why it had ended when it was dropped, which itself ends it for a
    /// reason of this end's own.
    ended: Arc<OnceLock<Option<ConnectionError>>>,
    _open: InUse,
}

impl RouteStream {
    pub fn way(&self) -> Way {
        Way(self.connection.weak_handle())
    }

    /// The relay that led there, or did last where none was needed now.
    pub fn relay(&self) -> Option<&LastRelay> {
        self.relay.as_ref()
    }

    pub fn closing(&self) -> Closing {
        Closing {
            connection: self.connection.clone(),
            ended: Arc::clone(&self.ended),
        }
    }
}

impl Drop for RouteStream {
    fn drop(&mut self) {
        let _ = self.ended.set(self.connection.close_reason());
        self.connection.close(0_u32.into(), b"");
    }
}

impl AsyncRead for RouteStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        AsyncRead::poll_read(Pin::new(&mut self.recv), cx, buf)
    }
}

impl AsyncWrite for RouteStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        AsyncWrite::poll_write(Pin::new(&mut self.send), cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        AsyncWrite::poll_flush(Pin::new(&mut self.send), cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        AsyncWrite::poll_shutdown(Pin::new(&mut self.send), cx)
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::io::AsyncWriteExt;

    use super::*;
    use crate::Kept;
    use iroh::endpoint::IncomingZeroRttConnection;

    use crate::endpoint::{Host, bind_host};
    use crate::testkit::Relay;

    const KEY: [u8; 32] = [7; 32];
    const SECRET: [u8; CODE_SECRET_LEN] = [9; CODE_SECRET_LEN];

    #[tokio::test]
    async fn why_a_host_does_not_pass_a_phone_on_to_ssh_is_heard_after_the_streams_end() {
        let relay = Relay::start().await;
        let relays = vec![relay.url().to_owned()];
        let host = bind_host(&KEY, &relays).await.unwrap();
        let address = Host::address(&KEY, &SECRET, relays);
        for (closes, heard) in [
            (RouteWire::NO_SSH, DialError::NoSsh),
            (RouteWire::REFUSED, DialError::Refused),
            (RouteWire::ENDED, DialError::Refused),
            (0, DialError::NotReached),
        ] {
            let answers = async {
                let connection = host.accept().await.unwrap().await.unwrap();
                let (mut send, mut recv) = connection.accept_bi().await.unwrap();
                let mut said = [0; RouteWire::SECRET_LEN];
                recv.read_exact(&mut said).await.unwrap();
                assert_eq!(said, SECRET);
                send.finish().unwrap();
                // The phone has the stream's end before the reason is sent.
                send.stopped().await.unwrap();
                connection.close(closes.into(), b"");
            };
            let ((), dialled) = tokio::join!(answers, dial(&address, Trying::default()));
            assert_eq!(dialled.map(drop), Err(heard));
        }
        host.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn the_others_wait_for_the_first_to_be_late_or_to_fail() {
        let after = async |ms, there: Option<&'static str>| {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            there
        };
        for (first, then, expected) in [
            (
                (1_999, Some("first")),
                (0, Some("then")),
                (Some("first"), 1_999),
            ),
            // One that is late may still be the first there.
            (
                (2_500, Some("first")),
                (1_000, Some("then")),
                (Some("first"), 2_500),
            ),
            (
                (9_000, Some("first")),
                (1_000, Some("then")),
                (Some("then"), 3_000),
            ),
            ((100, None), (1_000, Some("then")), (Some("then"), 1_100)),
            ((2_500, None), (1_000, Some("then")), (Some("then"), 3_000)),
            (
                (9_000, Some("first")),
                (1_000, None),
                (Some("first"), 9_000),
            ),
            ((100, None), (1_000, None), (None, 1_100)),
        ] {
            let start = tokio::time::Instant::now();
            let there = either(after(first.0, first.1), HEAD_START, after(then.0, then.1)).await;
            let took = u64::try_from(start.elapsed().as_millis()).unwrap();
            assert_eq!((there, took), expected);
        }
    }

    #[test]
    fn a_relay_that_was_slow_has_longer_to_itself() {
        for (took, head_start) in [(300, 2_000), (1_800, 3_600), (30_000, 8_000)] {
            let last = LastRelay {
                url: "https://relay.example/".to_owned(),
                took: Duration::from_millis(took),
            };
            assert_eq!(last.head_start(), Duration::from_millis(head_start));
        }
    }

    #[tokio::test]
    async fn the_relay_that_led_there_is_said_and_goes_first() {
        let (relay, other) = (Relay::start().await, Relay::start().await);
        let host = bind_host(&KEY, &[relay.url().to_owned()]).await.unwrap();
        let endpoint = Host::public_key(&KEY);
        let both = [other.url().to_owned(), relay.url().to_owned()];
        let accepting = {
            let host = host.clone();
            tokio::spawn(async move {
                let mut kept = Vec::new();
                while let Some(incoming) = host.accept().await {
                    kept.push(incoming.await);
                }
            })
        };
        let at = |url: &str| RelayUrl::from_str(url).unwrap().to_string();
        let answers = AtomicUsize::new(0);
        let heard = || {
            answers.fetch_add(1, Ordering::Relaxed);
        };
        // The one that led there, one that leads nowhere any more, and one the
        // address no longer has.
        for last in [relay.url(), other.url(), "https://gone.example/"] {
            let last = LastTime {
                relay: Some(LastRelay {
                    url: at(last),
                    took: Duration::ZERO,
                }),
                direct: Vec::new(),
            };
            let trying = Trying {
                last: Some(&last),
                heard: Some(&heard),
            };
            let stream = dial_host(&endpoint, &both, None, trying).await;
            let stream = stream.map_err(|err| err.to_string()).unwrap();
            assert_eq!(
                stream.relay().map(|relay| relay.url.clone()),
                Some(at(relay.url()))
            );
        }
        assert_eq!(answers.load(Ordering::Relaxed), 3);
        accepting.abort();
        host.close().await;
    }

    #[tokio::test]
    async fn a_hosts_own_address_leads_there_without_a_relay_and_an_old_one_harms_nothing() {
        let relay = Relay::start().await;
        let host = bind_host(&KEY, &[relay.url().to_owned()]).await.unwrap();
        let endpoint = Host::public_key(&KEY);
        let accepting = {
            let host = host.clone();
            tokio::spawn(async move {
                let mut kept = Vec::new();
                while let Some(incoming) = host.accept().await {
                    kept.push(incoming.await);
                }
            })
        };
        let there = host.sockets();
        // Takes what is sent to it and answers nothing.
        let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let nobody = silent.local_addr().unwrap();
        let gone = LastRelay {
            url: RelayUrl::from_str("http://127.0.0.1:9")
                .unwrap()
                .to_string(),
            took: Duration::from_millis(1_800),
        };
        for (relays, direct, relay_after) in [
            // No relay leads there, so only its own address can.
            ([gone.url.clone()], there.clone(), Some(gone.clone())),
            ([relay.url().to_owned()], vec![nobody], None),
        ] {
            let last = LastTime {
                relay: Some(gone.clone()),
                direct: direct.clone(),
            };
            let trying = Trying {
                last: Some(&last),
                heard: None,
            };
            let stream = dial_host(&endpoint, &relays, None, trying).await;
            let stream = stream.map_err(|err| err.to_string()).unwrap();
            if relay_after.is_some() {
                assert_eq!(stream.relay(), relay_after.as_ref());
                assert!(stream.way().direct().contains(&there[0]));
                assert!(!stream.way().is_relayed());
            } else {
                assert!(!stream.way().direct().contains(&nobody));
            }
        }
        accepting.abort();
        host.close().await;
    }

    /// Who came to a host's door, and what they said first.
    struct Visit {
        connection: IncomingZeroRttConnection,
        from: EndpointId,
        send: SendStream,
        recv: RecvStream,
        said: Vec<u8>,
    }

    /// The next to come to `host` and say `len` bytes, answered with one.
    async fn visited(host: &Host, len: usize) -> Visit {
        let arriving = host.accept().await.unwrap().accept().unwrap();
        let connection = arriving.into_0rtt();
        let (mut send, mut recv) = connection.accept_bi().await.unwrap();
        let mut said = vec![0; len];
        recv.read_exact(&mut said).await.unwrap();
        send.write_all(&[1]).await.unwrap();
        let from = connection.handshake_completed().await.unwrap().remote_id();
        Visit {
            connection,
            from,
            send,
            recv,
            said,
        }
    }

    #[tokio::test]
    async fn what_a_known_host_is_told_first_goes_along_from_the_endpoint_that_was_kept() {
        let relay = Relay::start().await;
        let relays = [relay.url().to_owned()];
        let mut host = bind_host(&KEY, &relays).await.unwrap();
        let endpoint = Host::public_key(&KEY);
        let kept = Kept::default();
        let first = b"noise";
        let opening = [&[HostWire::KNOWN], &first[..]].concat();
        let mut from = Vec::new();
        // One that is new, one with the host's ticket, and one whose ticket the
        // host does not know, as it was started again.
        for (goes_along, restarted) in [(false, false), (true, false), (false, true)] {
            if restarted {
                host.close().await;
                host = bind_host(&KEY, &relays).await.unwrap();
            }
            let phone = async {
                let trying = Trying::default();
                let dialled = dial_known(&endpoint, &relays, first, kept.visit(), trying).await;
                let (mut stream, said) = dialled.map_err(|err| err.to_string()).unwrap();
                if !said {
                    stream.write_all(first).await.unwrap();
                }
                assert_eq!(stream.read_u8().await.unwrap(), 1);
                (stream, said)
            };
            let (visit, (stream, said)) = tokio::join!(visited(&host, opening.len()), phone);
            assert_eq!((said, &visit.said), (goes_along, &opening));
            from.push(visit.from);
            drop(stream);
            visit.connection.closed().await;
            drop((visit.send, visit.recv));
        }
        assert_eq!(from[0], from[1]);
        host.close().await;
    }

    #[test]
    fn a_dial_leaves_a_small_stack_its_room() {
        let (kept, relays) = (Kept::default(), []);
        let known = dial_known(&KEY, &relays, &[], kept.visit(), Trying::default());
        let coded = dial_host(&KEY, &relays, Some(&SECRET), Trying::default());
        for size in [size_of_val(&known), size_of_val(&coded)] {
            assert!(size < 4 << 10, "{size} bytes");
        }
    }

    #[test]
    fn the_addresses_of_a_computer_are_not_in_a_debug() {
        let last = LastTime {
            relay: None,
            direct: vec!["192.168.1.20:52800".parse().unwrap()],
        };
        assert_eq!(format!("{last:?}"), "LastTime { relay: None, direct: 1 }");
    }

    #[tokio::test]
    async fn the_hosts_door_hears_who_comes_and_says_why_it_closes() {
        let relay = Relay::start().await;
        let relays = [relay.url().to_owned()];
        let host = bind_host(&KEY, &relays).await.unwrap();
        for (code, said, closes, heard) in [
            (
                None,
                vec![HostWire::KNOWN],
                HostWire::NOT_LET_IN,
                Some(DoorRefusal::NotLetIn),
            ),
            (
                Some(&SECRET),
                [&[HostWire::CODE][..], &SECRET].concat(),
                HostWire::CODE_SPENT,
                Some(DoorRefusal::CodeSpent),
            ),
            (
                None,
                vec![HostWire::KNOWN],
                HostWire::FULL,
                Some(DoorRefusal::Full),
            ),
            (
                None,
                vec![HostWire::KNOWN],
                HostWire::OTHER_KEY,
                Some(DoorRefusal::OtherKey),
            ),
            (None, vec![HostWire::KNOWN], 0, None),
        ] {
            let answers = async {
                let connection = host.accept().await.unwrap().await.unwrap();
                assert_eq!(connection.alpn(), HostWire::PROTOCOL);
                let (_send, mut recv) = connection.accept_bi().await.unwrap();
                let mut first = vec![0; said.len() + 5];
                recv.read_exact(&mut first).await.unwrap();
                assert_eq!(first, [&said[..], b"noise"].concat());
                connection.close(closes.into(), b"");
            };
            let phone = async {
                let endpoint = Host::public_key(&KEY);
                let dialled = dial_host(&endpoint, &relays, code, Trying::default()).await;
                let mut stream = dialled.map_err(|err| err.to_string()).unwrap();
                let closing = stream.closing();
                assert_eq!(closing.refusal(), None);
                stream.write_all(b"noise").await.unwrap();
                assert!(stream.read_u8().await.is_err());
                drop(stream);
                assert_eq!(closing.refusal(), heard);
            };
            tokio::join!(answers, phone);
        }
        host.close().await;
    }
}
