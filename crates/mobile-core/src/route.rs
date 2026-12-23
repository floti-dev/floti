//! The address a computer's host is reached by from anywhere, as the app keeps
//! it and gives it back.

use std::fmt;

use floti_protocol::channels::route::RouteAddress;
use serde::Deserialize;

/// What the host said of itself on `route:state`. It is a secret, kept with
/// the pins and as they are, and its `Debug` says nothing of it.
#[derive(Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Route {
    pub key: String,
    pub secret: String,
    pub relays: Vec<String>,
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Route(..)")
    }
}

impl From<Route> for RouteAddress {
    fn from(route: Route) -> Self {
        let Route {
            key,
            secret,
            relays,
        } = route;
        Self {
            key,
            secret,
            relays,
        }
    }
}

/// The phone moved to another network: the connections through a relay find
/// their way anew at once, where they would notice only as they fall silent.
#[uniffi::export]
pub fn network_changed() {
    floti_route::network_changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_prints_nothing_of_itself() {
        let route = Route {
            key: "aa".repeat(32),
            secret: "bb".repeat(32),
            relays: vec!["https://relay.example".to_owned()],
        };
        assert_eq!(format!("{route:?}"), "Route(..)");
        assert_eq!(
            format!("{:?}", RouteAddress::from(route)),
            "RouteAddress(..)"
        );
    }
}
