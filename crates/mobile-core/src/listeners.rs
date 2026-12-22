//! The app's listeners, which JavaScript implements, and the task that serves
//! each. A listener's method is a promise there: the next call is made once
//! it has settled, so a listener is given things in order, one at a time.

use std::sync::{Arc, Weak};

use floti_protocol::Payload;

use crate::connection::Shared;
use crate::error::{ConnectError, ListenerError};
use crate::mailbox::Receiver;
use crate::router::{Incoming, StreamEnd, SubscriptionEnd, Update};

/// The most bytes a stream's listener is given at once.
const TAKE: usize = 64 * 1024;

/// Where a connection stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectionState {
    Connecting,
    /// Connecting still: the SSH login is done, and floti is asked for there.
    LoggedIn,
    Ready,
    /// It has ended and stays ended: the app makes another to try again.
    Closed {
        reason: CloseReason,
    },
}

/// Why a connection ended.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CloseReason {
    /// The app closed it.
    ByApp,
    /// It was never made.
    NotConnected { error: ConnectError },
    /// The host closed it, as one that stops or restarts does.
    HostClosed,
    /// It broke: the network went, or the SSH server ended it.
    Lost { reason: String },
}

/// Told where the connection stands.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ConnectionListener: Send + Sync {
    async fn state_changed(&self, state: ConnectionState) -> Result<(), ListenerError>;
}

/// Given one subscription's state and events, as JSON.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait SubscriptionListener: Send + Sync {
    /// The channel's whole state, in place of everything given before. A
    /// channel that carries state starts with one, and gives another after
    /// events were missed.
    async fn snapshot(&self, state_json: String) -> Result<(), ListenerError>;

    /// The next event.
    async fn event(&self, payload_json: String) -> Result<(), ListenerError>;

    /// Events were missed on a channel that carries no state to give again:
    /// whatever is kept from them is to be asked for afresh.
    async fn missed(&self) -> Result<(), ListenerError>;

    /// Nothing more comes. Not called when the app unsubscribes.
    async fn ended(&self, reason: SubscriptionEnd) -> Result<(), ListenerError>;
}

/// Given one stream's bytes.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait StreamListener: Send + Sync {
    /// The next bytes. The host may send as many more once this has settled,
    /// so a screen that settles it when it has drawn them holds the host to
    /// its pace.
    async fn data(&self, bytes: Vec<u8>) -> Result<(), ListenerError>;

    /// Nothing more comes. Not called when the app closes the stream.
    async fn ended(&self, reason: StreamEnd) -> Result<(), ListenerError>;
}

/// Serves the connection's listener. What it throws changes nothing here.
pub(crate) async fn serve_states(
    mut states: Receiver<ConnectionState>,
    listener: Arc<dyn ConnectionListener>,
) {
    while let Some(state) = states.next().await {
        let _ = listener.state_changed(state).await;
    }
}

/// Serves subscription `handle`'s listener until it ends. One that throws
/// has lost what it was given, so its subscription ends.
pub(crate) async fn serve_subscription(
    handle: u64,
    mut updates: Receiver<Update>,
    listener: Arc<dyn SubscriptionListener>,
    connection: Weak<Shared>,
) {
    while let Some(update) = updates.next().await {
        let given = match update {
            Update::Snapshot(state) => match to_json(&state) {
                Ok(json) => listener.snapshot(json).await,
                Err(err) => Err(err),
            },
            Update::Event(payload) => match to_json(&payload) {
                Ok(json) => listener.event(json).await,
                Err(err) => Err(err),
            },
            Update::Missed => listener.missed().await,
            Update::Behind => {
                if let Some(connection) = connection.upgrade() {
                    connection.with(|router| router.start(handle));
                }
                Ok(())
            }
            Update::Ended(reason) => {
                let _ = listener.ended(reason).await;
                return;
            }
        };
        if let Err(ListenerError::Threw { reason }) = given {
            if let Some(connection) = connection.upgrade() {
                connection.with(|router| router.unsubscribe(handle));
            }
            let _ = listener.ended(SubscriptionEnd::Failed { reason }).await;
            return;
        }
    }
}

/// Serves `stream`'s listener until it ends, giving the host credit for what
/// the listener is done with.
pub(crate) async fn serve_stream(
    stream: u64,
    mut incoming: Receiver<Incoming>,
    listener: Arc<dyn StreamListener>,
    connection: Weak<Shared>,
) {
    while let Some(next) = incoming.next().await {
        let mut bytes = match next {
            Incoming::Data(bytes) => bytes,
            Incoming::Ended(reason) => {
                let _ = listener.ended(reason).await;
                return;
            }
        };
        // Many small pieces cross into JavaScript as one.
        while let Some(Incoming::Data(more)) = incoming.next_if(
            |next| matches!(next, Incoming::Data(more) if bytes.len() + more.len() <= TAKE),
        ) {
            bytes.extend_from_slice(&more);
        }
        let len = bytes.len();
        let given = listener.data(bytes).await;
        let connection = connection.upgrade();
        if let Err(ListenerError::Threw { reason }) = given {
            if let Some(connection) = connection {
                connection.with(|router| router.close_stream(stream));
            }
            let _ = listener.ended(StreamEnd::Failed { reason }).await;
            return;
        }
        if let Some(connection) = connection {
            connection.with(|router| router.taken(stream, len));
        }
    }
}

fn to_json(payload: &Payload) -> Result<String, ListenerError> {
    serde_json::to_string(payload).map_err(|err| ListenerError::Threw {
        reason: err.to_string(),
    })
}
