//! An iroh endpoint as both ends have one.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::str::FromStr;

use floti_protocol::channels::route::{HostWire, RouteAddress, RouteWire};
use iroh::endpoint::{
    Builder, Connection, ConnectionState, Incoming, NetReportConfig, PortmapperConfig,
    QuicTransportConfig, QuicTransportConfigBuilder, VarInt, presets,
};
use iroh::{Endpoint, EndpointId, RelayMode, RelayUrl, SecretKey, Watcher};

use crate::names;

/// The relays anybody may use, run by the makers of iroh.
pub fn public_relays() -> Vec<String> {
    let relays: Vec<RelayUrl> = RelayMode::Default.relay_map().urls();
    relays.iter().map(ToString::to_string).collect()
}

/// Why `url` cannot be a relay of the user's own, or `None` when it can.
pub fn relay_problem(url: &str) -> Option<&'static str> {
    const WANTED: &str = "expected a relay's https:// address";
    let Ok(url) = RelayUrl::from_str(url) else {
        return Some(WANTED);
    };
    let http = matches!(url.scheme(), "https" | "http") && url.host_str().is_some();
    let bare = url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    (!http || !bare).then_some(WANTED)
}

/// An address, or a relay in it, is not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the address to reach it by from anywhere cannot be read")]
pub struct BadAddress;

pub(crate) fn relay_urls(relays: &[String]) -> Result<Vec<RelayUrl>, BadAddress> {
    if relays.is_empty() {
        return Err(BadAddress);
    }
    let url = |relay: &String| RelayUrl::from_str(relay).map_err(|_| BadAddress);
    relays.iter().map(url).collect()
}

/// 32 bytes, as an address writes them.
pub(crate) fn from_hex(text: &str) -> Result<[u8; 32], BadAddress> {
    let digits = text.as_bytes();
    if digits.len() != 64 {
        return Err(BadAddress);
    }
    let mut bytes = [0; 32];
    for (byte, pair) in bytes.iter_mut().zip(digits.as_chunks::<2>().0) {
        let digit = |digit: u8| char::from(digit).to_digit(16).ok_or(BadAddress);
        *byte = u8::try_from(digit(pair[0])? << 4 | digit(pair[1])?).map_err(|_| BadAddress)?;
    }
    Ok(bytes)
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn host_id(address: &RouteAddress) -> Result<EndpointId, BadAddress> {
    EndpointId::from_bytes(&from_hex(&address.key)?).map_err(|_| BadAddress)
}

/// How both ends send, with no way for the other to open anything.
pub(crate) fn transport() -> QuicTransportConfigBuilder {
    QuicTransportConfig::builder()
        // Some phones' network drivers lose what is sent in one large piece.
        .enable_segmentation_offload(false)
        .datagram_receive_buffer_size(None)
        .max_concurrent_bidi_streams(VarInt::from_u32(0))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
}

/// What the host takes of a caller, in bytes, before it is trusted: the
/// secret and a first handshake message, and little more.
const STRANGERS_WINDOW: u32 = 1024;

/// Lets who `connection` is from send as much as they like from now on.
pub fn trust<State: ConnectionState>(connection: &Connection<State>) {
    connection.set_receive_window(VarInt::MAX);
}

/// What an endpoint finds out about the relays by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asks {
    /// Which of them is nearest, over HTTPS too: a host has to join one
    /// wherever it is.
    Https,
    /// What QUIC tells of them. A phone goes to the relay its host is at,
    /// however near another is, and asking each is much for a slow link.
    Little,
}

/// What both ends are bound with.
pub(crate) fn builder(
    relays: Vec<RelayUrl>,
    transport: QuicTransportConfigBuilder,
    asks: Asks,
) -> Builder {
    let here = relays.iter().all(on_this_computer);
    let mut report = NetReportConfig::default();
    // It would ask a page of the relay's over plain HTTP.
    report.captive_portal_check = false;
    report.https_probes = asks == Asks::Https;
    let builder = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::custom(relays))
        .dns_resolver(names::system())
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report)
        .transport_config(transport.build());
    if !here {
        return builder;
    }
    // A relay only this computer reaches needs no socket that others do.
    builder
        .clear_ip_transports()
        .bind_addr((Ipv4Addr::LOCALHOST, 0))
        .expect("loopback is an address")
}

fn on_this_computer(relay: &RelayUrl) -> bool {
    relay
        .host_str()
        .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|ip| ip.is_loopback())
}

/// The host's end. Dropping the last clone closes its sockets.
#[derive(Clone)]
pub struct Host {
    endpoint: Endpoint,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Host(..)")
    }
}

/// The host's end, proving the key made of `key`, joined to one of `relays`,
/// and taking who comes for its SSH server ([`RouteWire`]) and who comes for
/// the host itself ([`HostWire`]). The error is what the system answered.
pub async fn bind_host(key: &[u8; 32], relays: &[String]) -> Result<Host, String> {
    let relays = relay_urls(relays).map_err(|error| error.to_string())?;
    let transport = transport()
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        .receive_window(VarInt::from_u32(STRANGERS_WINDOW));
    let endpoint = builder(relays, transport, Asks::Https)
        .secret_key(SecretKey::from_bytes(key))
        .alpns(vec![
            RouteWire::PROTOCOL.to_vec(),
            HostWire::PROTOCOL.to_vec(),
        ])
        .bind()
        .await
        .map_err(|error| error.to_string())?;
    Ok(Host { endpoint })
}

impl Host {
    /// The address that reaches it with `secret`, whichever of `relays` it is
    /// joined to.
    pub fn address(key: &[u8; 32], secret: &[u8; 32], relays: Vec<String>) -> RouteAddress {
        RouteAddress {
            key: to_hex(&Self::public_key(key)),
            secret: to_hex(secret),
            relays,
        }
    }

    /// The public key it proves, made of `key`.
    pub fn public_key(key: &[u8; 32]) -> [u8; 32] {
        *SecretKey::from_bytes(key).public().as_bytes()
    }

    /// The next connection somebody begins, or `None` once it is closed.
    pub async fn accept(&self) -> Option<Incoming> {
        self.endpoint.accept().await
    }

    /// Calls `told` with whether it is joined to a relay, now and at each
    /// change. It goes on until it is dropped.
    pub async fn follow_joined(&self, told: impl Fn(bool)) {
        let mut status = self.endpoint.home_relay_status();
        let mut relays = status.get();
        loop {
            told(relays.iter().any(iroh::endpoint::RelayStatus::is_connected));
            match status.updated().await {
                Ok(next) => relays = next,
                // Only the endpoint going does that.
                Err(_) => return std::future::pending().await,
            }
        }
    }

    /// The sockets it is bound to.
    #[cfg(test)]
    pub(crate) fn sockets(&self) -> Vec<std::net::SocketAddr> {
        self.endpoint.bound_sockets()
    }

    /// Takes nobody new, and leaves what is connected.
    pub fn stop_accepting(&self) {
        self.endpoint.set_alpns(Vec::new());
    }

    /// Ends it and every connection on it.
    pub async fn close(&self) {
        self.endpoint.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_back_and_anything_else_is_not_one() {
        let (key, secret) = ([7; 32], [9; 32]);
        let address = Host::address(&key, &secret, vec!["https://relay.example/".into()]);
        assert_eq!(
            host_id(&address).unwrap(),
            SecretKey::from_bytes(&key).public()
        );
        assert_eq!(from_hex(&address.secret), Ok(secret));
        for text in [
            "",
            "zz",
            &"g".repeat(64),
            &"a".repeat(63),
            &"\u{e9}".repeat(32),
        ] {
            assert_eq!(from_hex(text), Err(BadAddress), "{text}");
        }
        assert_eq!(relay_urls(&[]), Err(BadAddress));
        assert_eq!(relay_urls(&["not a url".into()]), Err(BadAddress));
    }

    #[test]
    fn a_relay_is_a_web_address_and_nothing_more() {
        for good in [
            "https://relay.example",
            "https://relay.example:8443/",
            "http://192.168.1.4:3340",
        ] {
            assert_eq!(relay_problem(good), None, "{good}");
        }
        for bad in [
            "",
            "relay.example",
            "ftp://relay.example",
            "https://me:pass@relay.example",
            "https://relay.example/?a=b",
        ] {
            assert!(relay_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn the_public_relays_are_known_without_asking_anybody() {
        let relays = public_relays();
        assert!(relays.len() > 1);
        assert!(relays.iter().all(|relay| relay_problem(relay).is_none()));
    }
}
