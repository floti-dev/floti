//! A relay on loopback for tests, over plain HTTP.

use std::net::Ipv4Addr;

use iroh_relay::server::{RelayConfig, Server, ServerConfig};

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
