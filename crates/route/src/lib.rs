//! The way to a Floti host from anywhere, through a relay, on iroh. This is
//! what its two ends share: the host's, which answers (`floti-host`'s `route`),
//! and the phone's, which dials the computer's SSH server ([`dial`]) or the
//! host itself ([`dial_host`], [`dial_known`]).
//!
//! - It contacts the relays of the address it is given, and nothing else.
//!   Nothing is published or looked up, no port mapping is asked of a router,
//!   and names are looked up as the system does ([`names`]): iroh's own
//!   resolver falls back to public name servers.
//! - An address names every relay the host may be joined to. The host joins
//!   the one that answers it fastest and may move to another; the phone sends
//!   its first packets through all of them. So the address stays good, and no
//!   service has to be asked where the host is.
//! - A relay passes on what it cannot read, and the two ends go on directly
//!   once they find a way.
//! - Nothing of an address, a key or a secret is in an error or a `Debug` here.
//!   iroh's own types do print addresses and keys, so none is ever printed.

mod dial;
mod endpoint;
mod kept;
mod names;
#[cfg(feature = "testkit")]
pub mod testkit;

pub use dial::{
    Closing, DialError, DoorRefusal, LastRelay, LastTime, RouteStream, Trying, Way, dial,
    dial_host, dial_known,
};
pub use endpoint::{BadAddress, Host, bind_host, public_relays, relay_problem, trust};
pub use iroh::endpoint::{Connection, Incoming, IncomingZeroRttConnection, RecvStream, SendStream};
pub use kept::{Kept, Visit, network_changed};
