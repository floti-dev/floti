//! The downloads `floti update` makes: `update.json`, each release file and
//! each signature, over the host's one HTTP client (reqwest on rustls with
//! ring, as `floti.fetch` uses it).
//!
//! Only `https` is fetched, with certificates the OS trusts and the system
//! proxy. A build with the testkit also fetches `http` from this computer's
//! loopback address, where a test serves a release; a release build never
//! does. A redirect is followed (a GitHub release download is one) only to
//! an address that rule allows. A body is passed on piece by piece as it
//! arrives, so a desktop installer is never held whole in memory, and one
//! that ends before the length its response announced is cut off, not done.

use std::io;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{Client, ClientBuilder, StatusCode, redirect};
use tokio::sync::Notify;
use url::{Host, Url};

/// Why a download did not finish.
#[derive(Debug)]
pub enum FetchError {
    /// The server answered 404.
    NotFound,
    /// The server answered another status that is not success.
    Status(u16),
    /// Nothing arrived: the address could not be reached or refused us.
    Failed(String),
    /// The body stopped before its end.
    Cut(String),
    /// The body is longer than the limit.
    TooLarge(u64),
    /// Whatever the body was being written to refused it.
    Sink(io::Error),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("it is not there (404)"),
            Self::Status(status) => write!(f, "the server answered {status}"),
            Self::Failed(reason) | Self::Cut(reason) => f.write_str(reason),
            Self::TooLarge(limit) => write!(f, "it is over {limit} bytes"),
            Self::Sink(err) => write!(f, "it could not be written: {err}"),
        }
    }
}

/// What can fetch an address. The host's is [`Https`]; tests fake it.
pub trait Network {
    /// Fetches `url`, handing each piece of the body to `sink` in order,
    /// and refusing a body past `limit` bytes.
    fn get(
        &self,
        url: &Url,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError>;
}

/// What can go on with a body it has part of. The host's is [`Https`]; tests
/// fake it.
pub trait Resume: Send + Sync {
    /// Fetches `url` from byte `from`, handing each piece to `sink` with where
    /// in the body it belongs: a server that cannot begin there sends the
    /// whole body, from 0. A body past `limit` bytes is refused. Ends with an
    /// error soon after `stop` is asked for.
    fn get_from(
        &self,
        url: &Url,
        from: u64,
        limit: u64,
        stop: &Stop,
        sink: &mut dyn FnMut(u64, &[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError>;
}

/// Asks a download to stop, from another thread. For one download at a time.
#[derive(Debug, Default)]
pub struct Stop {
    asked: Mutex<bool>,
    /// Wakes a thread that waits, and a task that does.
    changed: Condvar,
    wake: Notify,
}

impl Stop {
    pub fn ask(&self) {
        *self.lock() = true;
        self.changed.notify_all();
        self.wake.notify_one();
    }

    pub fn is_asked(&self) -> bool {
        *self.lock()
    }

    /// Waits until it is asked for, `most` long at most, and answers whether
    /// it was.
    pub fn is_asked_within(&self, most: Duration) -> bool {
        let waited = self
            .changed
            .wait_timeout_while(self.lock(), most, |asked| !*asked);
        *waited.unwrap_or_else(PoisonError::into_inner).0
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn asked(&self) {
        while !self.is_asked() {
            self.wake.notified().await;
        }
    }
}

/// `url`'s whole body, up to `limit` bytes.
pub fn get_whole(network: &dyn Network, url: &Url, limit: u64) -> Result<Vec<u8>, FetchError> {
    let mut body = Vec::new();
    network.get(url, limit, &mut |piece| {
        body.extend_from_slice(piece);
        Ok(())
    })?;
    Ok(body)
}

/// Whether this build fetches `http` from this computer: only one with the
/// testkit, whose tests serve releases there.
const LOOPBACK_HTTP: bool = cfg!(any(test, feature = "testkit"));

/// Whether `url` may be fetched: `https`, or, in a build with the testkit,
/// `http` to a loopback address.
pub fn allowed_url(url: &Url) -> bool {
    allowed(url, LOOPBACK_HTTP)
}

fn allowed(url: &Url, loopback_http: bool) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => loopback_http && is_loopback(url),
        _ => false,
    }
}

pub(crate) fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// The error and every cause under it, as one line.
fn described(err: &(dyn std::error::Error + 'static)) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

/// How long a connection may take to open.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a response may go without a byte arriving: a connection left
/// half-open, as one is after the computer slept, ends here rather than
/// holding the check, and whatever waits on it, for good.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// How much of a body the server may send before it hears that it was taken,
/// over HTTP/2. A connection carries at most this much in each round trip, and
/// about half of it when the word comes late: hyper's own 2 MiB held a server
/// 40 ms away to 32 MB/s, where the connection carries 75.
///
/// It is also the most that is held in memory of a body that comes faster than
/// it is written, however long the body is. A client here has one download at a
/// time, so its connection has the same window as the download.
const WINDOW: u32 = 16 * 1024 * 1024;

/// What every client here is made from.
fn client_builder(connect: Duration, read: Duration) -> ClientBuilder {
    // Every rustls client in the process uses ring; a provider installed
    // already is kept.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            attempt.error("too many redirects")
        } else if allowed_url(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("a redirect to an address that is not https")
        }
    });
    Client::builder()
        .tls_backend_rustls()
        .connect_timeout(connect)
        .read_timeout(read)
        .http2_initial_stream_window_size(WINDOW)
        .http2_initial_connection_window_size(WINDOW)
        .redirect(policy)
        .user_agent(concat!("floti/", env!("FLOTI_VERSION")))
}

/// The network, over reqwest, on a runtime of its own.
pub struct Https {
    runtime: tokio::runtime::Runtime,
    verified: Client,
    loopback: Client,
}

impl Https {
    /// With [`CONNECT_TIMEOUT`] and [`READ_TIMEOUT`].
    pub fn new() -> Result<Self, String> {
        Self::with_timeouts(CONNECT_TIMEOUT, READ_TIMEOUT)
    }

    /// With `connect` to open a connection and `read` between two bytes of
    /// a response.
    pub fn with_timeouts(connect: Duration, read: Duration) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| format!("floti could not start its network runtime: {err}"))?;
        let build = |loopback: bool| {
            let builder = client_builder(connect, read);
            let builder = if loopback {
                builder.no_proxy()
            } else {
                builder
            };
            builder.build().map_err(|err| {
                format!(
                    "floti could not set up its network client: {}",
                    described(&err)
                )
            })
        };
        Ok(Self {
            runtime,
            verified: build(false)?,
            loopback: build(true)?,
        })
    }
}

impl Https {
    fn client(&self, url: &Url) -> Result<&Client, FetchError> {
        if !allowed_url(url) {
            return Err(FetchError::Failed(format!("{url} is not an https address")));
        }
        Ok(if is_loopback(url) {
            &self.loopback
        } else {
            &self.verified
        })
    }
}

/// Fetches `url` from byte `from`, as [`Resume::get_from`] says.
async fn fetch(
    client: &Client,
    url: &Url,
    from: u64,
    limit: u64,
    sink: &mut dyn FnMut(u64, &[u8]) -> io::Result<()>,
) -> Result<(), FetchError> {
    let mut request = client.get(url.clone());
    if from > 0 {
        request = request.header(RANGE, format!("bytes={from}-"));
    }
    let mut response = request
        .send()
        .await
        .map_err(|err| FetchError::Failed(described(&err)))?;
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Err(FetchError::NotFound);
    }
    if !status.is_success() {
        return Err(FetchError::Status(status.as_u16()));
    }
    let mut at = 0;
    if status == StatusCode::PARTIAL_CONTENT {
        let range = response.headers().get(CONTENT_RANGE);
        let begins = range
            .and_then(|range| range.to_str().ok()?.strip_prefix("bytes "))
            .and_then(|range| range.split('-').next()?.parse::<u64>().ok());
        if begins != Some(from) {
            return Err(FetchError::Failed(
                "the server sent another part than it was asked for".to_owned(),
            ));
        }
        at = from;
    }
    let whole = response.content_length().map(|length| at + length);
    if whole.is_some_and(|whole| whole > limit) {
        return Err(FetchError::TooLarge(limit));
    }
    while let Some(piece) = response
        .chunk()
        .await
        .map_err(|err| FetchError::Cut(described(&err)))?
    {
        let end = at + piece.len() as u64;
        if end > limit {
            return Err(FetchError::TooLarge(limit));
        }
        sink(at, &piece).map_err(FetchError::Sink)?;
        at = end;
    }
    match whole {
        Some(whole) if at < whole => Err(FetchError::Cut(format!(
            "{at} of its {whole} bytes arrived"
        ))),
        _ => Ok(()),
    }
}

impl Network for Https {
    fn get(
        &self,
        url: &Url,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError> {
        let client = self.client(url)?;
        self.runtime
            .block_on(fetch(client, url, 0, limit, &mut |_, piece| sink(piece)))
    }
}

impl Resume for Https {
    fn get_from(
        &self,
        url: &Url,
        from: u64,
        limit: u64,
        stop: &Stop,
        sink: &mut dyn FnMut(u64, &[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError> {
        let client = self.client(url)?;
        let stopped = || FetchError::Failed("it was stopped".to_owned());
        // What has arrived already, up to a whole window, comes without a wait
        // in which the stop would be heard: each piece asks for itself.
        let mut until_stopped = |at, piece: &[u8]| {
            if stop.is_asked() {
                return Err(io::Error::other("it was stopped"));
            }
            sink(at, piece)
        };
        self.runtime.block_on(async {
            tokio::select! {
                biased;
                () = stop.asked() => Err(stopped()),
                fetched = fetch(client, url, from, limit, &mut until_stopped) => match fetched {
                    Err(FetchError::Sink(_)) if stop.is_asked() => Err(stopped()),
                    fetched => fetched,
                },
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_accepts_and_never_answers_fails_the_fetch_once_the_read_times_out() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        // Accepts, holds the connection open, and never writes a byte.
        let held = std::thread::spawn(move || listener.accept().map(|(stream, _)| stream));
        let network =
            Https::with_timeouts(Duration::from_secs(5), Duration::from_millis(200)).unwrap();
        let url = Url::parse(&format!("http://{address}/update.json")).unwrap();
        let fetched = network.get(&url, 1024, &mut |_| Ok(()));
        assert!(
            matches!(fetched, Err(FetchError::Failed(_) | FetchError::Cut(_))),
            "{fetched:?}"
        );
        drop(held.join());
    }

    /// Answers one request with `answer`, and says what was asked.
    fn serve_once(answer: &'static str) -> (Url, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/model", listener.local_addr().unwrap())).unwrap();
        let serving = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            let mut byte = [0];
            while !asked.ends_with(b"\r\n\r\n") {
                io::Read::read_exact(&mut stream, &mut byte).unwrap();
                asked.push(byte[0]);
            }
            io::Write::write_all(&mut stream, answer.as_bytes()).unwrap();
            String::from_utf8(asked).unwrap().to_lowercase()
        });
        (url, serving)
    }

    #[test]
    fn a_body_is_gone_on_with_where_the_server_can_and_begun_again_where_it_cannot() {
        let network = Https::new().unwrap();
        let get = |answer, from, limit| {
            let (url, serving) = serve_once(answer);
            let mut pieces = Vec::new();
            let fetched =
                network.get_from(&url, from, limit, &Stop::default(), &mut |at, piece| {
                    pieces.push((at, String::from_utf8(piece.to_vec()).unwrap()));
                    Ok(())
                });
            (fetched, pieces, serving.join().unwrap())
        };
        const REST: &str = "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 4-7/8\r\nContent-Length: 4\r\nConnection: close\r\n\r\nrest";
        let (fetched, pieces, asked) = get(REST, 4, 8);
        fetched.unwrap();
        assert_eq!(pieces, [(4, "rest".to_owned())]);
        assert!(asked.contains("range: bytes=4-"), "{asked}");

        const WHOLE: &str =
            "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nthe rest";
        let (fetched, pieces, _) = get(WHOLE, 4, 8);
        fetched.unwrap();
        assert_eq!(pieces, [(0, "the rest".to_owned())]);

        let (fetched, pieces, _) = get(REST, 2, 8);
        assert!(matches!(fetched, Err(FetchError::Failed(_))), "{fetched:?}");
        assert!(pieces.is_empty(), "another part than was asked for");
        let (fetched, ..) = get(REST, 4, 7);
        assert!(
            matches!(fetched, Err(FetchError::TooLarge(7))),
            "{fetched:?}"
        );
    }

    #[test]
    fn a_download_that_hangs_ends_when_it_is_stopped() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let stop = std::sync::Arc::new(Stop::default());
        let asking = std::sync::Arc::clone(&stop);
        // Asked once it has connected, and never answered.
        let held = std::thread::spawn(move || {
            let connection = listener.accept();
            asking.ask();
            connection
        });
        let network = Https::new().unwrap();
        let fetched = network.get_from(&url, 0, 9, &stop, &mut |_, _| Ok(()));
        assert!(matches!(fetched, Err(FetchError::Failed(_))), "{fetched:?}");
        drop(held.join());
    }

    #[test]
    fn nothing_more_is_handed_on_once_a_download_is_stopped() {
        const BODY: &str = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n3\r\none\r\n3\r\ntwo\r\n0\r\n\r\n";
        let (url, serving) = serve_once(BODY);
        let stop = Stop::default();
        let mut pieces = Vec::new();
        let fetched = Https::new()
            .unwrap()
            .get_from(&url, 0, 9, &stop, &mut |at, piece| {
                pieces.push((at, piece.to_vec()));
                stop.ask();
                Ok(())
            });
        assert!(matches!(fetched, Err(FetchError::Failed(_))), "{fetched:?}");
        assert_eq!(pieces, [(0, b"one".to_vec())]);
        serving.join().unwrap();
    }

    /// The windows a client tells an HTTP/2 server on `listener`: a body's and
    /// the connection's. It is never answered.
    fn windows_announced(listener: &std::net::TcpListener) -> (u32, u32) {
        const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";
        const SETTINGS: u8 = 4;
        const INITIAL_WINDOW_SIZE: [u8; 2] = [0, 4];
        const WINDOW_UPDATE: u8 = 8;
        /// What a connection's window is before any update.
        const FIRST_WINDOW: u32 = 65_535;

        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(crate::testkit::PATIENCE))
            .unwrap();
        let mut read = |length: usize| {
            let mut bytes = vec![0; length];
            io::Read::read_exact(&mut stream, &mut bytes).unwrap();
            bytes
        };
        let number = |bytes: &[u8]| u32::from_be_bytes(bytes.try_into().unwrap());
        assert_eq!(read(PREFACE.len()), PREFACE);
        let (mut body, mut connection) = (None, None);
        loop {
            // A frame: its length in three bytes, its kind, its flags and its
            // stream in four.
            let head = read(9);
            let length = number(&[0, head[0], head[1], head[2]]);
            let payload = read(length as usize);
            match (head[3], number(&head[5..9])) {
                (SETTINGS, _) => {
                    let mut settings = payload.as_chunks::<6>().0.iter();
                    let window = settings.find(|setting| setting[..2] == INITIAL_WINDOW_SIZE);
                    body = window.map(|setting| number(&setting[2..]));
                }
                (WINDOW_UPDATE, 0) => connection = Some(FIRST_WINDOW + number(&payload)),
                _ => {}
            }
            if let (Some(body), Some(connection)) = (body, connection) {
                return (body, connection);
            }
        }
    }

    /// Over loopback without TLS, where nothing agrees on HTTP/2, so the client
    /// is told to speak it.
    #[test]
    fn a_server_may_send_a_whole_window_before_it_hears_that_it_was_taken() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let serving = std::thread::spawn(move || windows_announced(&listener));
        let mut network = Https::new().unwrap();
        network.loopback = client_builder(CONNECT_TIMEOUT, READ_TIMEOUT)
            .no_proxy()
            .http2_prior_knowledge()
            .build()
            .unwrap();
        // Ends when the server has read what it wants and hangs up.
        let fetched = network.get(&url, 9, &mut |_| Ok(()));
        assert!(fetched.is_err());
        assert_eq!(serving.join().unwrap(), (WINDOW, WINDOW));
    }

    #[test]
    fn a_release_build_fetches_https_only() {
        let release = |url: &str| allowed(&Url::parse(url).unwrap(), false);
        assert!(release("https://floti.dev/update.json"));
        assert!(release("https://127.0.0.1/update.json"));
        assert!(!release("http://127.0.0.1:8080/update.json"));
        assert!(!release("http://localhost/update.json"));
        assert!(!release("http://floti.dev/update.json"));
        assert!(!release("file:///update.json"));
    }

    #[test]
    fn a_test_build_also_fetches_http_from_this_computer() {
        let test = |url: &str| allowed_url(&Url::parse(url).unwrap());
        assert!(test("https://floti.dev/update.json"));
        assert!(test("http://127.0.0.1:8080/update.json"));
        assert!(test("http://localhost/update.json"));
        assert!(test("http://[::1]/update.json"));
        assert!(!test("http://floti.dev/update.json"));
        assert!(!test("http://localhost.example.com/"));
        assert!(!test("file:///update.json"));
        assert!(!test("ftp://floti.dev/update.json"));
    }
}
