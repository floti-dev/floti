//! How a phone asks to be told of its sessions while it is not connected:
//! `push:register` and `push:unregister`.
//!
//! A phone that is registered is sent a sealed message ([`crate::push`]) when
//! a session needs a person or finishes. The host hands it to the relay in
//! its `pushRelay` setting, which hands it to the phone's push service.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bytes::Bytes;
use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<PushRegister>()
        .request::<PushUnregister>();
}

/// The length of [`PushRegistration::key`].
pub const PUSH_KEY_LEN: usize = 32;

/// The longest [`PushAddress::kind`] and [`PushAddress::value`] a host takes,
/// in bytes.
pub const PUSH_ADDRESS_KIND_BYTES: usize = 32;
pub const PUSH_ADDRESS_VALUE_BYTES: usize = 2048;

request_channel! {
    /// Tells the host where to send this device's messages. One device has
    /// one registration, by the key it proved in the handshake: a new one
    /// takes the place of the one before. A phone sends it on every
    /// connection, as a host forgets one that is not renewed. Added in 4.21.
    PushRegister = "push:register", PushRegistration => ()
}

request_channel! {
    /// Forgets this device's registration, where it has one. Added in 4.21.
    PushUnregister = "push:unregister", () => ()
}

/// Where a phone's messages go, and the key they are sealed for. Added in
/// 4.21.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PushRegistration {
    pub address: PushAddress,
    /// The public half of the X25519 pair the phone made for messages alone,
    /// 32 bytes.
    pub key: Bytes,
}

/// A phone's address at its push service. Whoever has it can send the phone
/// messages it cannot open, so it is never logged or shown: its `Debug` says
/// only its kind. Added in 4.21.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PushAddress {
    /// The push service, such as `fcm`. The relay knows which there are.
    pub kind: String,
    /// The address, which only that service reads.
    pub value: String,
}

impl fmt::Debug for PushAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PushAddress({}, ..)", self.kind)
    }
}
