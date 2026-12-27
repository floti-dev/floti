//! What a host tells a phone that is not connected: one [`PushMessage`],
//! sealed so that only that phone can read it.
//!
//! It goes through a relay and the phone's push service, and neither can read
//! it or learn which computer or session it is about. It is sealed from the
//! host's own key, the one the phone pinned, to a key the phone made for
//! messages alone (`push:register`). A phone tries the keys of the computers
//! it knows, and the one that opens a message is the one it came from.
//!
//! A push service may deliver twice, late or in another order. A phone drops
//! an [`id`](PushMessage::id) it has seen, and whatever is older for its
//! session than what it showed last ([`at_ms`](PushMessage::at_ms)).
//!
//! No channel carries a message, so it is not in the generated schema.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::backend::BackendId;
use crate::bytes::Bytes;
use crate::channels::sessions::{PromptAction, PromptAnswer};
use crate::noise::{KeyPair, NoiseError, PublicKey, open_one_way, seal_one_way};

/// Mixed into every seal, so nothing else sealed under the same keys can be
/// taken for a message, nor a message for anything else.
pub const PUSH_PROLOGUE: &[u8] = b"floti push 1";

/// The version of what is inside the seal.
pub const PUSH_VERSION: u8 = 1;

/// The most a message holds before it is sealed. A push service takes 4 KB,
/// with base64 and the keys around it.
pub const PUSH_MESSAGE_BYTES: usize = 2900;

/// The most of a session's or folder's name a message carries, in bytes.
const NAME_BYTES: usize = 200;

/// The length of [`PushMessage::id`].
pub const PUSH_ID_LEN: usize = 16;

/// What happened to a session.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushMessage {
    /// [`PUSH_VERSION`].
    pub v: u8,
    /// [`PUSH_ID_LEN`] random bytes, new for every message.
    pub id: Bytes,
    /// When it happened, by the host's clock. Of two messages about one
    /// session the later has the higher. One that only says more of what an
    /// earlier one told has the same, and its own `id`: a phone puts it in
    /// that one's place without alerting again. A
    /// [`Message`](PushKind::Message) is older or newer only than another.
    pub at_ms: u64,
    /// The host's number for the session (`hostSessionId`).
    pub session: u64,
    /// The name the session's page has.
    pub name: String,
    /// The backend that runs it.
    pub agent: BackendId,
    /// The last name of its folder's path.
    pub folder: String,
    pub kind: PushKind,
    /// For `needsYou`, what it asks, as one says it: "Wants to run …" with
    /// the whole command, or "Waiting on a question". For `finished`, the
    /// agent's last message, where it was there in time, after a line that says
    /// so where something the session started still runs. For `message`, what
    /// the agent wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Whether there was more of `text`.
    #[serde(default)]
    pub cut: bool,
    /// The permission prompt it waits on, for `needsYou`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<PushPrompt>,
}

/// Why a phone is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PushKind {
    NeedsYou,
    Finished,
    /// What the phone was told of is over: the notification goes, but not one
    /// a `message` made.
    Gone,
    /// The agent wrote to the user itself (`notify_user`). It has a place of
    /// its own beside the session's other notification: only a later one
    /// takes it, and the user opening the session ends it. A phone that has
    /// the session open is sent it too, and has nothing to show.
    Message,
}

/// A prompt a phone may answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushPrompt {
    /// The id `session:answerPrompt` names.
    pub id: String,
    pub action: PromptAction,
    /// The answers that may be given from the message. `allowOnce` is not
    /// among them when `text` was cut: nobody allows what they cannot read.
    pub answers: Vec<PromptAnswer>,
}

/// Says which message it is and nothing of what it says.
impl fmt::Debug for PushMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PushMessage")
            .field("session", &self.session)
            .field("kind", &self.kind)
            .field("at_ms", &self.at_ms)
            .finish_non_exhaustive()
    }
}

/// Why a message could not be sealed or opened. Repeats nothing of it.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PushError {
    /// Too long even without its text.
    #[error("the message is too long to send")]
    TooLong,
    /// None of the computers' keys opens it.
    #[error("the message is from no computer this phone knows")]
    Unopened,
    /// It opened, and holds a message of another version.
    #[error("the message is of version {0}, which this version does not read")]
    Version(u8),
    /// It opened, and what it holds is no message.
    #[error("the message cannot be read")]
    Unreadable,
    #[error(transparent)]
    Noise(#[from] NoiseError),
}

/// What every version of a message starts from.
#[derive(Deserialize)]
struct Versioned {
    v: u8,
}

impl PushMessage {
    /// Seals the message from `host` to `phone`, its text cut to fit.
    pub fn seal(&self, host: &KeyPair, phone: &PublicKey) -> Result<Vec<u8>, PushError> {
        Ok(seal_one_way(host, phone, PUSH_PROLOGUE, &self.fitted()?)?)
    }

    /// Opens a message for `phone` with the first of `hosts`' keys that does,
    /// and answers that key.
    pub fn open(
        sealed: &[u8],
        phone: &KeyPair,
        hosts: &[PublicKey],
    ) -> Result<(PublicKey, Self), PushError> {
        let (host, inside) = hosts
            .iter()
            .find_map(|host| {
                let opened = open_one_way(phone, host, PUSH_PROLOGUE, sealed).ok()?;
                Some((*host, opened))
            })
            .ok_or(PushError::Unopened)?;
        let read = |_| PushError::Unreadable;
        let Versioned { v } = ciborium::from_reader(inside.as_slice()).map_err(read)?;
        if v != PUSH_VERSION {
            return Err(PushError::Version(v));
        }
        let message = ciborium::from_reader(inside.as_slice()).map_err(read)?;
        Ok((host, message))
    }

    /// The message in at most [`PUSH_MESSAGE_BYTES`].
    fn fitted(&self) -> Result<Vec<u8>, PushError> {
        let mut message = self.clone();
        shorten(&mut message.name);
        shorten(&mut message.folder);
        message.allow_only_what_is_read();
        let whole = message.encoded()?;
        if whole.len() <= PUSH_MESSAGE_BYTES {
            return Ok(whole);
        }
        let text = message.text.replace(String::new()).unwrap_or_default();
        message.cut = true;
        message.allow_only_what_is_read();
        // A text of this length has two more bytes of length than an empty one.
        let room = PUSH_MESSAGE_BYTES
            .checked_sub(message.encoded()?.len() + 2)
            .filter(|_| !text.is_empty())
            .ok_or(PushError::TooLong)?;
        message.text = Some(text[..text.floor_char_boundary(room)].to_owned());
        message.encoded()
    }

    fn allow_only_what_is_read(&mut self) {
        if let Some(prompt) = self.prompt.as_mut().filter(|_| self.cut) {
            prompt
                .answers
                .retain(|answer| *answer != PromptAnswer::AllowOnce);
        }
    }

    fn encoded(&self) -> Result<Vec<u8>, PushError> {
        let mut bytes = Vec::new();
        ciborium::into_writer(self, &mut bytes).map_err(|_| PushError::Unreadable)?;
        Ok(bytes)
    }
}

fn shorten(name: &mut String) {
    if name.len() > NAME_BYTES {
        name.truncate(name.floor_char_boundary(NAME_BYTES - '…'.len_utf8()));
        name.push('…');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::ONE_WAY_OVERHEAD;

    fn message(text: Option<&str>) -> PushMessage {
        PushMessage {
            v: PUSH_VERSION,
            id: Bytes(vec![7; PUSH_ID_LEN]),
            at_ms: 1_766_500_000_000,
            session: 12,
            name: "checkout".into(),
            agent: BackendId::claude_code(),
            folder: "shop".into(),
            kind: PushKind::NeedsYou,
            text: text.map(str::to_owned),
            cut: false,
            prompt: Some(PushPrompt {
                id: "ab".repeat(16),
                action: PromptAction::Run,
                answers: vec![PromptAnswer::AllowOnce, PromptAnswer::Deny],
            }),
        }
    }

    fn keys() -> (KeyPair, KeyPair) {
        (KeyPair::generate().unwrap(), KeyPair::generate().unwrap())
    }

    #[test]
    fn only_the_phone_it_is_for_opens_it_and_learns_which_host_sent_it() {
        let (host, phone) = keys();
        let (other_host, other_phone) = keys();
        let said = message(Some("Wants to run pnpm test"));
        let sealed = said.seal(&host, &phone.public()).unwrap();
        for part in [&b"checkout"[..], b"shop", b"pnpm", b"claude"] {
            assert!(!sealed.windows(part.len()).any(|window| window == part));
        }

        let hosts = [other_host.public(), host.public()];
        assert_eq!(
            PushMessage::open(&sealed, &phone, &hosts),
            Ok((host.public(), said.clone()))
        );
        // Another phone, the host itself, and a phone that does not know it.
        for (reader, hosts) in [
            (&other_phone, &hosts[..]),
            (&host, &[phone.public(), host.public()]),
            (&phone, &hosts[..1]),
            (&phone, &[]),
        ] {
            let opened = PushMessage::open(&sealed, reader, hosts);
            assert_eq!(opened, Err(PushError::Unopened));
        }
        // Made by someone who knows the phone's public key and the host's.
        let forged = said.seal(&other_host, &phone.public()).unwrap();
        let opened = PushMessage::open(&forged, &phone, &[host.public()]);
        assert_eq!(opened, Err(PushError::Unopened));
    }

    #[test]
    fn what_was_changed_shortened_or_sealed_for_another_use_does_not_open() {
        let (host, phone) = keys();
        let sealed = message(None).seal(&host, &phone.public()).unwrap();
        let open = |sealed: &[u8]| PushMessage::open(sealed, &phone, &[host.public()]);
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        let other_use = seal_one_way(&host, &phone.public(), b"another", b"hello").unwrap();
        for bad in [&changed[..], &sealed[..sealed.len() - 1], &[], &other_use] {
            assert_eq!(open(bad), Err(PushError::Unopened));
        }
    }

    #[test]
    fn a_message_of_another_version_or_none_at_all_is_told_apart() {
        let (host, phone) = keys();
        let inside = |bytes: &[u8]| {
            let sealed = seal_one_way(&host, &phone.public(), PUSH_PROLOGUE, bytes).unwrap();
            PushMessage::open(&sealed, &phone, &[host.public()]).unwrap_err()
        };
        // {"v": 2}, and {"v": 1} with nothing else in it.
        assert_eq!(inside(&[0xa1, 0x61, b'v', 2]), PushError::Version(2));
        assert_eq!(inside(&[0xa1, 0x61, b'v', 1]), PushError::Unreadable);
        assert_eq!(inside(b"hello"), PushError::Unreadable);
    }

    #[test]
    fn a_long_text_is_cut_between_characters_to_what_fits_and_cannot_be_allowed() {
        let (host, phone) = keys();
        for text in ["é".repeat(4000), "x".repeat(4000), "x€".repeat(9000)] {
            let sealed = message(Some(&text)).seal(&host, &phone.public()).unwrap();
            let inside = sealed.len() - ONE_WAY_OVERHEAD;
            assert!(
                (PUSH_MESSAGE_BYTES - 3..=PUSH_MESSAGE_BYTES).contains(&inside),
                "{inside}"
            );
            let (_, read) = PushMessage::open(&sealed, &phone, &[host.public()]).unwrap();
            assert!(read.cut && text.starts_with(read.text.as_deref().unwrap()));
            assert_eq!(read.prompt.unwrap().answers, [PromptAnswer::Deny]);
        }
        // One that fits is whole.
        let text = "x".repeat(2500);
        let sealed = message(Some(&text)).seal(&host, &phone.public()).unwrap();
        let (_, read) = PushMessage::open(&sealed, &phone, &[host.public()]).unwrap();
        assert_eq!(read, message(Some(&text)));
    }

    #[test]
    fn a_long_name_is_shortened_and_what_cannot_fit_is_refused() {
        let (host, phone) = keys();
        let mut said = message(Some("ok"));
        said.name = "ü".repeat(5000);
        said.folder = "f".repeat(5000);
        let sealed = said.seal(&host, &phone.public()).unwrap();
        let (_, read) = PushMessage::open(&sealed, &phone, &[host.public()]).unwrap();
        assert!(read.name.len() <= NAME_BYTES && read.name.ends_with("ü…"));
        assert!(read.folder.len() == NAME_BYTES && read.folder.ends_with("f…"));
        assert_eq!((read.text.as_deref(), read.cut), (Some("ok"), false));

        said.prompt.as_mut().unwrap().id = "a".repeat(5000);
        assert_eq!(said.seal(&host, &phone.public()), Err(PushError::TooLong));
    }

    #[test]
    fn a_message_prints_nothing_it_says() {
        let printed = format!("{:?}", message(Some("Wants to run pnpm test")));
        for part in ["checkout", "shop", "pnpm", "abab"] {
            assert!(!printed.contains(part), "{printed}");
        }
    }
}
