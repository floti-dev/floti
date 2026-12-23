//! A message opened, and what it does to its session's notification.

use std::path::Path;

use floti_protocol::backend::BackendId;
use floti_protocol::noise::PublicKey;
use floti_protocol::push::{PushError, PushKind, PushMessage, PushPrompt};
use serde::Serialize;

use crate::marks::{self, News};
use crate::{Host, Keys, message_pair};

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

/// Opens the message `sealed` and says what to do, or `None` for nothing: it
/// came before, or the person sees for themselves. What came then is not told
/// later either, and takes down what the session's notification said before it.
/// `marks` is the file that remembers what was told.
///
/// `front` is there while the app is in front: the session whose page is on the
/// screen, as `host/session`, or empty. What an agent wrote to its user is in no
/// list of the app's, so only its own page holds that back.
///
/// # Errors
///
/// When no host of `keys` sealed it, or what it holds cannot be read.
pub fn open(
    sealed: &[u8],
    keys: &Keys,
    marks: &Path,
    front: Option<&str>,
) -> Result<Option<Told>, PushError> {
    let (host, message) = opened(sealed, keys)?;
    let news = marks::told(marks, |told| told.take(&host.id, &message));
    let is_message = message.kind == PushKind::Message;
    let seen =
        front.is_some_and(|page| !is_message || page == format!("{}/{}", host.id, message.session));
    Ok(match news {
        News::Old => None,
        News::Over => Some(take_down(host, &message)),
        // Its own page took down what stood there as it came on the screen.
        News::New if seen && !is_message => Some(take_down(host, &message)),
        News::New | News::More if seen => None,
        News::New | News::More => Some(post(host, message, news == News::New)),
    })
}

/// Opens the message `sealed` for a phone that shows something for every
/// message that wakes it. One that came before, or after something newer, is
/// told as the newest there is in its place, without alerting: a second time,
/// that changes nothing. When what was told is over, that newest is of the kind
/// `gone`. `None` is for a late message that something is over, which wakes
/// nothing.
///
/// So that there is one to tell again, `marks` keeps the newest messages too,
/// sealed as they came.
///
/// # Errors
///
/// As [`open`].
pub fn open_or_newest(sealed: &[u8], keys: &Keys, marks: &Path) -> Result<Option<Told>, PushError> {
    let (host, message) = opened(sealed, keys)?;
    let (news, newest) = marks::told(marks, |told| {
        let news = told.take(&host.id, &message);
        let newest = match news {
            News::Old => told.newest(&host.id, &message),
            _ => {
                told.keep(&host.id, &message, sealed);
                None
            }
        };
        (news, newest)
    });
    Ok(match news {
        News::Over => Some(take_down(host, &message)),
        News::New | News::More => Some(post(host, message, news == News::New)),
        News::Old if message.kind == PushKind::Gone => None,
        News::Old => {
            let newest = newest.and_then(|sealed| opened(&sealed, keys).ok());
            let (host, message) = newest.unwrap_or((host, message));
            Some(post(host, message, false))
        }
    })
}

/// The message in `sealed`, and the host that sent it.
fn opened<'a>(sealed: &[u8], keys: &'a Keys) -> Result<(&'a Host, PushMessage), PushError> {
    let of_host = |host: &Host| host.floti_host_key.parse::<PublicKey>().ok();
    let known: Vec<PublicKey> = keys.hosts.iter().filter_map(of_host).collect();
    let (from, message) = PushMessage::open(sealed, &message_pair(&keys.message_key)?, &known)?;
    let host = keys
        .hosts
        .iter()
        .find(|host| of_host(host) == Some(from))
        .ok_or(PushError::Unopened)?;
    Ok((host, message))
}

fn post(host: &Host, message: PushMessage, alert: bool) -> Told {
    Told::Post {
        alert,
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
    }
}

fn take_down(host: &Host, message: &PushMessage) -> Told {
    Told::TakeDown {
        host: host.id.clone(),
        session: message.session,
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::Bytes;
    use floti_protocol::channels::sessions::{PromptAction, PromptAnswer};
    use floti_protocol::noise::KeyPair;
    use floti_protocol::push::PUSH_VERSION;
    use serde_json::json;

    use super::*;

    /// A phone with two computers.
    struct Phone {
        keys: Keys,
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
            Self {
                keys: Keys {
                    message_key: messages.private().expose_secret().to_vec(),
                    hosts: hosts
                        .map(|(id, floti_host_key)| Host {
                            id: id.to_owned(),
                            name: format!("{id}'s name"),
                            floti_host_key,
                        })
                        .into(),
                },
                studio,
                laptop,
                marks: tempfile::tempdir().unwrap(),
            }
        }

        fn marks(&self) -> std::path::PathBuf {
            self.marks.path().join("told.json")
        }

        fn sealed(&self, from: &KeyPair, message: &PushMessage) -> Vec<u8> {
            let to = message_pair(&self.keys.message_key).unwrap().public();
            message.seal(from, &to).unwrap()
        }

        /// As an iPhone opens it: whether it alerts, and what it says and when.
        fn on_an_iphone(&self, message: &PushMessage) -> Option<(bool, PushKind, u64)> {
            let sealed = self.sealed(&self.studio, message);
            match open_or_newest(&sealed, &self.keys, &self.marks()).unwrap() {
                Some(Told::Post { alert, note }) => Some((alert, note.kind, note.at_ms)),
                _ => None,
            }
        }

        fn given(
            &self,
            from: &KeyPair,
            message: &PushMessage,
            front: Option<&str>,
        ) -> Option<Told> {
            let sealed = self.sealed(from, message);
            open(&sealed, &self.keys, &self.marks(), front).unwrap()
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
        let told = phone.given(&phone.laptop, &message(1, 20, PushKind::NeedsYou), None);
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
        let over = phone.given(&phone.laptop, &message(2, 30, PushKind::Gone), None);
        let expected = json!({ "is": "takeDown", "host": "laptop", "session": 7 });
        assert_eq!(serde_json::to_value(over).unwrap(), expected);
    }

    #[test]
    fn what_was_told_is_remembered_from_one_message_to_the_next() {
        let phone = Phone::new();
        let needs = message(1, 20, PushKind::NeedsYou);
        assert!(phone.given(&phone.studio, &needs, None).is_some());
        assert_eq!(phone.given(&phone.studio, &needs, None), None);
        let more = phone.given(&phone.studio, &message(2, 20, PushKind::NeedsYou), None);
        assert!(matches!(more, Some(Told::Post { alert: false, .. })));
    }

    #[test]
    fn in_front_nothing_is_told_then_or_later_and_what_was_told_before_goes() {
        let phone = Phone::new();
        let front = |id, at_ms, kind| {
            let told = phone.given(&phone.studio, &message(id, at_ms, kind), Some(""));
            told.map(|told| matches!(told, Told::TakeDown { session: 7, .. }))
        };
        let first = phone.given(&phone.studio, &message(1, 20, PushKind::NeedsYou), None);
        assert!(matches!(first, Some(Told::Post { .. })));
        assert_eq!(front(2, 20, PushKind::NeedsYou), None);
        // The next prompt: the notification has the last one's question.
        assert_eq!(front(3, 25, PushKind::NeedsYou), Some(true));
        let again = phone.given(&phone.studio, &message(3, 25, PushKind::NeedsYou), None);
        assert_eq!(again, None);
        assert_eq!(front(4, 30, PushKind::Gone), Some(true));
    }

    #[test]
    fn what_an_agent_wrote_is_told_in_front_but_on_its_own_page() {
        let phone = Phone::new();
        let pages = [None, Some(""), Some("laptop/7"), Some("studio/7")];
        let told = (1_u8..).zip(pages).map(|(id, page)| {
            let wrote = message(id, id.into(), PushKind::Message);
            phone.given(&phone.studio, &wrote, page).is_some()
        });
        assert_eq!(told.collect::<Vec<_>>(), [true, true, true, false]);
    }

    #[test]
    fn a_message_from_a_computer_that_is_not_the_phones_is_not_opened() {
        let phone = Phone::new();
        let stranger = KeyPair::generate().unwrap();
        let sealed = phone.sealed(&stranger, &message(1, 20, PushKind::NeedsYou));
        let marks = phone.marks();
        let opened = open(&sealed, &phone.keys, &marks, None);
        assert_eq!(opened, Err(PushError::Unopened));
        let opened = open_or_newest(&sealed, &phone.keys, &marks);
        assert_eq!(opened, Err(PushError::Unopened));
        assert!(!marks.exists());
    }

    #[test]
    fn an_iphone_is_told_the_newest_again_for_a_message_that_is_repeated_or_late() {
        let phone = Phone::new();
        let first = message(1, 20, PushKind::NeedsYou);
        let newer = message(2, 30, PushKind::Finished);
        assert_eq!(
            phone.on_an_iphone(&first),
            Some((true, PushKind::NeedsYou, 20))
        );
        assert_eq!(
            phone.on_an_iphone(&newer),
            Some((true, PushKind::Finished, 30))
        );
        let newest = Some((false, PushKind::Finished, 30));
        assert_eq!(phone.on_an_iphone(&first), newest);
        assert_eq!(phone.on_an_iphone(&newer), newest);
        assert_eq!(
            phone.on_an_iphone(&message(3, 25, PushKind::NeedsYou)),
            newest
        );
        // What the agent wrote has its own place, and its own newest.
        let wrote = message(4, 10, PushKind::Message);
        assert_eq!(
            phone.on_an_iphone(&wrote),
            Some((true, PushKind::Message, 10))
        );
        assert_eq!(
            phone.on_an_iphone(&wrote),
            Some((false, PushKind::Message, 10))
        );
    }

    #[test]
    fn an_iphone_is_told_of_what_is_over_without_a_sound_and_of_no_late_end() {
        let phone = Phone::new();
        let gone = message(1, 30, PushKind::Gone);
        let sealed = phone.sealed(&phone.studio, &gone);
        let told = open_or_newest(&sealed, &phone.keys, &phone.marks()).unwrap();
        assert!(matches!(told, Some(Told::TakeDown { session: 7, .. })));
        let late = phone.on_an_iphone(&message(2, 20, PushKind::NeedsYou));
        assert_eq!(late, Some((false, PushKind::Gone, 30)));
        phone.on_an_iphone(&message(3, 40, PushKind::NeedsYou));
        let late = open_or_newest(&sealed, &phone.keys, &phone.marks()).unwrap();
        assert_eq!(late, None);
    }

    #[test]
    fn a_message_whose_newest_was_not_kept_is_told_itself_without_a_sound() {
        let phone = Phone::new();
        let first = message(1, 20, PushKind::NeedsYou);
        // Opened as a phone does that keeps none.
        phone.given(&phone.studio, &first, None);
        assert_eq!(
            phone.on_an_iphone(&first),
            Some((false, PushKind::NeedsYou, 20))
        );
    }
}
