//! The phone's end: one connection to a host, and the one stream on it that
//! SSH then has to itself.

use std::io;
use std::pin::Pin;
use std::sync::LazyLock;
use std::task::{Context, Poll};
use std::time::Duration;

use floti_protocol::channels::route::{RouteAddress, RouteWire};
use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, WeakConnectionHandle};
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::endpoint::{BadAddress, builder, from_hex, host_id, relay_urls, transport};

/// How long the relays have to be told that a connection ended.
const GOODBYE: Duration = Duration::from_secs(2);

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
    let endpoint = builder(relays.clone(), transport())
        .bind()
        .await
        .map_err(|_| DialError::NotReached)?;
    // From here on dropping it closes the endpoint.
    let open = Open::new(endpoint);
    let through = relays.into_iter().map(TransportAddr::Relay);
    let connection = open
        .endpoint
        .connect(EndpointAddr::from_parts(host, through), RouteWire::PROTOCOL)
        .await
        .map_err(|_| DialError::NotReached)?;
    let answered = async {
        let (mut send, mut recv) = connection.open_bi().await.ok()?;
        send.write_all(&secret).await.ok()?;
        (recv.read_u8().await.ok()? == RouteWire::OPEN).then_some((send, recv))
    };
    let Some((send, recv)) = answered.await else {
        return Err(refusal(connection.close_reason()));
    };
    Ok(RouteStream {
        send,
        recv,
        connection,
        _open: open,
    })
}

fn refusal(reason: Option<ConnectionError>) -> DialError {
    let Some(ConnectionError::ApplicationClosed(closed)) = reason else {
        return DialError::NotReached;
    };
    match u32::try_from(closed.error_code.into_inner()) {
        Ok(RouteWire::REFUSED | RouteWire::ENDED) => DialError::Refused,
        Ok(RouteWire::NO_SSH) => DialError::NoSsh,
        _ => DialError::NotReached,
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

/// The way to a computer's SSH server, as a TCP connection to it would be.
/// Dropping it ends it.
pub struct RouteStream {
    send: SendStream,
    recv: RecvStream,
    connection: Connection,
    _open: Open,
}

impl RouteStream {
    pub fn way(&self) -> Way {
        Way(self.connection.weak_handle())
    }
}

impl Drop for RouteStream {
    fn drop(&mut self) {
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
