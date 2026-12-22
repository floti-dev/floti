//! The phone app's half of a connection to a Floti host.
//!
//! The app is React Native, on Android and iOS; this crate is everything it
//! needs to talk to a host, so the protocol is never written a second time.
//! It runs `floti connect` on the host's computer over SSH, as a computer
//! does with the user's own `ssh`, and speaks `floti-protocol` through it.
//!
//! - [`signature`]: a keystore's ECDSA signature as SSH writes it.
//! - [`ssh`]: the SSH half: the server's key held to its pin, the user
//!   authenticated through the keystore, and `floti connect` run.
//! - `stream`: the TCP connection under it, which ends with whoever holds it.
//! - [`floti`]: which floti is run there, on the login's PATH or not.
//! - [`session`]: the Noise handshake over it, then `hello`.
//! - [`connection`]: the [`Connection`](connection::Connection) the app holds.
//! - `router`: which request, subscription or stream each message is
//!   for, with the gaps and the credit.
//! - [`listeners`]: what the app is told, and how it is given it.
//! - [`error`]: what can go wrong, typed so the app can say what to do.
//!
//! The phone's SSH key never enters this crate. The OS keystore holds it, and
//! the app hands over its public point and a [`SshSigner`] that asks the
//! keystore to sign.

pub mod connection;
pub mod error;
pub mod floti;
mod keys;
pub mod listeners;
mod mailbox;
mod router;
pub mod session;
pub mod signature;
pub mod ssh;
mod stream;

pub use connection::{
    ConnectOptions, Connected, Connection, Fingerprints, Pins, Stream, Subscription,
};
pub use error::{ConnectError, KeyError, ListenerError, OutOfDate, RequestError, SignError};
pub use keys::{authorized_key, key_fingerprint, new_device_key};
pub use listeners::{
    CloseReason, ConnectionListener, ConnectionState, StreamListener, SubscriptionListener,
};
pub use router::{StreamEnd, SubscriptionEnd};
pub use ssh::SshSigner;

uniffi::setup_scaffolding!();
