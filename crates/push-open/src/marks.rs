//! What was told of each session, so a message that comes twice, late or in
//! another order changes nothing. It is ids and times, with no names and no
//! words, in a file of its own. On an iPhone it is the newest messages too, as
//! they came: sealed.

use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use floti_protocol::push::{PushKind, PushMessage};
use serde::{Deserialize, Serialize};

/// How many messages and places are remembered, the newest.
const MOST_IDS: usize = 200;
const MOST_SESSIONS: usize = 500;

/// How many places have their newest message kept. A message is up to 3 KB, and
/// an extension has little memory to read them all into.
const MOST_KEPT: usize = 50;

/// One message at a time has the marks, in this process.
static MARKS: Mutex<()> = Mutex::new(());

/// Reads the marks in `file`, gives them to `take` and writes them, with nobody
/// else at them meanwhile: an iPhone's app and its extension are two processes,
/// and a message may come to both at once.
pub(super) fn told<T>(file: &Path, take: impl FnOnce(&mut Marks) -> T) -> T {
    let _alone = MARKS.lock().unwrap_or_else(PoisonError::into_inner);
    // iOS ends an app it suspends while it holds a lock on a file it shares, so
    // this is held for the reading and writing alone. It goes with the file.
    let _locked = lock(file);
    let mut marks = Marks::read(file);
    let taken = take(&mut marks);
    // Not kept, the worst is that one is told twice.
    let _ = marks.write(file);
    taken
}

/// Waits for the lock on `file`, a file beside it: `file` itself is replaced
/// as it is written. Without it, the worst is that one is told twice.
fn lock(file: &Path) -> Option<File> {
    let beside = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file.with_extension("lock"))
        .ok()?;
    beside.lock().ok()?;
    Some(beside)
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Marks {
    /// The messages that came, the newest last.
    ids: VecDeque<String>,
    /// The last in each place a notification has, by its host, its session's
    /// number and, for what the agent wrote itself, `/message`.
    sessions: BTreeMap<String, Mark>,
    /// The newest message in a place, sealed as it came, where it is kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    newest: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mark {
    at_ms: u64,
    says: Says,
}

/// How much a message says of one happening, least first. The most is that it
/// is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Says {
    That,
    What,
    /// What, and with which answers.
    Asks,
    Over,
}

/// What a message is to the notification that has its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum News {
    /// Something that happened after it.
    New,
    /// More of what it told.
    More,
    /// It is over.
    Over,
    /// Nothing: it came before, or something newer did.
    Old,
}

impl Marks {
    fn read(file: &Path) -> Self {
        let kept = std::fs::read(file).ok();
        kept.and_then(|kept| serde_json::from_slice(&kept).ok())
            .unwrap_or_default()
    }

    /// In one step, so a phone that goes off meanwhile has the old or the new.
    fn write(&self, file: &Path) -> std::io::Result<()> {
        let beside = file.with_extension("new");
        std::fs::write(&beside, serde_json::to_vec(self)?)?;
        std::fs::rename(beside, file)
    }

    /// What `message` from `host` is, remembered from here on.
    pub fn take(&mut self, host: &str, message: &PushMessage) -> News {
        let id = STANDARD_NO_PAD.encode(&message.id.0);
        if self.ids.contains(&id) {
            return News::Old;
        }
        self.ids.push_back(id);
        if self.ids.len() > MOST_IDS {
            self.ids.pop_front();
        }

        let session = place(host, message);
        let says = Says::of(message);
        let last = self.sessions.get(&session);
        let news = match last {
            Some(last) if (message.at_ms, says) < (last.at_ms, last.says) => return News::Old,
            _ if says == Says::Over => News::Over,
            Some(last) if message.at_ms == last.at_ms => News::More,
            _ => News::New,
        };
        let mark = Mark {
            at_ms: message.at_ms,
            says,
        };
        self.sessions.insert(session, mark);
        if self.sessions.len() > MOST_SESSIONS {
            let oldest = self.sessions.iter().min_by_key(|(_, mark)| mark.at_ms);
            if let Some(oldest) = oldest.map(|(session, _)| session.clone()) {
                self.sessions.remove(&oldest);
                self.newest.remove(&oldest);
            }
        }
        news
    }

    /// Keeps `message` from `host`, which came as `sealed` and is now the last
    /// in its place.
    pub fn keep(&mut self, host: &str, message: &PushMessage, sealed: &[u8]) {
        let sealed = STANDARD_NO_PAD.encode(sealed);
        self.newest.insert(place(host, message), sealed);
        if self.newest.len() > MOST_KEPT {
            let at = |place: &String| self.sessions.get(place).map(|mark| mark.at_ms);
            if let Some(oldest) = self.newest.keys().min_by_key(|place| at(place)).cloned() {
                self.newest.remove(&oldest);
            }
        }
    }

    /// The message that is the last in the place of `message` from `host`,
    /// sealed as it came, where it was kept.
    pub fn newest(&self, host: &str, message: &PushMessage) -> Option<Vec<u8>> {
        let sealed = self.newest.get(&place(host, message))?;
        STANDARD_NO_PAD.decode(sealed).ok()
    }
}

/// The place `message` from `host` has among the notifications.
fn place(host: &str, message: &PushMessage) -> String {
    let own = match message.kind {
        PushKind::Message => "/message",
        _ => "",
    };
    format!("{host}/{}{own}", message.session)
}

impl Says {
    fn of(message: &PushMessage) -> Self {
        match message {
            _ if message.kind == PushKind::Gone => Self::Over,
            _ if message.prompt.is_some() => Self::Asks,
            _ if message.text.is_some() => Self::What,
            _ => Self::That,
        }
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::Bytes;
    use floti_protocol::backend::BackendId;
    use floti_protocol::channels::sessions::PromptAction;
    use floti_protocol::push::{PUSH_VERSION, PushPrompt};

    use super::*;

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
            text: None,
            cut: false,
            prompt: None,
        }
    }

    fn asks(message: PushMessage) -> PushMessage {
        let prompt = PushPrompt {
            id: "ab".to_owned(),
            action: PromptAction::Run,
            answers: Vec::new(),
        };
        PushMessage {
            text: Some("Wants to run ls".to_owned()),
            prompt: Some(prompt),
            ..message
        }
    }

    #[test]
    fn a_message_that_came_before_or_after_a_newer_one_is_old() {
        let mut marks = Marks::default();
        let needs = message(1, 20, PushKind::NeedsYou);
        assert_eq!(marks.take("studio", &needs), News::New);
        assert_eq!(marks.take("studio", &needs), News::Old);
        let late = message(2, 10, PushKind::Finished);
        assert_eq!(marks.take("studio", &late), News::Old);
        // Another computer's session of the same number.
        assert_eq!(
            marks.take("laptop", &message(3, 10, PushKind::Finished)),
            News::New
        );
        assert_eq!(
            marks.take("studio", &message(4, 30, PushKind::Finished)),
            News::New
        );
    }

    #[test]
    fn what_says_more_of_the_same_is_more_and_what_says_less_is_old() {
        let mut marks = Marks::default();
        marks.take("studio", &message(1, 20, PushKind::NeedsYou));
        let more = asks(message(2, 20, PushKind::NeedsYou));
        assert_eq!(marks.take("studio", &more), News::More);
        let again = PushMessage {
            id: Bytes(vec![3; 16]),
            ..more
        };
        assert_eq!(marks.take("studio", &again), News::More);
        assert_eq!(
            marks.take("studio", &message(4, 20, PushKind::NeedsYou)),
            News::Old
        );
    }

    #[test]
    fn what_is_over_stays_over_until_something_happens() {
        let mut marks = Marks::default();
        marks.take("studio", &message(1, 20, PushKind::NeedsYou));
        assert_eq!(
            marks.take("studio", &message(2, 10, PushKind::Gone)),
            News::Old
        );
        assert_eq!(
            marks.take("studio", &message(3, 25, PushKind::Gone)),
            News::Over
        );
        let late = asks(message(4, 20, PushKind::NeedsYou));
        assert_eq!(marks.take("studio", &late), News::Old);
        assert_eq!(
            marks.take("studio", &message(5, 40, PushKind::NeedsYou)),
            News::New
        );
        // One that comes before what it ends.
        assert_eq!(
            marks.take("laptop", &message(6, 25, PushKind::Gone)),
            News::Over
        );
        assert_eq!(
            marks.take("laptop", &message(7, 20, PushKind::NeedsYou)),
            News::Old
        );
    }

    #[test]
    fn what_the_agent_wrote_has_a_place_of_its_own() {
        let mut marks = Marks::default();
        let mut take = |id, at_ms, kind| marks.take("studio", &message(id, at_ms, kind));
        assert_eq!(take(1, 20, PushKind::NeedsYou), News::New);
        // Older than what the session's other one says, and all the same new.
        assert_eq!(take(2, 10, PushKind::Message), News::New);
        assert_eq!(take(3, 30, PushKind::Gone), News::Over);
        assert_eq!(take(4, 5, PushKind::Message), News::Old);
        assert_eq!(take(5, 25, PushKind::Message), News::New);
        assert_eq!(take(6, 25, PushKind::Finished), News::Old);
    }

    #[test]
    fn only_the_newest_are_remembered() {
        let mut marks = Marks::default();
        for number in 0..1000_u64 {
            let mut each = message(0, number, PushKind::Finished);
            each.id = Bytes(number.to_le_bytes().to_vec());
            each.session = number;
            assert_eq!(marks.take("studio", &each), News::New);
            marks.keep("studio", &each, b"sealed");
        }
        assert_eq!(
            (marks.ids.len(), marks.sessions.len()),
            (MOST_IDS, MOST_SESSIONS)
        );
        assert!(marks.sessions.contains_key("studio/999"));
        assert!(!marks.sessions.contains_key("studio/499"));
        assert_eq!(marks.newest.len(), MOST_KEPT);
        assert!(marks.newest.contains_key("studio/999"));
        assert!(!marks.newest.contains_key("studio/949"));
    }
}
