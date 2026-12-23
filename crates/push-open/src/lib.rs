//! Opens what a host sent through the phone's push service
//! ([`floti_protocol::push`]) and says what becomes of its session's
//! notification.
//!
//! It is a crate of its own because it runs where the app may not be: Android's
//! Kotlin reaches it through `floti-mobile-core`, and an iPhone's notification
//! extension, a process of its own with 24 MB for all it does, links it alone
//! through the C function in `c` (the `c` feature, with its header in
//! `include`). So it depends on the protocol and on next to nothing else, and
//! is given the messages' key and the hosts' pinned ones ([`Keys`]), never the
//! phone's device key.
//!
//! - [`open`] is for a phone that may show nothing: a message that came before
//!   is nothing.
//! - [`open_or_newest`] is for an iPhone, which shows something for every
//!   message it is sent: one that came before is the newest of its place again,
//!   silently.
//!
//! `marks` remembers what was told, so nothing is told twice or over something
//! newer. Nothing here logs.

#[cfg(feature = "c")]
mod c;
mod marks;
mod opening;

use floti_protocol::noise::{KEY_LEN, KeyPair, NoiseError, PrivateKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use zeroize::Zeroizing;

#[cfg(feature = "c")]
pub use c::floti_push_open;
pub use opening::{Note, Told, open, open_or_newest};

/// What a message is opened with, as the app writes it. It is part of what an
/// Android phone keeps for its notifications, whose other fields are passed
/// over.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keys {
    /// The private half of the pair made for messages alone.
    pub message_key: Vec<u8>,
    #[serde(deserialize_with = "each_readable")]
    pub hosts: Vec<Host>,
}

/// Reads a list's items each by itself, and leaves out one that cannot be: a
/// host the app writes in a way this does not know keeps no other from the
/// phone.
///
/// # Errors
///
/// When it is no list.
pub fn each_readable<'de, D, T>(from: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let items = Vec::<serde_json::Value>::deserialize(from)?;
    let read = items.into_iter().map(serde_json::from_value);
    Ok(read.filter_map(Result::ok).collect())
}

/// A host the app has connected to before, so its key is known.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    /// The app's own id for it.
    pub id: String,
    pub name: String,
    pub floti_host_key: String,
}

/// The pair whose private half is `key`, as the phone keeps it.
///
/// # Errors
///
/// When it is not a private key.
pub fn message_pair(key: &[u8]) -> Result<KeyPair, NoiseError> {
    let key = <[u8; KEY_LEN]>::try_from(key).map_err(|_| NoiseError::InvalidKey)?;
    KeyPair::from_private(PrivateKey::from_bytes(*Zeroizing::new(key)))
}
