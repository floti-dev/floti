//! What a phone puts in the first message of its handshake at the host's own
//! door ([`crate::noise`]), so that the host's first answer has its sessions in
//! it: `hello`, and asks for what it shows first.
//!
//! Whoever is on the way can send a copy of it again, any number of times, and
//! whoever has the host's private key one day can read one they kept. So only
//! what reads goes in it, on the channels listed here, and nothing secret: no
//! ask has anything but its channel's name. A host ends a connection whose
//! early message has anything else.
//!
//! A phone sends one only to a host that named
//! [`Capability::Early`](crate::Capability::Early) in its last welcome.

use crate::channel::{EventChannel as _, RequestChannel as _};
use crate::channels::panels::{GroupsList, PanelsList};
use crate::channels::sessions::{
    SessionActivityChanged, SessionCrashed, SessionList, SessionsOverviewChanged,
};
use crate::frame::{FrameDecoder, encode_frame};
use crate::message::{Hello, Message, Payload, Request, Subscribe};
use crate::noise::MAX_EARLY_LEN;

/// The requests an early message may make.
pub const EARLY_REQUESTS: [&str; 2] = [SessionList::NAME, SessionCrashed::NAME];

/// The event channels it may subscribe to.
pub const EARLY_EVENTS: [&str; 4] = [
    SessionActivityChanged::NAME,
    SessionsOverviewChanged::NAME,
    PanelsList::NAME,
    GroupsList::NAME,
];

/// Something the early message asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum EarlyAsk {
    Request(Request),
    Subscribe(Subscribe),
}

impl EarlyAsk {
    /// `message` as one, or `None` where it may not be asked for early.
    pub fn of(message: Message) -> Option<Self> {
        match message {
            Message::Request(request)
                if EARLY_REQUESTS.contains(&&*request.channel)
                    && request.payload == Payload::Null =>
            {
                Some(Self::Request(request))
            }
            Message::Subscribe(subscribe)
                if EARLY_EVENTS.contains(&&*subscribe.channel) && subscribe.key.is_none() =>
            {
                Some(Self::Subscribe(subscribe))
            }
            _ => None,
        }
    }

    fn channel(&self) -> &str {
        match self {
            Self::Request(request) => &request.channel,
            Self::Subscribe(subscribe) => &subscribe.channel,
        }
    }
}

/// An early message.
#[derive(Debug, Clone, PartialEq)]
pub struct Early {
    pub hello: Hello,
    pub asks: Vec<EarlyAsk>,
}

/// An early message holds something it may not, or is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the early message holds something it may not")]
pub struct NotEarly;

impl Early {
    /// What `bytes` say: `hello`, then at most one ask for each channel listed
    /// here, and nothing else.
    pub fn read(bytes: &[u8]) -> Result<Self, NotEarly> {
        let mut decoder = FrameDecoder::new();
        decoder.push(bytes);
        let mut next = || decoder.next_message().map_err(|_| NotEarly);
        let Some(Message::Hello(hello)) = next()? else {
            return Err(NotEarly);
        };
        let mut asks: Vec<EarlyAsk> = Vec::new();
        while let Some(message) = next()? {
            let ask = EarlyAsk::of(message).ok_or(NotEarly)?;
            if asks.iter().any(|each| each.channel() == ask.channel()) {
                return Err(NotEarly);
            }
            asks.push(ask);
        }
        decoder.finish().map_err(|_| NotEarly)?;
        Ok(Self { hello, asks })
    }

    /// Its bytes, or `None` where they are more than fit.
    pub fn write(self) -> Option<Vec<u8>> {
        let asks = self.asks.into_iter().map(|ask| match ask {
            EarlyAsk::Request(request) => Message::Request(request),
            EarlyAsk::Subscribe(subscribe) => Message::Subscribe(subscribe),
        });
        let mut bytes = Vec::new();
        for message in std::iter::once(Message::Hello(self.hello)).chain(asks) {
            bytes.extend(encode_frame(&message).ok()?);
        }
        (bytes.len() <= MAX_EARLY_LEN).then_some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PROTOCOL_VERSION;
    use crate::message::{ClientInfo, ClientKind, RestartAsk, StreamOpen};

    fn hello() -> Hello {
        Hello {
            protocol: PROTOCOL_VERSION,
            client: ClientInfo {
                name: "Floti phone".to_owned(),
                kind: ClientKind::Phone,
                device_name: Some("a".repeat(200)),
            },
            // What the app names, and what its core adds.
            capabilities: ["terminal", "files", "pluginPages", "compressed", "early"]
                .map(str::to_owned)
                .into(),
        }
    }

    fn request(channel: &str) -> Message {
        Message::Request(Request {
            id: 1,
            channel: channel.to_owned(),
            payload: Payload::Null,
        })
    }

    fn subscribe(channel: &str) -> Message {
        Message::Subscribe(Subscribe {
            subscription: 2,
            channel: channel.to_owned(),
            key: None,
        })
    }

    fn bytes(messages: &[Message]) -> Vec<u8> {
        let frames = messages.iter().map(|each| encode_frame(each).unwrap());
        frames.collect::<Vec<_>>().concat()
    }

    #[test]
    fn everything_that_may_be_asked_for_early_fits_and_is_read_back() {
        let asks = EARLY_REQUESTS.map(request).into_iter();
        let asks = asks.chain(EARLY_EVENTS.map(subscribe));
        let early = Early {
            hello: hello(),
            asks: asks.map(|ask| EarlyAsk::of(ask).unwrap()).collect(),
        };
        let written = early.clone().write().expect("it fits, with a long name");
        assert_eq!(Early::read(&written), Ok(early.clone()));

        let mut long = early;
        long.hello.client.device_name = Some("a".repeat(MAX_EARLY_LEN));
        assert_eq!(long.write(), None);
    }

    #[test]
    fn anything_else_makes_it_none() {
        let first = Message::Hello(hello());
        let list = request(SessionList::NAME);
        let with_payload = Message::Request(Request {
            id: 1,
            channel: SessionList::NAME.to_owned(),
            payload: Payload::Bool(true),
        });
        let with_key = Message::Subscribe(Subscribe {
            subscription: 2,
            channel: PanelsList::NAME.to_owned(),
            key: Some(Payload::Bool(true)),
        });
        let stream = Message::StreamOpen(StreamOpen {
            stream: 3,
            channel: "session:stream".to_owned(),
            params: Payload::Null,
        });
        let restart = Message::RestartAsk(RestartAsk {
            client: hello().client,
        });
        for (what, messages) in [
            ("nothing", vec![]),
            ("no hello", vec![list.clone()]),
            ("a restart", vec![restart]),
            ("two hellos", vec![first.clone(), first.clone()]),
            ("a use", vec![first.clone(), request("client:used")]),
            ("a stop", vec![first.clone(), request("host:stop")]),
            (
                "a subscribed request",
                vec![first.clone(), subscribe(SessionList::NAME)],
            ),
            (
                "another event",
                vec![first.clone(), subscribe("settings:changed")],
            ),
            ("a payload", vec![first.clone(), with_payload]),
            ("a key", vec![first.clone(), with_key]),
            ("a stream", vec![first.clone(), stream]),
            ("one twice", vec![first.clone(), list.clone(), list.clone()]),
        ] {
            assert_eq!(Early::read(&bytes(&messages)), Err(NotEarly), "{what}");
        }
        let whole = bytes(&[first, list]);
        assert!(Early::read(&whole).is_ok());
        assert_eq!(Early::read(&whole[..whole.len() - 1]), Err(NotEarly));
        assert_eq!(Early::read(b"SSH-2.0-phone"), Err(NotEarly));
    }
}
