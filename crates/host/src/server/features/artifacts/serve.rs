//! The pages the links of artifacts open: one listener on this computer's
//! loopback for each reach, up while anything is shared there, which the
//! sharer ([`crate::server::features::shares`]) leads its visitors to.
//!
//! It answers `GET` and `HEAD` of `/<link's id>/<file>` from the artifact's
//! newest version, and nothing else: anything that is not behind a link of
//! that reach now is a 404, and so is what is asked for under another name
//! than this computer's, as a web page that has found the port would. Each
//! request asks the store, so a link that was stopped answers no more, on a
//! connection that was open before too.
//!
//! A file is served with the headers it has in the app ([`HEADERS`]), and with
//! a few for the open web.

use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Weak};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use floti_protocol::channels::artifacts::ArtifactFile;
use http::header::{
    ALLOW, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HOST, IF_NONE_MATCH, LOCATION,
};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::{Body, Frame, SizeHint};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::{JoinHandle, JoinSet};

use super::HEADERS;
use super::book::ArtifactBook;
use super::links::Linked;
use super::page::percent_decoded;
use crate::plugins::pages::PLAIN;
use crate::server::features::shares::Reach;

/// How long a connection may take to send a request's headers.
const HEADER_PATIENCE: Duration = Duration::from_secs(10);

/// How long one connection lasts: whoever takes longer over a page asks again.
const CONNECTION_PATIENCE: Duration = Duration::from_secs(10 * 60);

/// How many connections are served at once. The next waits for one to end.
const CONNECTIONS_MAX: usize = 256;

/// What a file is served with besides [`HEADERS`]: its address is a secret of
/// whoever has it, so no other site is told of it and no search engine lists
/// it, and a visitor's copy is asked about each time, as a version may have
/// followed or the link been stopped.
const ON_THE_WEB: &[(&str, &str)] = &[
    ("Cache-Control", "no-cache"),
    ("Referrer-Policy", "no-referrer"),
    ("X-Content-Type-Options", "nosniff"),
    ("X-Robots-Tag", "noindex"),
];

type Answer = Response<BoxBody<Bytes, io::Error>>;

/// A listener on loopback, until it is dropped, which ends its connections.
pub(crate) struct Door {
    pub at: SocketAddr,
    serving: JoinHandle<()>,
}

impl Door {
    pub(crate) fn new(at: SocketAddr, serving: JoinHandle<()>) -> Self {
        Self { at, serving }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

/// Serves what is linked for `reach` to whoever asks for it under `name`.
/// Once the artifacts are gone there is nothing here. Call it from inside a
/// Tokio runtime.
pub(crate) fn open_door(book: Weak<ArtifactBook>, reach: Reach, name: &str) -> io::Result<Door> {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let listener = TcpListener::from_std(listener)?;
    let at = listener.local_addr()?;
    let pages = Arc::new(Pages {
        book,
        reach,
        name: name.to_owned(),
    });
    Ok(Door::new(at, tokio::spawn(serve(listener, pages))))
}

async fn serve(listener: TcpListener, pages: Arc<Pages>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept(), if connections.len() < CONNECTIONS_MAX => match accepted {
                Ok((stream, _)) => {
                    connections.spawn(connection(stream, Arc::clone(&pages)));
                }
                // A connection that failed before it was accepted, or the
                // OS out of sockets for a moment: neither ends the listener.
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            },
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
}

async fn connection(stream: TcpStream, pages: Arc<Pages>) {
    let service = service_fn(move |request| {
        let pages = Arc::clone(&pages);
        async move { Ok::<_, Infallible>(pages.answer(&request).await) }
    });
    let served = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_PATIENCE)
        .serve_connection(TokioIo::new(stream), service);
    let _ = tokio::time::timeout(CONNECTION_PATIENCE, served).await;
}

struct Pages {
    book: Weak<ArtifactBook>,
    reach: Reach,
    /// The name this computer's links stand under.
    name: String,
}

impl Pages {
    async fn answer<B>(&self, request: &Request<B>) -> Answer {
        if !self.is_asked_by_name(request.headers()) {
            return not_found();
        }
        if request.method() != Method::GET && request.method() != Method::HEAD {
            let mut answer = plain(StatusCode::METHOD_NOT_ALLOWED, "GET and HEAD only.");
            answer
                .headers_mut()
                .insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
            return answer;
        }
        let below = request.uri().path().trim_start_matches('/');
        let (id, path) = match below.split_once('/') {
            Some((id, path)) => (id, Some(path)),
            None => (below, None),
        };
        let Some(asked) = percent_decoded(path.unwrap_or_default()) else {
            return not_found();
        };
        let (book, reach, link) = (Weak::clone(&self.book), self.reach, id.to_owned());
        let found = off_the_runtime(move || {
            let book = book.upgrade()?;
            let linked = book.linked(reach, &link, &asked).ok()??;
            let first = piece(&book, &linked, 0)?;
            Some((linked, first))
        })
        .await;
        let Some((linked, first)) = found else {
            return not_found();
        };
        if path.is_none() {
            // What the page names stands beside it only below its own folder.
            let mut answer = plain(StatusCode::PERMANENT_REDIRECT, "");
            if let Ok(to) = HeaderValue::from_str(&format!("/{id}/")) {
                answer.headers_mut().insert(LOCATION, to);
            }
            // Not kept: the link may be stopped.
            return answer;
        }
        self.file(request, linked, first)
    }

    /// `linked`, of which `first` is the first piece.
    fn file<B>(&self, request: &Request<B>, linked: Linked, first: ArtifactFile) -> Answer {
        let tag = format!("\"{}\"", linked.file.sha256);
        let known = request
            .headers()
            .get_all(IF_NONE_MATCH)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            // A proxy that packs an answer makes its tag a weak one.
            .any(|value| value.trim().trim_start_matches("W/") == tag);
        let total = first.total_bytes;
        let mut answer = Response::new(if known || request.method() == Method::HEAD {
            empty()
        } else {
            self.body(linked, first.body.0, total)
        });
        let headers = answer.headers_mut();
        for (name, value) in HEADERS.iter().chain(ON_THE_WEB) {
            if let Ok(name) = HeaderName::from_bytes(name.as_bytes()) {
                headers.insert(name, HeaderValue::from_static(value));
            }
        }
        for (name, value) in [(ETAG, &tag), (CONTENT_TYPE, &first.content_type)] {
            if let Ok(value) = HeaderValue::from_str(value) {
                headers.insert(name, value);
            }
        }
        if known {
            *answer.status_mut() = StatusCode::NOT_MODIFIED;
        } else {
            headers.insert(CONTENT_LENGTH, total.into());
        }
        answer
    }

    /// A file's bytes, read piece by piece as the visitor takes them.
    fn body(&self, linked: Linked, first: Vec<u8>, total: u64) -> BoxBody<Bytes, io::Error> {
        let mut read = first.len() as u64;
        if read >= total {
            return Full::new(Bytes::from(first))
                .map_err(|never| match never {})
                .boxed();
        }
        let (pieces, body) = mpsc::channel(1);
        let book = Weak::clone(&self.book);
        tokio::spawn(async move {
            let mut next = Ok(Bytes::from(first));
            let linked = Arc::new(linked);
            loop {
                let failed = next.is_err();
                if pieces.send(next).await.is_err() || failed || read >= total {
                    return;
                }
                let (book, linked) = (Weak::clone(&book), Arc::clone(&linked));
                let piece = off_the_runtime(move || {
                    let book = book.upgrade()?;
                    piece(&book, &linked, read)
                });
                next = match piece.await {
                    Some(piece) if !piece.body.0.is_empty() => {
                        read += piece.body.0.len() as u64;
                        Ok(Bytes::from(piece.body.0))
                    }
                    _ => Err(io::Error::other("the file is gone")),
                };
            }
        });
        Pieces {
            pieces: body,
            left: total,
        }
        .boxed()
    }

    /// Whether the request names this computer as its links do, at any port.
    fn is_asked_by_name(&self, headers: &HeaderMap) -> bool {
        let mut hosts = headers.get_all(HOST).iter();
        let host = hosts.next().and_then(|host| host.to_str().ok());
        let name = host.map(|host| host.split_once(':').map_or(host, |(name, _)| name));
        hosts.next().is_none() && name.is_some_and(|name| name.eq_ignore_ascii_case(&self.name))
    }
}

/// What `work` comes to, off the runtime's workers.
async fn off_the_runtime<T: Send + 'static>(
    work: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok().flatten()
}

/// The piece of `linked` from `offset`.
fn piece(book: &ArtifactBook, linked: &Linked, offset: u64) -> Option<ArtifactFile> {
    let file = book.file(&linked.artifact, linked.version, &linked.file.path, offset);
    (file.status == 200).then_some(file)
}

fn empty() -> BoxBody<Bytes, io::Error> {
    Empty::new().map_err(|never| match never {}).boxed()
}

fn plain(status: StatusCode, text: &'static str) -> Answer {
    let body = Full::new(Bytes::from_static(text.as_bytes()));
    let mut answer = Response::new(body.map_err(|never| match never {}).boxed());
    *answer.status_mut() = status;
    let headers = answer.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(PLAIN));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer
}

fn not_found() -> Answer {
    plain(StatusCode::NOT_FOUND, "Not found.")
}

/// A body of a known length, sent in pieces.
struct Pieces {
    pieces: mpsc::Receiver<io::Result<Bytes>>,
    left: u64,
}

impl Body for Pieces {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        self.pieces.poll_recv(cx).map(|piece| {
            let piece = piece?;
            Some(piece.map(|bytes| {
                self.left = self.left.saturating_sub(bytes.len() as u64);
                Frame::data(bytes)
            }))
        })
    }

    fn is_end_stream(&self) -> bool {
        self.left == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.left)
    }
}
