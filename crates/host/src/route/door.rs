//! The host's own door: a phone that comes for the host itself, handed to
//! whoever serves it, who says whether it is let in.

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::Arc;

use floti_protocol::channels::route::HostWire;
use floti_protocol::phone_code::CODE_SECRET_LEN;
use floti_route::IncomingZeroRttConnection;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout, timeout_at};
use zeroize::Zeroizing;

use super::unproven::Place;
use super::{CLOSE_WAIT, Caller, NO_REASON, gate};
use crate::platform::socket::LocalStream;

/// A connection being served.
pub type Serving = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Serves those who come for the host itself.
pub trait Door: Send + Sync {
    /// Serves `arrival` until it has gone. Until it is let in
    /// ([`Entrance::open`]) this may be dropped at any moment. From then on it
    /// is run to its end.
    fn serve(&self, arrival: Arrival) -> Serving;
}

/// Somebody who has come for the host and proven nothing yet.
pub struct Arrival {
    /// What the handshake goes over next, from its first byte.
    pub stream: LocalStream,
    /// The secret of the code it says it was shown.
    pub secret: Option<Zeroizing<[u8; CODE_SECRET_LEN]>>,
    /// It came before QUIC's handshake was through, and so may be a copy. Only
    /// what may come twice is answered.
    pub maybe_a_copy: bool,
    pub entrance: Entrance,
}

/// How whoever serves an [`Arrival`] lets it in or does not.
pub struct Entrance {
    connection: IncomingZeroRttConnection,
    carried: Arc<Semaphore>,
    /// Told once, as it is let in.
    opened: Option<oneshot::Sender<Opened>>,
}

struct Opened {
    /// Resolves with `Ok` when the phone is removed.
    removed: oneshot::Receiver<()>,
    /// Its place among those carried.
    _room: OwnedSemaphorePermit,
}

impl Entrance {
    /// Room for one more connection, for [`open`](Self::open).
    pub fn room(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.carried).try_acquire_owned().ok()
    }

    /// It is let in: the limits on who has proven nothing are no longer its,
    /// and it stays until it goes or `removed` ends it.
    pub fn open(&mut self, room: OwnedSemaphorePermit, removed: oneshot::Receiver<()>) {
        if let Some(opened) = self.opened.take() {
            let _ = opened.send(Opened {
                removed,
                _room: room,
            });
        }
    }

    /// It is not let in, for the reason `code` says ([`HostWire`]). Call it
    /// while its stream is still held: the stream's end would else reach the
    /// phone before the reason.
    pub fn refuse(&self, code: u32) {
        self.connection.close(code.into(), b"");
    }
}

/// Serves whoever `connection` is from by `door`, until they, their removal or
/// `closing` ends it. Answers what to close it with. Until they are let in
/// they hold `place`, and have until `deadline`.
pub async fn serve(
    connection: &IncomingZeroRttConnection,
    mut place: Place,
    door: &dyn Door,
    carried: Arc<Semaphore>,
    mut closing: watch::Receiver<bool>,
    deadline: Instant,
) -> u32 {
    let (opened, mut let_in) = oneshot::channel();
    let arrives = async {
        let stream = timeout_at(deadline, connection.accept_bi()).await;
        let (send, mut recv) = stream.ok()?.ok()?;
        match gate::caller(&mut recv, deadline).await {
            // A code works once.
            Caller::Phone(Some(_)) if recv.is_0rtt() => None,
            Caller::Phone(secret) => Some(Ok((send, recv, secret))),
            Caller::Stranger => Some(Err(HostWire::NOT_LET_IN)),
            Caller::Silent => None,
        }
    };
    let arrived = tokio::select! {
        arrived = arrives => arrived,
        () = place.given_up() => None,
        _ = closing.wait_for(|closing| *closing) => None,
    };
    let (send, recv, secret) = match arrived {
        Some(Ok(arrived)) => arrived,
        Some(Err(code)) => return code,
        None => return NO_REASON,
    };
    let maybe_a_copy = recv.is_0rtt();
    // iroh looks for a direct way once somebody has waited for this.
    let through = connection.clone();
    tokio::spawn(async move { through.handshake_completed().await.map(drop) });
    let sent = send.stopped();
    let mut serving = pin!(door.serve(Arrival {
        stream: Box::pin(tokio::io::join(recv, send)),
        secret,
        maybe_a_copy,
        entrance: Entrance {
            connection: connection.clone(),
            carried,
            opened: Some(opened),
        },
    }));
    let (mut inside, served) = tokio::select! {
        // First: once it is let in it is served to its end.
        biased;
        Ok(inside) = &mut let_in => (inside, false),
        // It may have been let in and gone at once. What it was not let in for
        // has been said.
        () = &mut serving => match let_in.try_recv() {
            Ok(inside) => (inside, true),
            Err(_) => return NO_REASON,
        },
        () = place.given_up() => return NO_REASON,
        _ = closing.wait_for(|closing| *closing) => return NO_REASON,
        () = sleep_until(deadline) => return NO_REASON,
    };
    drop(place);
    floti_route::trust(connection);
    let ended = tokio::select! {
        biased;
        () = std::future::ready(()), if served => None,
        () = &mut serving => None,
        Ok(()) = &mut inside.removed => Some(HostWire::NOT_LET_IN),
        _ = closing.wait_for(|closing| *closing) => Some(NO_REASON),
    };
    match ended {
        Some(code) => {
            connection.close(code.into(), b"");
            serving.await;
            code
        }
        None => {
            // Closing drops what the phone has not yet taken.
            let _ = timeout(CLOSE_WAIT, sent).await;
            NO_REASON
        }
    }
}
