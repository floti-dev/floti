//! The TCP connection under an SSH session, which ends when its [`Hold`] is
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

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::oneshot;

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

/// A TCP connection that lasts as long as its [`Hold`].
pub struct HeldStream {
    tcp: TcpStream,
    /// `None` once the hold was dropped.
    held: Option<oneshot::Receiver<Infallible>>,
    heard: bool,
    negotiating: Arc<AtomicBool>,
}

impl HeldStream {
    pub fn new(tcp: TcpStream) -> (Self, Hold) {
        let (open, held) = oneshot::channel();
        let negotiating = Arc::new(AtomicBool::new(false));
        let stream = Self {
            tcp,
            held: Some(held),
            heard: false,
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
        let read = Pin::new(&mut self.tcp).poll_read(cx, buf);
        self.heard |= buf.filled().len() > before;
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
        if self.heard {
            self.negotiating.store(true, Ordering::Relaxed);
        }
        Pin::new(&mut self.tcp).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}
