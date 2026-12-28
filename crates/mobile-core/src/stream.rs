//! The connection under an SSH session, which ends when its [`Hold`] is
//! dropped. russh gives the connection to a task of its own, and dropping
//! what it answers with, or the wait for that, leaves the task running for as
//! long as the server stays silent.

use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use floti_route::{LastRelay, RouteStream, Way};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::oneshot;

use crate::heard::Heard;

/// A way to the SSH server, open.
pub enum Line {
    Tcp(TcpStream),
    Route(Box<RouteStream>),
}

impl Line {
    /// Which way it goes, for one that may go through a relay.
    pub fn way(&self) -> Option<Way> {
        match self {
            Self::Tcp(_) => None,
            Self::Route(route) => Some(route.way()),
        }
    }

    /// The relay that led there, where one did.
    pub fn relay(&self) -> Option<LastRelay> {
        match self {
            Self::Tcp(_) => None,
            Self::Route(route) => route.relay().cloned(),
        }
    }
}

/// Does `$act` with whichever stream a [`Line`] has.
macro_rules! on_line {
    ($line:expr, $stream:ident => $act:expr) => {
        match $line {
            Line::Tcp($stream) => {
                let $stream = Pin::new($stream);
                $act
            }
            Line::Route($stream) => {
                let $stream = Pin::new($stream);
                $act
            }
        }
    };
}

/// Keeps a [`HeldStream`] open. Dropped, the stream reads as ended and takes
/// nothing more, so whatever task has it ends.
pub struct Hold {
    _open: oneshot::Sender<Infallible>,
    negotiating: Arc<AtomicBool>,
}

impl Hold {
    /// Whether an SSH server answered. The client writes its version first
    /// and again only once it has read the server's, so a write that follows
    /// a read is the key exchange beginning.
    pub fn negotiating(&self) -> bool {
        self.negotiating.load(Ordering::Relaxed)
    }
}

/// A [`Line`] that lasts as long as its [`Hold`].
pub struct HeldStream {
    line: Line,
    /// `None` once the hold was dropped.
    held: Option<oneshot::Receiver<Infallible>>,
    has_answered: bool,
    heard: Arc<Heard>,
    negotiating: Arc<AtomicBool>,
}

impl HeldStream {
    /// `heard` is told of what comes by `line`.
    pub fn new(line: Line, heard: Arc<Heard>) -> (Self, Hold) {
        let (open, held) = oneshot::channel();
        let negotiating = Arc::new(AtomicBool::new(false));
        let stream = Self {
            line,
            held: Some(held),
            has_answered: false,
            heard,
            negotiating: Arc::clone(&negotiating),
        };
        let hold = Hold {
            _open: open,
            negotiating,
        };
        (stream, hold)
    }

    /// Whether the hold was dropped. Where it was not, `cx` is woken when it
    /// is.
    fn let_go(&mut self, cx: &mut Context<'_>) -> bool {
        if let Some(held) = &mut self.held
            && Pin::new(held).poll(cx).is_ready()
        {
            self.held = None;
        }
        self.held.is_none()
    }
}

impl AsyncRead for HeldStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.let_go(cx) {
            return Poll::Ready(Ok(()));
        }
        let before = buf.filled().len();
        let read = on_line!(&mut self.line, stream => stream.poll_read(cx, buf));
        let came = buf.filled().len() - before;
        if came > 0 {
            self.has_answered = true;
            self.heard.note(came);
        }
        read
    }
}

impl AsyncWrite for HeldStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.let_go(cx) {
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        if self.has_answered {
            self.negotiating.store(true, Ordering::Relaxed);
        }
        on_line!(&mut self.line, stream => stream.poll_write(cx, buf))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        on_line!(&mut self.line, stream => stream.poll_flush(cx))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        on_line!(&mut self.line, stream => stream.poll_shutdown(cx))
    }
}
