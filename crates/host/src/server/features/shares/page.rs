//! What a server on this computer's loopback is to whoever opens it by this
//! computer's name: a web page, another server, or a debugger.
//!
//! A debugger comes first, as it is never shared: every one that speaks HTTP
//! (a Node inspector, a browser's remote debugging) says so at
//! `/json/version`, and a browser's answers `/` as a page would. A page then
//! answers `GET /` with a success and an HTML content type, after redirects
//! on its own origin. The rest (an API, a database) answers something else
//! or nothing HTTP. Each is asked in plain HTTP first, and over TLS when it
//! does not take that.

use std::net::SocketAddr;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use http::header::{ACCEPT, CONTENT_TYPE, HOST, LOCATION};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::{Bytes, Incoming};
use hyper_util::rt::TokioIo;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use url::Url;

/// How long a server has to say whether it is a debugger, and then again to
/// answer with its page.
const WITHIN: Duration = Duration::from_secs(5);
/// How long one that does not take plain HTTP has to begin TLS. A server of
/// something else may wait for more for as long as it is let.
const TLS_WITHIN: Duration = Duration::from_secs(1);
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

/// What a server was found to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Found {
    pub answer: Answer,
    /// Whether it speaks TLS.
    pub secure: bool,
}

/// Where a server is asked, and how.
#[derive(Clone, Copy)]
struct At {
    target: SocketAddr,
    secure: bool,
}

/// Asks the server at `target` for its page as a visitor to `host` (a name
/// and a port) would.
pub(super) async fn ask(target: SocketAddr, host: String) -> Found {
    let local = format!("localhost:{}", target.port());
    let first = tokio::time::timeout(WITHIN, first(target, &local)).await;
    let Ok((at, debugger)) = first else {
        return Found {
            answer: Answer::Silent,
            secure: false,
        };
    };
    let answer = if debugger {
        Answer::Debugger
    } else {
        tokio::time::timeout(WITHIN, look(at, &host, &local))
            .await
            .unwrap_or(Answer::NotYet)
    };
    Found {
        answer,
        secure: at.secure,
    }
}

/// How the server is to be asked, and whether it is a browser's or a
/// runtime's debugger, by the answer every one of them gives to
/// `/json/version`.
async fn first(target: SocketAddr, local: &str) -> (At, bool) {
    let version = |secure| get(At { target, secure }, local, "/json/version");
    let plain = version(false).await;
    // A server of TLS closes the connection, or answers that this is not it.
    let secure = if (plain.as_ref()).is_none_or(|answer| answer.status() == StatusCode::BAD_REQUEST)
    {
        version(true).await
    } else {
        None
    };
    let at = At {
        target,
        secure: secure.is_some(),
    };
    let debugger = match secure.or(plain) {
        Some(answer) => is_debuggers(answer).await,
        None => false,
    };
    (at, debugger)
}

async fn look(target: At, host: &str, local: &str) -> Answer {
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

async fn open(target: At, host: &str) -> Opened {
    let scheme = if target.secure { "https" } else { "http" };
    let Ok(mut at) = Url::parse(&format!("{scheme}://{host}/")) else {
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

/// Whether this answer to `/json/version` is a debugger's.
async fn is_debuggers(answer: http::Response<Incoming>) -> bool {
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
async fn get(at: At, host: &str, path: &str) -> Option<http::Response<Incoming>> {
    let socket = TcpStream::connect(at.target).await.ok()?;
    if !at.secure {
        return send(socket, host, path).await;
    }
    let name = ServerName::try_from("localhost").ok()?;
    let secured = TlsConnector::from(Arc::clone(&TLS)).connect(name, socket);
    let socket = tokio::time::timeout(TLS_WITHIN, secured).await.ok()?.ok()?;
    send(socket, host, path).await
}

async fn send(
    socket: impl AsyncRead + AsyncWrite + Send + Unpin + 'static,
    host: &str,
    path: &str,
) -> Option<http::Response<Incoming>> {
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

/// TLS to a server on this computer's own loopback, with whatever
/// certificate it has.
static TLS: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .expect("ring has the default versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
        .with_no_client_auth();
    Arc::new(config)
});

/// Takes every certificate: a development server's is made by itself, and
/// what is read here is only what kind of server it is.
#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
