//! The phone's end: one connection to a host, and the one stream on it that
//! SSH, or the host's own protocol, then has to itself.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, OnceLock};
use std::task::{Context, Poll};
use std::time::Duration;

use floti_protocol::channels::route::{HostWire, RouteAddress, RouteWire};
use floti_protocol::phone_code::CODE_SECRET_LEN;
use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, WeakConnectionHandle};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::endpoint::{
    BadAddress, builder, from_hex, host_id, public_relays, relay_urls, transport,
};

/// How long the relays have to be told that a connection ended.
const GOODBYE: Duration = Duration::from_secs(2);

/// How long after a host has ended the stream it may take to say why.
const REASON_WAIT: Duration = Duration::from_secs(2);

/// Counts the times the phone moved to another network.
static NETWORK: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::Sender::new(0));

/// Tells every connection there is that the phone moved to another network.
/// An app on a phone is not told by the system in the way iroh listens for.
pub fn network_changed() {
    NETWORK.send_modify(|times| *times += 1);
}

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
}

/// Reaches the SSH server of the computer whose host has `address`. The key
/// this end has is made for this one connection.
pub async fn dial(address: &RouteAddress) -> Result<RouteStream, DialError> {
    let relays = relay_urls(&address.relays)?;
    let host = host_id(address)?;
    let secret = from_hex(&address.secret)?;
    let (open, connection) = reach(host, relays, RouteWire::PROTOCOL).await?;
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
) -> Result<RouteStream, DialError> {
    let host = EndpointId::from_bytes(endpoint).map_err(|_| BadAddress)?;
    let relays = if relays.is_empty() {
        relay_urls(&public_relays())?
    } else {
        relay_urls(relays)?
    };
    let (open, connection) = reach(host, relays, HostWire::PROTOCOL).await?;
    let opened = async {
        let (mut send, recv) = connection.open_bi().await.ok()?;
        match code {
            Some(secret) => {
                send.write_all(&[HostWire::CODE]).await.ok()?;
                send.write_all(secret).await.ok()?;
            }
            None => send.write_all(&[HostWire::KNOWN]).await.ok()?,
        }
        Some((send, recv))
    };
    let (send, recv) = opened.await.ok_or(DialError::NotReached)?;
    Ok(RouteStream {
        send,
        recv,
        connection,
        ended: Arc::default(),
        _open: open,
    })
}

/// An endpoint of its own, and its connection to `host` for `protocol`.
async fn reach(
    host: EndpointId,
    relays: Vec<RelayUrl>,
    protocol: &[u8],
) -> Result<(Open, Connection), DialError> {
    let endpoint = builder(relays.clone(), transport())
        .bind()
        .await
        .map_err(|_| DialError::NotReached)?;
    // From here on dropping it closes the endpoint.
    let open = Open::new(endpoint);
    let through = relays.into_iter().map(TransportAddr::Relay);
    let connection = open
        .endpoint
        .connect(EndpointAddr::from_parts(host, through), protocol)
        .await
        .map_err(|_| DialError::NotReached)?;
    Ok((open, connection))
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
        let ended = self.ended.get().cloned();
        let reason = ended.unwrap_or_else(|| self.connection.close_reason());
        match code_of(reason)? {
            HostWire::NOT_LET_IN => Some(DoorRefusal::NotLetIn),
            HostWire::CODE_SPENT => Some(DoorRefusal::CodeSpent),
            HostWire::FULL => Some(DoorRefusal::Full),
            HostWire::OTHER_KEY => Some(DoorRefusal::OtherKey),
            _ => None,
        }
    }
}

/// An endpoint that is there for one connection.
struct Open {
    endpoint: Endpoint,
    runtime: Handle,
    following: AbortHandle,
}

impl Open {
    fn new(endpoint: Endpoint) -> Self {
        let runtime = Handle::current();
        let following = {
            let endpoint = endpoint.clone();
            let mut network = NETWORK.subscribe();
            let follow = async move {
                while network.changed().await.is_ok() {
                    endpoint.network_change().await;
                }
            };
            runtime.spawn(follow).abort_handle()
        };
        Self {
            endpoint,
            runtime,
            following,
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.following.abort();
        let endpoint = self.endpoint.clone();
        self.runtime.spawn(async move {
            // One whose network has gone cannot tell anybody.
            let _ = tokio::time::timeout(GOODBYE, endpoint.close()).await;
        });
    }
}

/// The way to a computer's SSH server or its host, as a TCP connection to it
/// would be. Dropping it ends it.
pub struct RouteStream {
    send: SendStream,
    recv: RecvStream,
    connection: Connection,
    /// Why it had ended when it was dropped, which itself ends it for a
    /// reason of this end's own.
    ended: Arc<OnceLock<Option<ConnectionError>>>,
    _open: Open,
}

impl RouteStream {
    pub fn way(&self) -> Way {
        Way(self.connection.weak_handle())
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
    use tokio::io::AsyncWriteExt;

    use super::*;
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
            let ((), dialled) = tokio::join!(answers, dial(&address));
            assert_eq!(dialled.map(drop), Err(heard));
        }
        host.close().await;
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
                let dialled = dial_host(&endpoint, &relays, code).await;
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
