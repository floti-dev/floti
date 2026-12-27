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
//!
//! Its visitors may be anybody, so what they can hold of this computer is
//! bounded: how many there are at once, how much of a file is read ahead of
//! each (a few pieces of [`PIECE_LEN`]), how long one that takes nothing stays,
//! and how many reads they have going, so that the host's own work always finds
//! the disk, the store and a thread free.

use std::convert::Infallible;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Weak};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http::header::{
    CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HOST, IF_NONE_MATCH, LOCATION,
};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::{Body, Frame, SizeHint};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};

use super::HEADERS;
use super::book::{ArtifactBook, Standing};
use super::page::percent_decoded;
use crate::plugins::pages::PLAIN;
use crate::server::features::shares::Reach;

/// How long a connection may take to send a request's headers.
const HEADER_PATIENCE: Duration = Duration::from_secs(10);

/// How long one connection lasts: whoever takes longer over a page asks again.
const CONNECTION_PATIENCE: Duration = Duration::from_secs(10 * 60);

/// How long a connection stays on which nothing is asked for or taken.
pub(super) const STALLED_AFTER: Duration = Duration::from_secs(30);

/// How many connections a listener serves at once. The next waits for one to
/// end.
const CONNECTIONS_MAX: usize = 64;

/// How many reads of a listener's visitors go on at once.
const READS_MAX: usize = 4;

/// How much of a file is read at once. For each visitor there is one piece
/// being sent, one ready and one waiting, and as much as one in the
/// connection's own buffer.
pub(super) const PIECE_LEN: usize = 64 * 1024;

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
        reads: Arc::new(Semaphore::new(READS_MAX)),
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
    let (progress, seen) = watch::channel(());
    let progress: Progress = Arc::new(progress);
    let service = service_fn(move |request| {
        let (pages, progress) = (Arc::clone(&pages), Arc::clone(&progress));
        async move { Ok::<_, Infallible>(pages.answer(&request, &progress).await) }
    });
    let served = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_PATIENCE)
        .max_buf_size(PIECE_LEN)
        .serve_connection(TokioIo::new(stream), service);
    tokio::select! {
        _ = served => {}
        () = stalled(seen) => {}
        () = tokio::time::sleep(CONNECTION_PATIENCE) => {}
    }
}

/// Waits until nothing was `seen` for [`STALLED_AFTER`].
pub(super) async fn stalled(mut seen: watch::Receiver<()>) {
    while let Ok(Ok(())) = tokio::time::timeout(STALLED_AFTER, seen.changed()).await {}
}

struct Pages {
    book: Weak<ArtifactBook>,
    reach: Reach,
    /// The name this computer's links stand under.
    name: String,
    reads: Arc<Semaphore>,
}

/// Told whenever a connection's visitor asks for or takes something.
type Progress = Arc<watch::Sender<()>>;

/// A file behind a link.
struct Behind {
    /// The link's id, and the path it was asked for by.
    link: String,
    path: String,
    artifact: String,
    tag: String,
    file: Standing,
    /// Heard once the link may be gone.
    moved: watch::Receiver<()>,
}

impl Pages {
    async fn answer<B>(&self, request: &Request<B>, progress: &Progress) -> Answer {
        progress.send_replace(());
        let reads = request.method() == Method::GET || request.method() == Method::HEAD;
        if !reads || !self.is_asked_by_name(request.headers()) {
            return not_found();
        }
        let below = request.uri().path().trim_start_matches('/');
        let (id, path) = match below.split_once('/') {
            Some((id, path)) => (id, Some(path)),
            None => (below, None),
        };
        let Some(asked) = percent_decoded(path.unwrap_or_default()) else {
            return not_found();
        };
        let (reach, link) = (self.reach, id.to_owned());
        let found = off_the_runtime(&self.reads, &self.book, move |book| {
            // From before it is looked up, so that no stop is missed.
            let moved = book.links_moved();
            let linked = book.linked(reach, &link, &asked).ok()??;
            let file = book
                .stands(&linked.artifact, linked.version, &linked.file.path)
                .ok()?;
            Some(Behind {
                link,
                path: asked,
                artifact: linked.artifact,
                tag: format!("\"{}\"", linked.file.sha256),
                file,
                moved,
            })
        });
        let Some(behind) = found.await else {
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
        self.file(request, behind, progress)
    }

    fn file<B>(&self, request: &Request<B>, behind: Behind, progress: &Progress) -> Answer {
        let tag = behind.tag.clone();
        let known = request
            .headers()
            .get_all(IF_NONE_MATCH)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            // A proxy that packs an answer makes its tag a weak one.
            .any(|value| value.trim().trim_start_matches("W/") == tag);
        let (total, content_type) = (behind.file.len, behind.file.content_type);
        let mut answer = Response::new(if known || request.method() == Method::HEAD {
            empty()
        } else {
            self.body(behind, progress)
        });
        let headers = answer.headers_mut();
        for (name, value) in HEADERS.iter().chain(ON_THE_WEB) {
            if let Ok(name) = HeaderName::from_bytes(name.as_bytes()) {
                headers.insert(name, HeaderValue::from_static(value));
            }
        }
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
        if let Ok(tag) = HeaderValue::from_str(&tag) {
            headers.insert(ETAG, tag);
        }
        if known {
            *answer.status_mut() = StatusCode::NOT_MODIFIED;
        } else {
            headers.insert(CONTENT_LENGTH, total.into());
        }
        answer
    }

    /// A file's bytes, each piece read as the visitor takes the ones before
    /// it, for as long as the link stands.
    fn body(&self, behind: Behind, progress: &Progress) -> BoxBody<Bytes, io::Error> {
        let total = behind.file.len;
        let (pieces, body) = mpsc::channel(1);
        let (reads, book, reach) = (Arc::clone(&self.reads), Weak::clone(&self.book), self.reach);
        tokio::spawn(async move {
            let mut behind = behind;
            let mut read = 0;
            while read < total {
                let next = off_the_runtime(&reads, &book, move |book| {
                    let stands = still_stands(book, reach, &mut behind);
                    let piece = stands.then(|| piece(&behind.file.at, read, total).ok())??;
                    Some((piece, behind))
                });
                let Some((piece, rest)) = next.await else {
                    let gone = io::Error::other("the file is not shared any more");
                    let _ = pieces.send(Err(gone)).await;
                    return;
                };
                behind = rest;
                read += piece.len() as u64;
                if pieces.send(Ok(piece)).await.is_err() {
                    return;
                }
            }
        });
        Pieces {
            pieces: body,
            left: total,
            progress: Arc::clone(progress),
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

/// What `work` comes to on the artifacts, off the runtime's workers, once
/// one of `reads` is free. Nothing, once the artifacts are gone.
async fn off_the_runtime<T: Send + 'static>(
    reads: &Arc<Semaphore>,
    book: &Weak<ArtifactBook>,
    work: impl FnOnce(&ArtifactBook) -> Option<T> + Send + 'static,
) -> Option<T> {
    let turn = Arc::clone(reads).acquire_owned().await.ok()?;
    let book = Weak::clone(book);
    let work = move || {
        let _turn = turn;
        work(&*book.upgrade()?)
    };
    tokio::task::spawn_blocking(work).await.ok().flatten()
}

/// Whether the link still leads to its artifact, asked of the store only when
/// some link was made or stopped since.
fn still_stands(book: &ArtifactBook, reach: Reach, behind: &mut Behind) -> bool {
    if !behind.moved.has_changed().unwrap_or(true) {
        return true;
    }
    behind.moved.borrow_and_update();
    // The version may be another by now, and may not have this file.
    [behind.path.as_str(), ""].into_iter().any(|path| {
        book.linked(reach, &behind.link, path)
            .is_ok_and(|linked| linked.is_some_and(|now| now.artifact == behind.artifact))
    })
}

/// The bytes of the file `at` from `offset`, of `total`. It is opened for each
/// piece: one that is held open could not be deleted meanwhile.
fn piece(at: &Path, offset: u64, total: u64) -> io::Result<Bytes> {
    let len = usize::try_from(total - offset).map_or(PIECE_LEN, |left| left.min(PIECE_LEN));
    let mut file = std::fs::File::open(at)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0; len];
    file.read_exact(&mut bytes)?;
    Ok(bytes.into())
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
    progress: Progress,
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
            self.progress.send_replace(());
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
