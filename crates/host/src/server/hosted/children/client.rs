//! What a client queues for a session without typing into its terminal
//! (`session:enqueue`), such as a phone that shows the session's
//! conversation and not its screen, and the stop of a session's turn it asks
//! for (`session:interrupt`).
//!
//! **The same queue, under the same gates.** The text waits in the
//! recipient's queue ([`super::queue`]) behind whatever was sent to it
//! before, and is typed by the same delivery ([`super::send`]). It is the
//! user's own words, so it is typed as written, with no line over it, and it
//! reaches any session that takes typed turns.
//!
//! **It comes after the keys typed before it.** Keys in a terminal hold an
//! agent's message until the turn they give ends. They hold the user's own
//! only when typed after it was sent ([`Queued::typed_until`]): the keys
//! before it are the same person's, who has moved on to this client, and may
//! have begun no turn.
//!
//! **It is not a person's typing.** A queued text holds no other, and it
//! gives its client no say in the terminal's size.
//!
//! **Pictures go with it.** They were sent before it ([`super::pictures`]),
//! and it is queued with all of them or not at all. An agent that is not known
//! to take pictures is sent none.
//!
//! **Sent once.** A client that may send one text twice, such as an answer
//! given from a notification while the connection was lost, names it (`once`).
//! The session it was sent to is never given it again, whatever became of the
//! first, whose id is the answer.
//!
//! **Given during the turn it waits for.** The user may have one that waits
//! only for the turn to end typed at once (`session:sendNow`,
//! [`super::send`]), where the agent takes a message then. The list says
//! which these are.
//!
//! **Taken back only while it waits.** A cancel takes its turn with the
//! typing of the recipient's messages, so a text is either never typed or
//! was typed whole. The pictures of one taken back are removed.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use floti_protocol::Bytes;
use floti_protocol::channels::common::{SessionRecord, SessionStatus};
use floti_protocol::channels::sessions::{
    ClientMessage, ClientMessageState, ENQUEUE_ONCE_LEN, MessageWait, SessionPictureRequest,
};
use tokio::sync::watch;

use super::off_runtime;
use super::pictures::{self, Sent};
use super::queue::{self, FromClient, Hold, Outcome};
use super::send::NO_STOP_KEY;
use crate::agent::live::LaunchedWith;
use crate::agent::transcript::parse_instant;
use crate::agent::{AgentBackend, AgentInput, hex};
use crate::conversation::Readings;
use crate::server::hosted::{Hosted, session_id};
use crate::server::records;
use crate::session::SessionId;
use crate::store::Store;

/// The longest text taken, in bytes.
const TEXT_BYTES: usize = 256 * 1024;

/// The most text clients may have waiting for one session, in bytes. With
/// [`TEXT_BYTES`] it keeps a session's list of messages within a frame.
const WAITING_BYTES: usize = 1024 * 1024;

/// The most pictures clients may have waiting for one session in its queue.
const WAITING_PICTURES: i64 = 30;

const NOT_AN_AGENT: &str = "This session is not an agent, so it takes no messages.";
const TAKES_NO_PICTURES: &str = "This agent takes no pictures.";

/// Where a session's conversation is read.
pub(crate) struct ConversationSource {
    /// The session's backend, where this host has it.
    pub backend: Option<Arc<dyn AgentBackend>>,
    /// The conversation the session is in now, where it has one.
    pub conversation: Option<String>,
    /// When its program started, in epoch milliseconds, while it runs. A
    /// session outlives its host, and this with it.
    pub runs_since: Option<u64>,
    /// What it was started with.
    pub launched: LaunchedWith,
    /// What reads it.
    pub readings: Arc<Readings>,
}

impl Hosted {
    /// Session `session`'s row and the name of the agent it runs.
    ///
    /// # Errors
    ///
    /// A sentence when there is no such session.
    pub(crate) fn known(&self, session: u64) -> Result<(SessionRecord, String), String> {
        self.describe(session).ok_or_else(|| unknown(session))
    }

    /// Where session `session`'s conversation is read.
    ///
    /// # Errors
    ///
    /// A sentence when there is no such session, or its row cannot be read.
    pub(crate) fn conversation_of(&self, session: u64) -> Result<ConversationSource, String> {
        let store = self.ledger.store();
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let record = records::read_record(&store, id).map_err(|_| unknown(session))?;
        let conversation =
            records::current_conversation(&store, id).map_err(|err| err.to_string())?;
        Ok(ConversationSource {
            backend: self.find_backend(&record.backend).cloned(),
            conversation,
            runs_since: (record.status == SessionStatus::Running)
                .then(|| parse_instant(&record.started_at))
                .flatten(),
            launched: LaunchedWith {
                cwd: record.cwd.into(),
                argv: record.argv,
                folder: self
                    .sessions
                    .get(id)
                    .and_then(|session| session.launch_folder().map(Path::to_path_buf)),
            },
            readings: Arc::clone(&self.readings),
        })
    }

    /// Takes a piece of a picture for a message to come. How many of the
    /// picture's bytes the host has. Call it from a blocking thread.
    ///
    /// # Errors
    ///
    /// A sentence when the session is unknown, has ended or takes no pictures,
    /// or the piece is not taken ([`pictures::Pictures::take`]).
    pub(crate) fn picture_from_client(&self, piece: &SessionPictureRequest) -> Result<u64, String> {
        let session = piece.host_session_id;
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let input = self.running_input(&self.ledger.store(), session, id)?;
        takes_pictures(input.as_ref())?;
        let running = self.sessions.get(id);
        let launch = running
            .as_ref()
            .and_then(|session| session.launch_folder())
            .ok_or(TAKES_NO_PICTURES)?;
        self.children
            .pictures
            .take(id, launch, piece, || self.sessions.get(id).is_some())
    }

    /// Queues `text` with the pictures `with`, named by their upload ids, as
    /// session `session`'s next turn and has its queue delivered as far as it
    /// can be. The message's id, or that of the one the session was sent under
    /// the same `once` before, with nothing queued. Call it from a blocking
    /// thread of a Tokio runtime.
    ///
    /// # Errors
    ///
    /// A sentence when there is neither text nor a picture, the text is past
    /// [`TEXT_BYTES`], it would take what waits past [`WAITING_BYTES`] or
    /// [`WAITING_PICTURES`], a picture is not here whole, or the session is
    /// unknown, has ended, or takes no typed turns or no pictures, or when
    /// `once` is not [`ENQUEUE_ONCE_LEN`] bytes.
    pub(crate) fn enqueue_from_client(
        self: &Arc<Self>,
        session: u64,
        text: &str,
        with: &[String],
        once: Option<&Bytes>,
    ) -> Result<u64, String> {
        if text.trim().is_empty() && with.is_empty() {
            return Err("There is no text to send.".to_owned());
        }
        if once.is_some_and(|once| once.0.len() != ENQUEUE_ONCE_LEN) {
            return Err(format!(
                "What names a message once is {ENQUEUE_ONCE_LEN} bytes."
            ));
        }
        let once = once.map(|once| hex(&once.0));
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        // Before anything that may have changed since it was sent first.
        if let Some(once) = &once
            && let Some(first) =
                queue::sent_once(&self.ledger.store(), id, once).map_err(|err| err.to_string())?
        {
            return u64::try_from(first).map_err(|err| err.to_string());
        }
        let queue = |pictures: &[Sent]| {
            let store = self.ledger.store();
            let input = self.running_input(&store, session, id)?;
            if !pictures.is_empty() {
                takes_pictures(input.as_ref())?;
            } else if input.is_none() {
                return Err(NOT_AN_AGENT.to_owned());
            }
            push(&store, id, text, pictures, once.as_deref())
        };
        let message = if with.is_empty() {
            queue(&[])?
        } else {
            self.children.pictures.send(id, with, queue)?
        };
        self.children.news.message_settled();
        let hosted = Arc::clone(self);
        // A session that ended meanwhile has it dropped here.
        tokio::spawn(async move {
            hosted.deliver_to(id, None).await;
        });
        u64::try_from(message).map_err(|err| err.to_string())
    }

    /// Stops the turn session `session` is in, with its backend's own key or
    /// by an order. Whether there was one to stop. Only a stop `by_person`
    /// refuses what a prompt asks. Call it from a blocking thread of a Tokio
    /// runtime.
    ///
    /// # Errors
    ///
    /// A sentence when the session is unknown, has ended, runs a command, or
    /// is an agent with no key that stops a turn.
    pub(crate) fn interrupt_from_client(
        self: &Arc<Self>,
        session: u64,
        by_person: bool,
    ) -> Result<bool, String> {
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let input = self.running_input(&self.ledger.store(), session, id)?;
        can_be_stopped(self.ledger.runs_command(id), input.as_ref())?;
        self.stop_turn(id, by_person)
    }

    /// How session `session`, whose id is `id`, takes a turn, or `None` when
    /// it takes none.
    ///
    /// # Errors
    ///
    /// A sentence when it is unknown or has ended.
    pub(super) fn running_input(
        &self,
        store: &Store,
        session: u64,
        id: SessionId,
    ) -> Result<Option<AgentInput>, String> {
        let record = records::read_record(store, id).map_err(|_| unknown(session))?;
        let running = record.status == SessionStatus::Running
            && self
                .sessions
                .get(id)
                .is_some_and(|session| session.takes_messages());
        if !running {
            return Err("The session has ended.".to_owned());
        }
        Ok(self
            .find_backend(&record.backend)
            .and_then(|backend| backend.input()))
    }

    /// Takes back message `message`, a client's to session `session`, if it
    /// still waits. Whether it did. Call it from a blocking thread.
    ///
    /// # Errors
    ///
    /// A sentence when the queue cannot be read.
    pub(crate) fn cancel_from_client(&self, session: u64, message: u64) -> Result<bool, String> {
        let (Some(id), Ok(message)) = (session_id(session), i64::try_from(message)) else {
            return Ok(false);
        };
        let turn = self.children.typing_lock(id);
        let _one_at_a_time = turn.blocking_lock();
        let cancelled = queue::cancel_from_client(&self.ledger.store(), id, message)
            .map_err(|err| err.to_string())?;
        let Some(sent) = cancelled else {
            return Ok(false);
        };
        if let Some(session) = self.sessions.get(id)
            && let Some(launch) = session.launch_folder()
        {
            pictures::remove_sent(launch, &sent);
        }
        self.children.news.message_settled();
        // The one behind it may be the next to go.
        self.children.news.queue_moment();
        Ok(true)
    }

    /// Gives message `message`, a client's to session `session`, to its agent
    /// during the turn it waits for, whatever waits before it. One whose turn
    /// has ended goes the ordinary way. Whether it was typed.
    ///
    /// # Errors
    ///
    /// A sentence when the queue cannot be read.
    pub(crate) async fn send_now_from_client(
        self: &Arc<Self>,
        session: u64,
        message: u64,
    ) -> Result<bool, String> {
        let (Some(id), Ok(message)) = (session_id(session), i64::try_from(message)) else {
            return Ok(false);
        };
        let turn = self.children.typing_lock(id);
        let _one_at_a_time = turn.lock().await;
        let hosted = Arc::clone(self);
        let waits = off_runtime(move || {
            queue::from_clients(&hosted.ledger.store(), id)
                .map(|listed| {
                    listed
                        .iter()
                        .any(|sent| sent.id == message && sent.outcome == Outcome::Waiting)
                })
                .map_err(|err| err.to_string())
        })
        .await?;
        if !waits {
            return Ok(false);
        }
        let delivery = self.give_now_locked(id, message, None).await;
        Ok(delivery.delivered.contains(&message))
    }

    /// The texts clients queued for session `session`, oldest first: every
    /// one that waits and the latest of the others.
    ///
    /// # Errors
    ///
    /// A sentence when the queue cannot be read.
    pub(crate) fn client_messages(&self, session: u64) -> Result<Vec<ClientMessage>, String> {
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let listed = {
            let store = self.ledger.store();
            queue::from_clients(&store, id).map_err(|err| err.to_string())?
        };
        let waits = listed
            .iter()
            .any(|message| message.outcome == Outcome::Waiting);
        let (held, now) = waits
            .then(|| self.standing_now(id))
            .flatten()
            .unwrap_or_default();
        Ok(listed
            .into_iter()
            .map(|message| {
                let now = now.contains(&message.id);
                told(message, held, now)
            })
            .collect())
    }

    /// The messages queued, typed, dropped or taken back, from now on.
    pub(crate) fn messages_settled(&self) -> watch::Receiver<u64> {
        self.children.news.messages_settled()
    }

    /// Why the first message that waits for session `id` cannot be typed now,
    /// if it cannot: those behind it wait for that too. And those that could
    /// be given during the turn.
    fn standing_now(&self, id: SessionId) -> Option<(Option<Hold>, HashSet<i64>)> {
        let waiting = queue::waiting(&self.ledger.store(), id).ok()?;
        let first = waiting.first()?;
        let recipient = self.recipient_of(id)?;
        let moment = self.moment_of(id, &recipient, first.typed_until);
        let held = queue::hold(&moment, first.interrupt);
        let now = waiting
            .iter()
            .filter(|message| self.now_keys(id, &recipient, message).is_some())
            .map(|message| message.id)
            .collect();
        Some((held, now))
    }
}

/// Queues a client's `text` with `pictures` for session `id`, where it is not
/// too long and there is room for it.
fn push(
    store: &Store,
    id: SessionId,
    text: &str,
    pictures: &[Sent],
    once: Option<&str>,
) -> Result<i64, String> {
    if text.len() > TEXT_BYTES {
        return Err(format!(
            "The message is too long. The most is {} KB.",
            TEXT_BYTES / 1024
        ));
    }
    let (waiting, waiting_pictures) =
        queue::waiting_from_clients(store, id).map_err(|err| err.to_string())?;
    if usize::try_from(waiting).unwrap_or(usize::MAX) > WAITING_BYTES - text.len() {
        return Err(
            "Too many messages are waiting for this session. Remove one, or wait until some are sent."
                .to_owned(),
        );
    }
    if !pictures.is_empty() && waiting_pictures + pictures.len() as i64 > WAITING_PICTURES {
        return Err(format!(
            "Too many pictures are waiting for this session. The most is {WAITING_PICTURES}."
        ));
    }
    queue::push_from_client(store, id, text, pictures, once).map_err(|err| err.to_string())
}

/// Refuses, with a sentence, pictures for a session that takes a turn as
/// `input` says.
fn takes_pictures(input: Option<&AgentInput>) -> Result<(), String> {
    match input {
        None => Err(NOT_AN_AGENT.to_owned()),
        Some(input) if input.pictures.is_none() => Err(TAKES_NO_PICTURES.to_owned()),
        Some(_) => Ok(()),
    }
}

/// Refuses, with a sentence, a stop of a session that runs a `command` or
/// whose `input` has no key that stops a turn.
fn can_be_stopped(command: bool, input: Option<&AgentInput>) -> Result<(), String> {
    match input {
        _ if command => Err("This session runs a command, so it has no turn to stop.".to_owned()),
        None => Err("This session is not an agent, so it has no turn to stop.".to_owned()),
        Some(input) if input.stop.is_none() => Err(NO_STOP_KEY.to_owned()),
        Some(_) => Ok(()),
    }
}

pub(super) fn unknown(session: u64) -> String {
    format!("This host does not know session {session}.")
}

/// `message` as its client is told it, in a session that holds its messages
/// for `held`, and could be given this one during its turn where `now`. One
/// that waits though the session could take a turn is behind another, or being
/// typed.
fn told(message: FromClient, held: Option<Hold>, now: bool) -> ClientMessage {
    let state = match message.outcome {
        Outcome::Waiting => ClientMessageState::Queued,
        Outcome::Delivered => ClientMessageState::Sent,
        Outcome::Cancelled => ClientMessageState::Cancelled,
        Outcome::Dropped | Outcome::BrokenOff => ClientMessageState::Dropped,
    };
    ClientMessage {
        id: message.id.try_into().unwrap_or_default(),
        text: message.text,
        at: parse_instant(&message.at).unwrap_or_default(),
        state,
        waits_for: (state == ClientMessageState::Queued).then_some(match held {
            Some(Hold::Person) => MessageWait::PersonTyped,
            Some(Hold::Prompt) => MessageWait::Prompt,
            Some(Hold::NotStarted) => MessageWait::NotStarted,
            Some(Hold::Working) | None => MessageWait::Working,
        }),
        pictures: message
            .pictures
            .into_iter()
            .map(|picture| picture.id)
            .collect(),
        unsure: message.outcome == Outcome::BrokenOff,
        can_send_now: now && state == ClientMessageState::Queued,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::PictureInput;
    use crate::session::ClientId;
    use crate::testkit::{OtherAgent, TestDirs};
    use floti_protocol::channels::host::HostStopReason;
    use floti_protocol::channels::sessions::StartSessionRequest;

    #[test]
    fn a_message_sent_once_the_end_has_begun_is_refused_and_one_that_waits_is_dropped() {
        let dirs = TestDirs::new();
        let store = Arc::new(std::sync::Mutex::new(Store::open(&dirs.data).unwrap()));
        let agent = OtherAgent::new(&dirs);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _inside = runtime.enter();
        let hosted = Hosted::new(
            store,
            dirs.data.clone(),
            vec![Arc::new(agent.backend_without_tools())],
            std::env::vars_os().collect(),
            None,
        );
        let hosted = Arc::new(hosted.unwrap());
        let request = StartSessionRequest {
            cwd: dirs.folder("work").display().to_string(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        };
        let started = hosted.start(ClientId(1), request).unwrap();
        let number = started.session.id;
        let id = session_id(number).unwrap();
        let session = hosted.sessions.get(id).unwrap();
        let waits =
            queue::push_from_client(&hosted.ledger.store(), id, "go on", &[], None).unwrap();

        // As long as an agent takes to stop its turn, its program runs on.
        session.begin_ending();
        let refused = hosted.enqueue_from_client(number, "too late", &[], None);
        assert_eq!(refused.unwrap_err(), "The session has ended.");
        let delivery = runtime.block_on(hosted.deliver_to(id, None));
        assert_eq!(delivery.delivered, [0_i64; 0]);
        let listed = hosted.client_messages(number).unwrap();
        let listed: Vec<_> = listed.iter().map(|one| (one.id, one.state)).collect();
        let waits = u64::try_from(waits).unwrap();
        assert_eq!(listed, [(waits, ClientMessageState::Dropped)]);
        assert!(session.exit().is_none(), "its program runs still");
        hosted.stop(HostStopReason::Stop);
    }

    #[test]
    fn a_text_too_long_or_past_what_may_wait_for_a_session_is_refused() {
        let dirs = TestDirs::new();
        let store = Store::open(&dirs.data).unwrap();
        let id = SessionId(5);
        // Two bytes a character: bytes are what a frame holds.
        let longest = "é".repeat(TEXT_BYTES / 2);
        let refused = push(&store, id, &format!("{longest}x"), &[], None).unwrap_err();
        assert!(refused.contains("too long"), "{refused}");
        let queued: Vec<i64> = (0..WAITING_BYTES / TEXT_BYTES)
            .map(|_| push(&store, id, &longest, &[], None).unwrap())
            .collect();
        let refused = push(&store, id, "x", &[], None).unwrap_err();
        assert!(refused.contains("Too many messages"), "{refused}");
        push(&store, SessionId(6), "x", &[], None).expect("another session has its own room");
        queue::delivered(&store, queued[0]).unwrap();
        push(&store, id, "x", &[], None).expect("one sent makes room");
    }

    #[test]
    fn pictures_past_what_may_wait_for_a_session_are_refused() {
        let dirs = TestDirs::new();
        let store = Store::open(&dirs.data).unwrap();
        let id = SessionId(5);
        let ten: Vec<Sent> = (0..10)
            .map(|n| Sent {
                id: n.to_string(),
                file: format!("{n}.png"),
            })
            .collect();
        for _ in 0..WAITING_PICTURES / 10 {
            push(&store, id, "", &ten, None).unwrap();
        }
        let refused = push(&store, id, "one more", &ten[..1], None).unwrap_err();
        assert!(refused.contains("Too many pictures"), "{refused}");
        push(&store, id, "words alone", &[], None).expect("a text has room");
    }

    #[test]
    fn only_an_agent_known_to_take_pictures_is_sent_any() {
        let words = AgentInput::from_words(Some("enter"), None).unwrap();
        let takes = words
            .clone()
            .map(|input| input.taking_pictures(PictureInput::Mentioned));
        assert_eq!(takes_pictures(takes.as_ref()), Ok(()));
        for input in [None, words] {
            assert!(takes_pictures(input.as_ref()).is_err());
        }
    }

    #[test]
    fn only_an_agent_with_a_stop_key_can_be_stopped() {
        let keys = |stop| AgentInput::from_words(Some("enter"), stop).unwrap();
        assert_eq!(can_be_stopped(false, keys(Some("escape")).as_ref()), Ok(()));
        for (command, input, why) in [
            (true, keys(Some("ctrl-c")), "runs a command"),
            (false, None, "not an agent"),
            (false, keys(None), "no key that stops a turn"),
        ] {
            let refused = can_be_stopped(command, input.as_ref()).unwrap_err();
            assert!(refused.contains(why), "{refused}");
        }
    }

    #[test]
    fn a_message_says_where_it_stands_and_why_it_waits_only_while_it_does() {
        let message = |outcome, held| {
            let told = told(
                FromClient {
                    id: 7,
                    text: "go on".to_owned(),
                    at: "2026-10-09T08:53:20.000Z".to_owned(),
                    outcome,
                    pictures: vec![pictures::Sent {
                        id: "one".to_owned(),
                        file: "a1.png".to_owned(),
                    }],
                },
                held,
                true,
            );
            assert_eq!(told.can_send_now, outcome == Outcome::Waiting);
            assert_eq!((told.id, told.at), (7, 1_791_536_000_000));
            assert_eq!(told.pictures, ["one"]);
            assert_eq!(told.unsure, outcome == Outcome::BrokenOff);
            (told.state, told.waits_for)
        };
        use ClientMessageState::{Cancelled, Dropped, Queued, Sent};
        for (held, wait) in [
            (Some(Hold::Person), MessageWait::PersonTyped),
            (Some(Hold::Prompt), MessageWait::Prompt),
            (Some(Hold::NotStarted), MessageWait::NotStarted),
            (Some(Hold::Working), MessageWait::Working),
            (None, MessageWait::Working),
        ] {
            assert_eq!(message(Outcome::Waiting, held), (Queued, Some(wait)));
        }
        for (outcome, state) in [
            (Outcome::Delivered, Sent),
            (Outcome::Cancelled, Cancelled),
            (Outcome::Dropped, Dropped),
            (Outcome::BrokenOff, Dropped),
        ] {
            assert_eq!(message(outcome, Some(Hold::Prompt)), (state, None));
        }
    }
}
