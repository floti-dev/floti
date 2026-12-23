//! How a phone reaches the host from anywhere: `route:state` and
//! `route:newAddress`.
//!
//! While its `reachAnywhere` setting is on, a host can be reached through a
//! relay, on a computer that no other computer can open a connection to. What
//! that takes is its [`RouteAddress`]. A phone is told it over a connection it
//! has made another way, and keeps it with the computer.
//!
//! The route ends at the computer's own SSH server and at nothing else. So an
//! address lets nobody in: whoever comes that way signs in over SSH as on any
//! other. It is still a secret, as without it nobody gets as far as SSH.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .event::<RouteStateChanged>()
        .request::<RouteNewAddress>();
}

event_channel! {
    /// Whether the host can be reached from anywhere, and by which address,
    /// whole on every change.
    RouteStateChanged = "route:state", state RouteState
}

request_channel! {
    /// Gives the host another address and answers it. The one before reaches
    /// nothing from then on, and what came by it is ended after the few
    /// seconds a phone needs to be told the new one. Refused while
    /// `reachAnywhere` is off.
    RouteNewAddress = "route:newAddress", () => RouteState
}

/// Whether a host can be reached from anywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RouteState {
    /// What reaches it, or null with the setting off. It stays the same until
    /// `route:newAddress` or another relay, however often the host is
    /// restarted or the setting turned off and on.
    pub address: Option<RouteAddress>,
    /// Whether the host is joined to a relay now. One that is not joins again
    /// by itself.
    pub joined: bool,
    /// Why the host cannot do it, as one sentence, or null.
    pub problem: Option<String>,
}

/// What a phone reaches a host by. Never logged or shown: its `Debug` says
/// nothing of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RouteAddress {
    /// The public key the host's end proves, as 64 hex digits.
    pub key: String,
    /// What each stream must open with, as 64 hex digits.
    pub secret: String,
    /// The URLs of every relay the host may be joined to.
    pub relays: Vec<String>,
}

impl fmt::Debug for RouteAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RouteAddress(..)")
    }
}

/// What the two ends of a route say to each other before SSH does.
///
/// A phone opens one stream on each connection. It sends the secret's
/// [`SECRET_LEN`](Self::SECRET_LEN) bytes, and the host answers
/// [`OPEN`](Self::OPEN) once the computer's SSH server has taken the
/// connection. Everything after those is SSH's. A host that will not serve it
/// closes the connection with one of the codes below.
pub struct RouteWire;

impl RouteWire {
    /// What the two ends agree they speak (ALPN).
    pub const PROTOCOL: &'static [u8] = b"floti/ssh/1";
    pub const SECRET_LEN: usize = 32;
    pub const OPEN: u8 = 1;
    /// The secret was wrong, or did not come in time.
    pub const REFUSED: u32 = 1;
    /// The computer's SSH server does not answer.
    pub const NO_SSH: u32 = 2;
    /// The address is no longer the host's, or the setting went off.
    pub const ENDED: u32 = 3;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_prints_nothing_of_itself() {
        let state = RouteState {
            address: Some(RouteAddress {
                key: "aa".repeat(32),
                secret: "bb".repeat(32),
                relays: vec!["https://relay.example".into()],
            }),
            joined: true,
            problem: None,
        };
        let printed = format!("{state:?}");
        assert!(printed.contains("RouteAddress(..)"), "{printed}");
        for part in ["aaaa", "bbbb", "relay.example"] {
            assert!(!printed.contains(part), "{printed}");
        }
    }
}
