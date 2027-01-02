//! The phone app's half of a connection to a Floti host.
//!
//! The app is React Native, on Android and iOS; this crate is everything it
//! needs to talk to a host, so the protocol is never written a second time.
//! It runs `floti connect` on the host's computer over SSH, as a computer
//! does with the user's own `ssh`, and speaks `floti-protocol` through it. Or,
//! added by a code, it goes to the host by its own door, with no SSH between.
//!
//! - [`signature`]: a keystore's ECDSA signature as SSH writes it.
//! - [`ssh`]: the SSH half: the server's key held to its pin, the user
//!   authenticated through the keystore, and `floti connect` run.
//! - `ways`: the user's address and the route through a relay, raced.
//! - [`route`]: that route's address, as the app keeps it.
//! - [`door`]: the host's own door, and the code that adds the phone there.
//! - `reach`: the TCP connection made, by tries that overlap.
//! - `stream`: the connection under it, which ends with whoever holds it.
//! - [`floti`]: which floti is run there, on the login's PATH or not.
//! - [`session`]: the Noise handshake over it, then `hello`.
//! - [`add_key`](mod@add_key): the phone's key added to a computer, over a
//!   login with a password the user typed for it.
//! - [`authorized_keys`]: what is run there to add it.
//! - [`connection`]: the [`Connection`](connection::Connection) the app holds.
//! - `router`: which request, subscription or stream each message is
//!   for, with the gaps and the credit.
//! - [`steps`]: how long each step of connecting took.
//! - [`packed`]: a payload as the app sends one and is given one.
//! - [`listeners`]: what the app is told, and how it is given it.
//! - `registry`: the app's open connection to each host.
//! - [`ports`]: a session's port, open at the phone's own loopback.
//! - [`wait`]: a wait that goes on while the app is behind another.
//! - [`terminal`]: the terminals the phone draws itself, read here and never
//!   given to JavaScript.
//! - [`push`]: a message a host sent through the phone's push service opened,
//!   and what is answered from its notification.
//! - `android`: that, as the app's Kotlin calls it where no JavaScript runs.
//! - [`error`]: what can go wrong, typed so the app can say what to do.
//!
//! The phone's SSH key never enters this crate. The OS keystore holds it, and
//! the app hands over its public point and a [`SshSigner`] that asks the
//! keystore to sign.
//!
//! A password is in it only while [`add_key()`] logs in with it once.

pub mod add_key;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod apple;
pub mod authorized_keys;
pub mod connection;
pub mod door;
pub mod error;
pub mod floti;
mod heard;
mod keys;
pub mod listeners;
mod mailbox;
pub mod packed;
pub mod ports;
pub mod push;
mod reach;
mod registry;
pub mod route;
mod router;
pub mod session;
pub mod signature;
pub mod ssh;
pub mod steps;
mod stream;
pub mod terminal;
mod wait;
mod ways;

pub use add_key::{AddKeyOptions, add_key};
pub use connection::{
    ConnectOptions, Connected, Connection, Fingerprints, LastWay, Pins, Reach, Received, Stream,
    Subscription,
};
pub use door::{Door, HostCode, door_let_go, read_code};
pub use error::{
    AddKeyError, CodeError, ConnectError, KeyError, ListenerError, OutOfDate, RequestError,
    SignError,
};
pub use keys::{authorized_key, key_fingerprint, new_device_key};
pub use listeners::{
    CloseReason, ConnectionListener, ConnectionState, SnapshotCame, StreamListener,
    SubscriptionListener,
};
pub use packed::{BytesAt, Packed};
pub use ports::{OpenPort, PortError, open_port};
pub use route::{Route, network_changed};
pub use router::{StreamEnd, SubscriptionEnd};
pub use ssh::SshSigner;
pub use steps::StepTimes;
pub use terminal::{
    TerminalKey, TerminalKind, TerminalListener, TerminalModes, TerminalStream, TerminalWheel,
    terminal_held, terminal_modes, terminals_let_go,
};
pub use wait::wait;

uniffi::setup_scaffolding!();
