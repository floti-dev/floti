//! What a server on this computer's loopback is to whoever opens it by this
//! computer's name: a web page, another server, or a debugger.
//!
//! A debugger comes first, as it is never shared: every one that speaks HTTP
//! (a Node inspector, a browser's remote debugging) says so at
//! `/json/version`, and a browser's answers `/` as a page would. A page then
//! answers `GET /` with a success and an HTML content type, after redirects
//! on its own origin. The rest (an API, a database) answers something else
//! or nothing HTTP.

use std::net::SocketAddr;
use std::time::Duration;

use http::header::{ACCEPT, CONTENT_TYPE, HOST, LOCATION};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::{Bytes, Incoming};
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;
use url::Url;

/// How long a server has to say whether it is a debugger, and then again to
/// answer with its page.
const WITHIN: Duration = Duration::from_secs(5);
/// How many redirects are followed.
const REDIRECTS: usize = 4;
/// The most of a debugger's answer that is read.
const DEBUGGER_ANSWER: usize = 64 * 1024;

/// What a server is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// A page, opened by this computer's name.
    Page,
    /// It answers on localhost and refuses this computer's name.
    Refuses,
    /// A server that is no page.
    Other,
    /// A debugger.
    Debugger,
    /// It is no debugger, and did not answer in time or said it cannot
    /// answer now.
    NotYet,
    /// It did not even say whether it is a debugger.
    Silent,
}

/// Asks the server at `target` for its page as a visitor to `host` (a name
/// and a port) would.
pub(super) async fn ask(target: SocketAddr, host: String) -> Answer {
    let local = format!("localhost:{}", target.port());
    match tokio::time::timeout(WITHIN, is_debugger(target, &local)).await {
        Err(_) => return Answer::Silent,
        Ok(true) => return Answer::Debugger,
        Ok(false) => {}
    }
    tokio::time::timeout(WITHIN, look(target, &host, &local))
        .await
        .unwrap_or(Answer::NotYet)
}

async fn look(target: SocketAddr, host: &str, local: &str) -> Answer {
    match open(target, host).await {
        Opened::Page => Answer::Page,
        Opened::Well | Opened::NotHttp => Answer::Other,
        Opened::Unavailable | Opened::Else => match open(target, local).await {
            Opened::Page | Opened::Well => Answer::Refuses,
            Opened::Unavailable => Answer::NotYet,
            Opened::Else | Opened::NotHttp => Answer::Other,
        },
    }
}

/// What `GET /` came to.
enum Opened {
    Page,
    /// A success that is no page.
    Well,
    /// A server error: it may do better later.
    Unavailable,
    Else,
    NotHttp,
}

async fn open(target: SocketAddr, host: &str) -> Opened {
    let Ok(mut at) = Url::parse(&format!("http://{host}/")) else {
        return Opened::Else;
    };
    let origin = at.origin();
    for _ in 0..=REDIRECTS {
        let path = &at[url::Position::BeforePath..url::Position::AfterQuery];
        let Some(answer) = get(target, host, path).await else {
            return Opened::NotHttp;
        };
        let status = answer.status();
        let header = |name| {
            answer
                .headers()
                .get(name)
                .and_then(|value: &http::HeaderValue| value.to_str().ok())
        };
        if status.is_redirection() {
            let next = header(LOCATION).and_then(|to| at.join(to).ok());
            match next {
                Some(next) if next.origin() == origin => at = next,
                _ => return Opened::Else,
            }
            continue;
        }
        let html = header(CONTENT_TYPE).is_some_and(|kind| {
            let kind = kind.split(';').next().unwrap_or_default().trim();
            kind.eq_ignore_ascii_case("text/html")
                || kind.eq_ignore_ascii_case("application/xhtml+xml")
        });
        return match status {
            _ if status.is_success() && html => Opened::Page,
            _ if status.is_success() => Opened::Well,
            _ if status.is_server_error() => Opened::Unavailable,
            _ => Opened::Else,
        };
    }
    Opened::Else
}

/// Whether the server is a browser's or a runtime's debugger, by the answer
/// every one of them gives to `/json/version`.
async fn is_debugger(target: SocketAddr, local: &str) -> bool {
    let Some(answer) = get(target, local, "/json/version").await else {
        return false;
    };
    if answer.status() != StatusCode::OK {
        return false;
    }
    let Ok(body) = Limited::new(answer.into_body(), DEBUGGER_ANSWER)
        .collect()
        .await
    else {
        return false;
    };
    serde_json::from_slice::<serde_json::Value>(&body.to_bytes()).is_ok_and(|said| {
        said.get("webSocketDebuggerUrl").is_some() || said.get("Protocol-Version").is_some()
    })
}

/// One `GET` on a connection of its own, or `None` for what does not answer
/// in HTTP.
async fn get(target: SocketAddr, host: &str, path: &str) -> Option<http::Response<Incoming>> {
    let socket = TcpStream::connect(target).await.ok()?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(socket))
        .await
        .ok()?;
    // It ends with the answer, which is dropped once it has been read as far
    // as it matters.
    tokio::spawn(connection);
    let request = Request::get(path)
        .header(HOST, host)
        .header(ACCEPT, "text/html,application/xhtml+xml,*/*;q=0.8")
        .body(Empty::<Bytes>::new())
        .ok()?;
    sender.send_request(request).await.ok()
}
