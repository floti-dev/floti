//! The one contract between the Floti host and its clients.
//!
//! Every client builds against this crate: the desktop and the website through
//! the TypeScript it generates, the TUI by linking it, the phone through the
//! JSON Schema. It says nothing about how bytes get from one side to the other,
//! but it does say what they look like on the way: the session layer is part of
//! the contract, so every client encrypts and authenticates the same way. Each
//! side wraps it in its own transport, so there is no async runtime and no
//! OS-specific code here.
//!
//! The pieces, in the order a connection meets them:
//!
//! - [`noise`]: the Noise session, a handshake proving the device key and the
//!   pinned host key, then every byte sealed under keys fresh to the
//!   connection. Not in the generated schema: no message carries it.
//! - [`frame`]: length-prefixed CBOR, one [`Message`] per frame.
//! - [`handshake`] and [`version`]: `hello`, then `welcome` or `refused`; or,
//!   in place of `hello`, `restartAsk` or `restart`, answered with
//!   `restartState`.
//! - [`capability`] and [`delivery`]: what a client can draw, declared at
//!   connect, and the host sending it only what that covers.
//! - [`backend`]: which agent runs a session, and what each agent declares.
//! - [`channel`] and [`channels`]: every typed request, event and stream.
//! - [`subscription`]: snapshots and numbered events.
//! - [`flow`]: credit-based flow control for byte streams.
//! - [`push`]: the sealed message a host sends a phone that is not connected.
//!   Not in the generated schema either.
//! - [`phone_code`]: the code a host shows to add a phone. Not in the
//!   generated schema.
//! - [`generate`]: the JSON Schema and TypeScript that clients build against.
//!
//! Changes follow one rule: additions in a minor version, removals only in a
//! major one, after a minor that deprecates them ([`version`] says which
//! change is which, and [`record`] holds each version's contents).

pub mod backend;
pub mod bytes;
pub mod capability;
pub mod channel;
pub mod channels;
pub mod delivery;
pub mod early;
pub mod error;
pub mod flow;
pub mod frame;
pub mod generate;
pub mod handshake;
pub mod message;
pub mod noise;
pub mod phone_code;
pub mod push;
pub mod record;
pub mod subscription;
pub mod version;

pub use backend::{
    BackendDescriptor, BackendFeature, BackendId, Knowable, Support, WorkspacePart,
    WorkspaceSupport,
};
pub use bytes::Bytes;
pub use capability::{Capability, CapabilitySet};
pub use channel::{
    Catalogue, ChannelDecl, ChannelKind, EventChannel, KeyedChannel, RequestChannel, Router,
    StreamChannel,
};
pub use delivery::ClientChannels;
pub use error::ProtocolError;
pub use flow::{CreditReceiver, CreditSender, DEFAULT_INITIAL_CREDIT, Outbox};
pub use frame::{FrameDecoder, Framing, MAX_FRAME_LEN, encode_frame};
pub use handshake::HostIdentity;
pub use message::{Message, Payload};
pub use subscription::{Delivery, EventCursor, Topic};
pub use version::{KEEPER_LINK_VERSION, PROTOCOL_VERSION, ProtocolVersion, UpdateSide};
