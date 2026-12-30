//! A relay on loopback for tests, over plain HTTP, a way to it that can be held
//! up, and callers who prove nothing.

use std::net::Ipv4Addr;

use floti_protocol::channels::route::RouteAddress;
use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::dial::{DialError, RouteStream, Trying, dial_opening};
use crate::endpoint::{Asks, builder, host_id, relay_urls, transport};
use crate::kept::Kept;

/// A relay only this computer reaches. It ends when this is dropped.
pub struct Relay {
    url: String,
    _server: Server,
}

impl Relay {
    pub async fn start() -> Self {
        let mut config = ServerConfig::default();
        config.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
        let server = Server::spawn(config).await.expect("start a relay");
        let address = server.http_addr().expect("the relay's address");
        Self {
            url: format!("http://{address}"),
            _server: server,
        }
    }

    /// Its address, as the host's setting takes one.
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// A way to a relay that can hold up what comes from it, so that a phone's
/// handshake does not get through while all the phone says does.
pub struct HeldRelay {
    url: String,
    held: watch::Sender<bool>,
    passing: AbortHandle,
}

impl HeldRelay {
    /// A way to `relay` that holds nothing up yet.
    pub async fn to(relay: &Relay) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.expect("listen on loopback");
        let url = format!("http://{}", listener.local_addr().expect("its address"));
        let to = relay.url().trim_start_matches("http://").to_owned();
        let (held, holds) = watch::channel(false);
        let passing = tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let Ok(far) = TcpStream::connect(&to).await else {
                    continue;
                };
                tokio::spawn(pass(near, far, holds.clone()));
            }
        });
        Self {
            url,
            held,
            passing: passing.abort_handle(),
        }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// Whether what comes from the relay waits from now on.
    pub fn hold(&self, held: bool) {
        self.held.send_replace(held);
    }
}

impl Drop for HeldRelay {
    fn drop(&mut self) {
        self.passing.abort();
    }
}

async fn pass(near: TcpStream, far: TcpStream, mut holds: watch::Receiver<bool>) {
    let (mut near_read, mut near_write) = near.into_split();
    let (mut far_read, mut far_write) = far.into_split();
    let back = async {
        let mut buf = vec![0; 1 << 16];
        while let Ok(n @ 1..) = far_read.read(&mut buf).await {
            if holds.wait_for(|held| !held).await.is_err()
                || near_write.write_all(&buf[..n]).await.is_err()
            {
                return;
            }
        }
    };
    tokio::select! {
        _ = copy(&mut near_read, &mut far_write) => {}
        () = back => {}
    }
}

/// Goes to a host's door from the endpoint in `kept`, as
/// [`dial_known`](crate::dial_known) does, with any `opening` along, from the
/// stream's first byte.
pub async fn go_with(
    endpoint: &[u8; 32],
    relays: &[String],
    opening: &[u8],
    kept: &Kept,
) -> Result<(RouteStream, bool), DialError> {
    dial_opening(endpoint, relays, opening, kept.visit(), Trying::default()).await
}

/// Callers who know a host's public key, connect, and then say nothing.
pub struct Strangers {
    /// Those who came, the first first.
    pub connections: Vec<Connection>,
    _endpoint: Endpoint,
}

impl Strangers {
    /// `count` of them, connected to the host at `address` one after another,
    /// for what `protocol` names.
    pub async fn come(address: &RouteAddress, protocol: &[u8], count: usize) -> Self {
        let relays = relay_urls(&address.relays).expect("relays");
        let endpoint = builder(relays.clone(), transport(), Asks::Little)
            .bind()
            .await
            .expect("an endpoint");
        let host = EndpointAddr::from_parts(
            host_id(address).expect("a key"),
            relays.into_iter().map(TransportAddr::Relay),
        );
        let mut connections = Vec::with_capacity(count);
        for _ in 0..count {
            let connection = endpoint.connect(host.clone(), protocol);
            connections.push(connection.await.expect("a stranger connects"));
        }
        Self {
            connections,
            _endpoint: endpoint,
        }
    }
}
