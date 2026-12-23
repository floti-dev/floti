//! A message opened, and what it does to its session's notification.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use floti_protocol::backend::BackendId;
use floti_protocol::noise::PublicKey;
use floti_protocol::push::{PushError, PushKind, PushMessage, PushPrompt};
use serde::Serialize;

use super::Kept;
use super::marks::{Marks, News};

/// What becomes of a session's notification.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum Told {
    Post {
        /// False for one that only says more of what is shown.
        alert: bool,
        note: Box<Note>,
    },
    TakeDown {
        host: String,
        session: u64,
    },
}

/// What a notification shows.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// The app's own id for the host.
    pub host: String,
    /// The host's name.
    pub computer: String,
    pub session: u64,
    pub at_ms: u64,
    pub name: String,
    pub agent: BackendId,
    pub folder: String,
    pub kind: PushKind,
    pub text: Option<String>,
    pub cut: bool,
    pub prompt: Option<PushPrompt>,
}

/// One message at a time has the marks.
static MARKS: Mutex<()> = Mutex::new(());

/// Opens the message `sealed` and says what to do, or `None` for nothing: it
/// came before, or the app is in `front`, where the person sees for themselves.
/// What came then is not told later either. `marks` is the file that remembers
/// what was told.
pub fn open(
    sealed: &[u8],
    kept: &Kept,
    marks: &Path,
    front: bool,
) -> Result<Option<Told>, PushError> {
    let of_host = |host: &super::Host| host.floti_host_key.parse::<PublicKey>().ok();
    let keys: Vec<PublicKey> = kept.hosts.iter().filter_map(of_host).collect();
    let (from, message) = PushMessage::open(sealed, &kept.message_pair()?, &keys)?;
    let host = kept
        .hosts
        .iter()
        .find(|host| of_host(host) == Some(from))
        .ok_or(PushError::Unopened)?;

    let news = {
        let _alone = MARKS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut told = Marks::read(marks);
        let news = told.take(&host.id, &message);
        // Not kept, the worst is that one is told twice.
        let _ = told.write(marks);
        news
    };
    Ok(match news {
        News::Old => None,
        News::Over => Some(Told::TakeDown {
            host: host.id.clone(),
            session: message.session,
        }),
        News::New | News::More if front => None,
        News::New | News::More => Some(Told::Post {
            alert: news == News::New,
            note: Box::new(Note {
                host: host.id.clone(),
                computer: host.name.clone(),
                session: message.session,
                at_ms: message.at_ms,
                name: message.name,
                agent: message.agent,
                folder: message.folder,
                kind: message.kind,
                text: message.text,
                cut: message.cut,
                prompt: message.prompt,
            }),
        }),
    })
}

#[cfg(test)]
mod tests {
    use floti_protocol::Bytes;
    use floti_protocol::channels::sessions::{PromptAction, PromptAnswer};
    use floti_protocol::noise::KeyPair;
    use floti_protocol::push::PUSH_VERSION;
    use serde_json::json;

    use super::super::tests::kept;
    use super::*;

    /// A phone with two computers.
    struct Phone {
        kept: Kept,
        studio: KeyPair,
        laptop: KeyPair,
        marks: tempfile::TempDir,
    }

    impl Phone {
        fn new() -> Self {
            let [studio, laptop, messages] = [(); 3].map(|()| KeyPair::generate().unwrap());
            let hosts = [
                ("broken", "no key".to_owned()),
                ("studio", studio.public().to_hex()),
                ("laptop", laptop.public().to_hex()),
            ];
            let hosts: Vec<_> = hosts.iter().map(|(id, key)| (*id, key.as_str())).collect();
            Self {
                kept: kept(messages.private().expose_secret(), &hosts),
                studio,
                laptop,
                marks: tempfile::tempdir().unwrap(),
            }
        }

        fn given(&self, from: &KeyPair, message: &PushMessage, front: bool) -> Option<Told> {
            let to = self.kept.message_pair().unwrap().public();
            let sealed = message.seal(from, &to).unwrap();
            open(
                &sealed,
                &self.kept,
                &self.marks.path().join("told.json"),
                front,
            )
            .unwrap()
        }
    }

    fn message(id: u8, at_ms: u64, kind: PushKind) -> PushMessage {
        PushMessage {
            v: PUSH_VERSION,
            id: Bytes(vec![id; 16]),
            at_ms,
            session: 7,
            name: "checkout".to_owned(),
            agent: BackendId::claude_code(),
            folder: "shop".to_owned(),
            kind,
            text: Some("Wants to run ls".to_owned()),
            cut: false,
            prompt: Some(PushPrompt {
                id: "ab".to_owned(),
                action: PromptAction::Run,
                answers: vec![PromptAnswer::AllowOnce, PromptAnswer::Deny],
            }),
        }
    }

    #[test]
    fn a_message_is_told_as_its_computers_and_with_all_it_says() {
        let phone = Phone::new();
        let told = phone.given(&phone.laptop, &message(1, 20, PushKind::NeedsYou), false);
        // As Kotlin reads it.
        let expected = json!({
            "is": "post",
            "alert": true,
            "note": {
                "host": "laptop", "computer": "laptop's name", "session": 7, "atMs": 20,
                "name": "checkout", "agent": "claude-code", "folder": "shop",
                "kind": "needsYou", "text": "Wants to run ls", "cut": false,
                "prompt": { "id": "ab", "action": "run", "answers": ["allowOnce", "deny"] },
            },
        });
        assert_eq!(serde_json::to_value(told).unwrap(), expected);
        let over = phone.given(&phone.laptop, &message(2, 30, PushKind::Gone), false);
        let expected = json!({ "is": "takeDown", "host": "laptop", "session": 7 });
        assert_eq!(serde_json::to_value(over).unwrap(), expected);
    }

    #[test]
    fn what_was_told_is_remembered_from_one_message_to_the_next() {
        let phone = Phone::new();
        let needs = message(1, 20, PushKind::NeedsYou);
        assert!(phone.given(&phone.studio, &needs, false).is_some());
        assert_eq!(phone.given(&phone.studio, &needs, false), None);
        let more = phone.given(&phone.studio, &message(2, 20, PushKind::NeedsYou), false);
        assert!(matches!(more, Some(Told::Post { alert: false, .. })));
    }

    #[test]
    fn in_front_nothing_is_told_then_or_later_and_what_is_over_still_goes() {
        let phone = Phone::new();
        let needs = message(1, 20, PushKind::NeedsYou);
        assert_eq!(phone.given(&phone.studio, &needs, true), None);
        assert_eq!(phone.given(&phone.studio, &needs, false), None);
        let over = phone.given(&phone.studio, &message(2, 30, PushKind::Gone), true);
        assert!(matches!(over, Some(Told::TakeDown { session: 7, .. })));
    }

    #[test]
    fn a_message_from_a_computer_that_is_not_the_phones_is_not_opened() {
        let phone = Phone::new();
        let to = phone.kept.message_pair().unwrap().public();
        let stranger = KeyPair::generate().unwrap();
        let sealed = message(1, 20, PushKind::NeedsYou)
            .seal(&stranger, &to)
            .unwrap();
        let marks = phone.marks.path().join("told.json");
        let opened = open(&sealed, &phone.kept, &marks, false);
        assert_eq!(opened, Err(PushError::Unopened));
        assert!(!marks.exists());
    }
}
