//! What waits to be handed to the relay, and the handing over.
//!
//! [`Queue`] holds the messages, stepped by the times it is given: for one
//! phone and session the newest takes the place of one that waits, but for
//! what an agent wrote, which only a later one of its own replaces. Each is
//! tried [`TRIES`] times, and none is kept past [`KEPT_MS`]. [`post`] is one
//! try. The relay is only ever told a phone's address and bytes it cannot
//! open.

use std::collections::VecDeque;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use floti_protocol::channels::push::PushAddress;
use floti_protocol::noise::PublicKey;
use floti_protocol::push::{PushKind, PushMessage};
use reqwest::header::{CONTENT_TYPE, RETRY_AFTER};
use reqwest::{Client, StatusCode, redirect};
use serde::Serialize;
use url::Url;

use crate::update::network::{allowed_url, is_loopback};

/// How often one message is tried.
const TRIES: usize = 3;
/// How long after a try that came to nothing the next one is, where the relay
/// did not say.
const PAUSES_MS: [u64; TRIES - 1] = [5_000, 30_000];
/// How old a message grows here: by then its phone has more to go by than
/// what was so.
const KEPT_MS: u64 = 10 * 60 * 1000;

/// How long the push service holds a message for a phone it cannot reach.
const TTL_SECONDS: u32 = 24 * 60 * 60;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(20);

/// A message for one phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub to: PublicKey,
    pub message: PushMessage,
    queued: u64,
    tried: usize,
    due: u64,
}

impl Waiting {
    /// Whether it has the place `message` to `to` takes.
    fn is_for(&self, to: &PublicKey, message: &PushMessage) -> bool {
        let written = |message: &PushMessage| message.kind == PushKind::Message;
        self.to == *to
            && self.message.session == message.session
            && written(&self.message) == written(message)
    }
}

/// What there is to do now.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Hand it over, and say with [`Queue::again`] if that has to be tried
    /// once more.
    Send(Box<Waiting>),
    /// Nothing before then.
    At(u64),
    Nothing,
}

#[derive(Default)]
pub struct Queue(VecDeque<Waiting>);

impl Queue {
    pub fn push(&mut self, to: PublicKey, message: PushMessage, at: u64) {
        self.0.retain(|waiting| !waiting.is_for(&to, &message));
        self.0.push_back(Waiting {
            to,
            message,
            queued: at,
            tried: 0,
            due: at,
        });
    }

    pub fn next(&mut self, at: u64) -> Next {
        self.0.retain(|waiting| at < waiting.queued + KEPT_MS);
        if let Some(place) = self.0.iter().position(|waiting| waiting.due <= at)
            && let Some(waiting) = self.0.remove(place)
        {
            return Next::Send(Box::new(waiting));
        }
        let due = self.0.iter().map(|waiting| waiting.due).min();
        due.map_or(Next::Nothing, Next::At)
    }

    /// `waiting` could not be handed over at `at`, and the relay asked for a
    /// `pause` or not. Whether it is tried again: not after its last try,
    /// when it would be too old, or when a newer one took its place.
    pub fn again(&mut self, mut waiting: Waiting, pause: Option<Duration>, at: u64) -> bool {
        waiting.tried += 1;
        let Some(&own) = PAUSES_MS.get(waiting.tried - 1) else {
            return false;
        };
        let pause = pause.map_or(own, |pause| {
            u64::try_from(pause.as_millis()).unwrap_or(u64::MAX)
        });
        waiting.due = at.saturating_add(pause);
        let newer = (self.0.iter()).any(|other| other.is_for(&waiting.to, &waiting.message));
        if newer || waiting.due >= waiting.queued + KEPT_MS {
            return false;
        }
        self.0.push_back(waiting);
        true
    }

    /// Drops the news of sessions that waits: the user is at a computer. What
    /// takes news away stays, and so does what an agent wrote.
    pub fn drop_news(&mut self) {
        let news = |kind| matches!(kind, PushKind::NeedsYou | PushKind::Finished);
        self.0.retain(|waiting| !news(waiting.message.kind));
    }

    /// Drops what waits for `to`.
    pub fn forget(&mut self, to: &PublicKey) {
        self.0.retain(|waiting| waiting.to != *to);
    }
}

/// What came of one try.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The push service has it.
    Sent,
    /// The address is no phone's any more.
    AddressGone,
    /// Nothing came of it for now. After a pause, where the relay named one.
    Later(Option<Duration>),
    /// Trying it again would come to the same.
    Refused(u16),
}

/// A client for the relay at `relay`.
///
/// # Errors
///
/// A sentence when this computer cannot make one.
pub fn client(relay: &Url) -> Result<Client, String> {
    // Every rustls client in the process uses ring; a provider installed
    // already is kept.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = Client::builder()
        .tls_backend_rustls()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TIMEOUT)
        // What is sent goes to the relay the settings name and nowhere else.
        .redirect(redirect::Policy::none())
        .user_agent(concat!("floti/", env!("FLOTI_VERSION")));
    let builder = if is_loopback(relay) {
        builder.no_proxy()
    } else {
        builder
    };
    builder
        .build()
        .map_err(|err| format!("no network client could be made: {err}"))
}

#[derive(Serialize)]
struct Body<'a> {
    to: &'a PushAddress,
    message: String,
    urgent: bool,
    ttl: u32,
}

/// Hands `sealed`, a message of `kind`, to the relay at `relay` for `address`.
pub async fn post(
    client: &Client,
    relay: &Url,
    address: &PushAddress,
    kind: PushKind,
    sealed: &[u8],
) -> Outcome {
    let body = Body {
        to: address,
        message: URL_SAFE_NO_PAD.encode(sealed),
        // A phone is not woken to be told that something is over.
        urgent: kind != PushKind::Gone,
        ttl: TTL_SECONDS,
    };
    let request = client
        .post(send_url(relay))
        .header(CONTENT_TYPE, "application/json")
        .body(serde_json::to_vec(&body).expect("a message is JSON"));
    let Ok(answer) = request.send().await else {
        return Outcome::Later(None);
    };
    let status = answer.status();
    if status.is_success() {
        Outcome::Sent
    } else if status == StatusCode::GONE {
        Outcome::AddressGone
    } else if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        let seconds = (answer.headers().get(RETRY_AFTER))
            .and_then(|value| value.to_str().ok()?.trim().parse().ok());
        Outcome::Later(seconds.map(Duration::from_secs))
    } else {
        Outcome::Refused(status.as_u16())
    }
}

fn send_url(relay: &Url) -> Url {
    let mut url = relay.clone();
    url.set_path(&format!("{}/v1/send", relay.path().trim_end_matches('/')));
    url
}

/// The relay `text` names: an https address with nothing in it but where the
/// relay is. A build with the testkit also takes http on this computer.
pub fn relay_url(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    let plain = url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    (plain && allowed_url(&url)).then_some(url)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use floti_protocol::{BackendId, Bytes};

    use super::*;

    fn phone(number: u8) -> PublicKey {
        PublicKey::from_bytes([number; 32])
    }

    fn message(session: u64, at_ms: u64) -> PushMessage {
        PushMessage {
            v: 1,
            id: Bytes(vec![1; 16]),
            at_ms,
            session,
            name: "checkout".to_owned(),
            agent: BackendId::claude_code(),
            folder: "shop".to_owned(),
            kind: PushKind::Finished,
            text: None,
            cut: false,
            prompt: None,
        }
    }

    fn sent(queue: &mut Queue, at: u64) -> Waiting {
        match queue.next(at) {
            Next::Send(waiting) => *waiting,
            other => panic!("something to send at {at}, not {other:?}"),
        }
    }

    #[test]
    fn the_newest_message_for_a_phone_and_session_takes_the_place_of_one_that_waits() {
        let mut queue = Queue::default();
        queue.push(phone(1), message(1, 1), 0);
        queue.push(phone(2), message(1, 1), 0);
        queue.push(phone(1), message(2, 1), 0);
        queue.push(phone(1), message(1, 2), 1);
        let order: Vec<_> = std::iter::from_fn(|| match queue.next(1) {
            Next::Send(waiting) => {
                Some((waiting.to, waiting.message.session, waiting.message.at_ms))
            }
            _ => None,
        })
        .collect();
        assert_eq!(
            order,
            [(phone(2), 1, 1), (phone(1), 2, 1), (phone(1), 1, 2)]
        );
        assert_eq!(queue.next(1), Next::Nothing);

        // One that came while an older one was on its way.
        queue.push(phone(1), message(1, 3), 0);
        let older = sent(&mut queue, 0);
        queue.push(phone(1), message(1, 4), 1);
        assert!(!queue.again(older, None, 1));
        assert_eq!(sent(&mut queue, 1).message.at_ms, 4);

        queue.push(phone(1), message(1, 5), 0);
        queue.forget(&phone(1));
        assert_eq!(queue.next(0), Next::Nothing);
    }

    #[test]
    fn news_that_waits_is_dropped_and_the_rest_is_not() {
        let mut queue = Queue::default();
        let of = |session, kind| PushMessage {
            kind,
            ..message(session, 1)
        };
        for (session, kind) in [
            (1, PushKind::NeedsYou),
            (2, PushKind::Finished),
            (3, PushKind::Gone),
            (4, PushKind::Message),
        ] {
            queue.push(phone(1), of(session, kind), 0);
        }
        queue.drop_news();
        assert_eq!(sent(&mut queue, 0).message, of(3, PushKind::Gone));
        assert_eq!(sent(&mut queue, 0).message, of(4, PushKind::Message));
        assert_eq!(queue.next(0), Next::Nothing);
    }

    #[test]
    fn what_an_agent_wrote_waits_beside_the_rest_and_only_a_later_one_takes_its_place() {
        let mut queue = Queue::default();
        let written = |at_ms| PushMessage {
            kind: PushKind::Message,
            ..message(1, at_ms)
        };
        queue.push(phone(1), written(1), 0);
        queue.push(phone(1), message(1, 2), 0);
        queue.push(phone(1), written(3), 0);
        queue.push(phone(1), message(1, 4), 0);
        assert_eq!(sent(&mut queue, 0).message, written(3));
        assert_eq!(sent(&mut queue, 0).message, message(1, 4));
        assert_eq!(queue.next(0), Next::Nothing);
    }

    #[test]
    fn a_message_is_tried_three_times_with_growing_pauses() {
        let mut queue = Queue::default();
        queue.push(phone(1), message(1, 1), 100);
        let mut at = 100;
        for pause in PAUSES_MS {
            let waiting = sent(&mut queue, at);
            assert!(queue.again(waiting, None, at));
            assert_eq!(queue.next(at), Next::At(at + pause));
            at += pause;
        }
        let last = sent(&mut queue, at);
        assert!(!queue.again(last, None, at));
        assert_eq!(queue.next(u64::MAX), Next::Nothing);
    }

    #[test]
    fn the_pause_a_relay_asks_for_is_kept_and_nothing_is_kept_past_ten_minutes() {
        let mut queue = Queue::default();
        queue.push(phone(1), message(1, 1), 0);
        let waiting = sent(&mut queue, 0);
        assert!(queue.again(waiting, Some(Duration::from_secs(90)), 0));
        assert_eq!(queue.next(0), Next::At(90_000));
        let waiting = sent(&mut queue, 90_000);
        assert!(!queue.again(waiting, Some(Duration::from_secs(600)), 90_000));

        // One that was not sent in time, as on a computer that slept.
        queue.push(phone(1), message(1, 1), 0);
        assert_eq!(queue.next(KEPT_MS), Next::Nothing);
    }

    #[test]
    fn a_relay_is_an_https_address_and_nothing_more() {
        let url = |text| relay_url(text).map(|relay| send_url(&relay).to_string());
        let says = |text: &str| Some(text.to_owned());
        assert_eq!(
            url("https://push.floti.dev"),
            says("https://push.floti.dev/v1/send")
        );
        assert_eq!(
            url("https://example.com/push/"),
            says("https://example.com/push/v1/send")
        );
        for bad in [
            "",
            "push.floti.dev",
            "http://push.example.com",
            "https://me:hunter2@push.example.com",
            "https://push.example.com/?a=b",
            "https://push.example.com/#a",
        ] {
            assert_eq!(url(bad), None, "{bad}");
        }
    }

    /// What a relay that gives `answer` was sent, and what came of it.
    async fn handed(answer: &'static str) -> (String, Outcome) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let relay = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let relay_end = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut piece = [0; 4096];
            while !request.ends_with(b"}") {
                let read = stream.read(&mut piece).unwrap();
                assert_ne!(read, 0, "the request is cut off");
                request.extend_from_slice(&piece[..read]);
            }
            let whole = format!("HTTP/1.1 {answer}\r\nConnection: close\r\n\r\n{{}}");
            stream.write_all(whole.as_bytes()).unwrap();
            String::from_utf8(request).unwrap()
        });
        let address = PushAddress {
            kind: "fcm".to_owned(),
            value: "an-address".to_owned(),
        };
        let client = client(&relay).unwrap();
        let outcome = post(&client, &relay, &address, PushKind::Gone, &[0xfb, 0xff]).await;
        (relay_end.join().unwrap(), outcome)
    }

    #[tokio::test]
    async fn each_answer_of_the_relay_is_told_apart() {
        for (answer, outcome) in [
            ("202 Accepted", Outcome::Sent),
            ("410 Gone", Outcome::AddressGone),
            ("400 Bad Request", Outcome::Refused(400)),
            ("413 Too Large", Outcome::Refused(413)),
            // Followed, it could lead anywhere.
            (
                "307 Moved\r\nLocation: http://127.0.0.1:1/",
                Outcome::Refused(307),
            ),
            (
                "429 Slow Down\r\nRetry-After: 7",
                Outcome::Later(Some(Duration::from_secs(7))),
            ),
            ("502 Bad Gateway", Outcome::Later(None)),
            (
                "503 Unavailable\r\nRetry-After: 60",
                Outcome::Later(Some(Duration::from_secs(60))),
            ),
        ] {
            let (request, came) = handed(answer).await;
            assert_eq!(came, outcome, "{answer}");
            assert!(request.starts_with("POST /v1/send HTTP/1.1\r\n"));
            let (_, body) = request.split_once("\r\n\r\n").unwrap();
            let body: serde_json::Value = serde_json::from_str(body).unwrap();
            assert_eq!(
                body,
                serde_json::json!({
                    "to": { "kind": "fcm", "value": "an-address" },
                    "message": "-_8",
                    "urgent": false,
                    "ttl": 86400,
                })
            );
        }
    }

    #[tokio::test]
    async fn a_relay_that_is_not_there_is_tried_again() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let relay = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        drop(listener);
        let address = PushAddress {
            kind: "fcm".to_owned(),
            value: "an-address".to_owned(),
        };
        let client = client(&relay).unwrap();
        let outcome = post(&client, &relay, &address, PushKind::Finished, b"sealed").await;
        assert_eq!(outcome, Outcome::Later(None));
    }
}
