//! A relay on loopback for tests, over plain HTTP, and callers who prove
//! nothing.

use std::net::Ipv4Addr;

use floti_protocol::channels::route::RouteAddress;
use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use iroh_relay::server::{RelayConfig, Server, ServerConfig};

use crate::endpoint::{Asks, builder, host_id, relay_urls, transport};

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
