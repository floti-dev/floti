//! A route of the listener that is no family of tools: what is asked at it is
//! handed on as it came, and its answer goes back as it comes.
//!
//! A request passes the same checks in the same order as one for a family:
//! where it comes from, its token, whether that token's grant names the route,
//! its method and its size. Only then is its body read, and its token is looked
//! at again after that, as a body can take longer than its session lasts.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use http::{Method, Response};
use http_body_util::combinators::BoxBody;
use hyper::body::{Body, Frame};
use tokio::sync::mpsc;

use super::Caller;

/// What a request is answered.
pub type Answer = Response<BoxBody<Bytes, Infallible>>;

pub type AnswerFuture<'a> = Pin<Box<dyn Future<Output = Answer> + Send + 'a>>;

/// Whether the token of a request is still good. A route asks it once more
/// after the request is one [`DirectRoute::left`] gives up, so that no session
/// ends unseen in between.
pub type Holds = Arc<dyn Fn() -> bool + Send + Sync>;

/// A request that passed every check.
pub struct DirectRequest {
    /// Who asks, as the token says.
    pub caller: Caller,
    /// GET or POST.
    pub method: Method,
    /// What follows [`DirectRoute::prefix`], such as `/v1/models`.
    pub path: String,
    pub body: Bytes,
    pub holds: Holds,
}

/// A route that answers for itself.
pub trait DirectRoute: Send + Sync + 'static {
    /// What a grant that reaches it calls it. No family has this name.
    fn name(&self) -> &str;

    /// What every path of it begins with, such as `/local-models`.
    fn prefix(&self) -> &str;

    /// The largest body it takes.
    fn max_body(&self) -> usize;

    /// Answers one request. Dropping the future or the answer's body gives it
    /// up: nobody waits for it any more.
    fn answer(&self, request: DirectRequest) -> AnswerFuture<'_>;

    /// `grant` is revoked: what its session still asks is to be given up.
    fn left(&self, grant: super::GrantId);

    /// The listener has stopped: nothing is asked any more.
    fn close(&self);
}

/// Where a program finds a [`DirectRoute`], and the token it says there.
/// Given to a launch, and shown nowhere: `Debug` leaves the token out.
#[derive(Clone, PartialEq, Eq)]
pub struct DirectAccess {
    /// With no slash at its end.
    pub url: String,
    pub token: String,
}

impl std::fmt::Debug for DirectAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirectAccess")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// A body made of the pieces a channel brings, over when the channel is.
pub struct StreamBody(mpsc::Receiver<Bytes>);

impl StreamBody {
    pub fn new(pieces: mpsc::Receiver<Bytes>) -> Self {
        Self(pieces)
    }
}

impl Body for StreamBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0
            .poll_recv(cx)
            .map(|piece| piece.map(|piece| Ok(Frame::data(piece))))
    }
}
