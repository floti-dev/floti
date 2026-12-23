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
//! **It is not a person's typing.** Keys in a terminal hold every queued
//! message until the turn they give ends; a queued text holds none, and it
//! gives its client no say in the terminal's size.
//!
//! **Taken back only while it waits.** A cancel takes its turn with the
//! typing of the recipient's messages, so a text is either never typed or
//! was typed whole.

use std::sync::Arc;

use floti_protocol::channels::common::SessionStatus;
use floti_protocol::channels::sessions::{ClientMessage, ClientMessageState, MessageWait};
use tokio::sync::watch;

use super::queue::{self, FromClient, Hold, Outcome, Sender};
use super::send::NO_STOP_KEY;
use crate::agent::transcript::parse_instant;
use crate::agent::{AgentBackend, AgentInput};
use crate::server::hosted::{Hosted, session_id};
use crate::server::records;
use crate::session::SessionId;
use crate::store::Store;

/// The longest text taken, in bytes.
const TEXT_BYTES: usize = 256 * 1024;

/// The most text clients may have waiting for one session, in bytes. With
/// [`TEXT_BYTES`] it keeps a session's list of messages within a frame.
const WAITING_BYTES: usize = 1024 * 1024;

/// Where a session's conversation is read.
pub(crate) struct ConversationSource {
    /// The session's backend, where this host has it.
    pub backend: Option<Arc<dyn AgentBackend>>,
    /// The conversation the session is in now, where it has one.
    pub conversation: Option<String>,
}

impl Hosted {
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
        })
    }

    /// Queues `text` as session `session`'s next turn and has its queue
    /// delivered as far as it can be. The message's id. Call it from a
    /// blocking thread of a Tokio runtime.
    ///
    /// # Errors
    ///
    /// A sentence when the text is empty or past [`TEXT_BYTES`], would take
    /// what waits past [`WAITING_BYTES`], or the session is unknown, has ended
    /// or takes no typed turns.
    pub(crate) fn enqueue_from_client(
        self: &Arc<Self>,
        session: u64,
        text: &str,
    ) -> Result<u64, String> {
        if text.trim().is_empty() {
            return Err("There is no text to send.".to_owned());
        }
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let message = {
            let store = self.ledger.store();
            if self.running_input(&store, session, id)?.is_none() {
                return Err("The session takes no messages: it is not an agent.".to_owned());
            }
            push(&store, id, text)?
        };
        self.children.news.message_settled();
        let hosted = Arc::clone(self);
        // A session that ended meanwhile has it dropped here.
        tokio::spawn(async move {
            hosted.deliver_to(id, None).await;
        });
        u64::try_from(message).map_err(|err| err.to_string())
    }

    /// Stops the turn session `session` is in, with its backend's own key.
    /// Whether there was one to stop. Call it from a blocking thread of a
    /// Tokio runtime.
    ///
    /// # Errors
    ///
    /// A sentence when the session is unknown, has ended, runs a command, or
    /// is an agent with no key that stops a turn.
    pub(crate) fn interrupt_from_client(self: &Arc<Self>, session: u64) -> Result<bool, String> {
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let input = self.running_input(&self.ledger.store(), session, id)?;
        can_be_stopped(self.ledger.runs_command(id), input.as_ref())?;
        self.stop_turn(id)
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
                .is_some_and(|session| session.exit().is_none());
        if !running {
            return Err("The session has ended, so it takes nothing more.".to_owned());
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
        if cancelled {
            self.children.news.message_settled();
            // The one behind it may be the next to go.
            self.children.news.queue_moment();
        }
        Ok(cancelled)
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
        let held = if listed
            .iter()
            .any(|message| message.outcome == Outcome::Waiting)
        {
            self.held_now(id)
        } else {
            None
        };
        Ok(listed
            .into_iter()
            .map(|message| told(message, held))
            .collect())
    }

    /// The messages queued, typed, dropped or taken back, from now on.
    pub(crate) fn messages_settled(&self) -> watch::Receiver<u64> {
        self.children.news.messages_settled()
    }

    /// Why a message for session `id` cannot be typed now, if it cannot.
    fn held_now(&self, id: SessionId) -> Option<Hold> {
        let recipient = self.recipient_of(&self.ledger.store(), id)?;
        queue::hold(&self.moment_of(id, &recipient), false)
    }
}

/// Queues a client's `text` for session `id`, where it is not too long and
/// there is room for it.
fn push(store: &Store, id: SessionId, text: &str) -> Result<i64, String> {
    if text.len() > TEXT_BYTES {
        return Err(format!(
            "The message is too long: at most {} KB is sent at once.",
            TEXT_BYTES / 1024
        ));
    }
    let waiting = queue::waiting_from_clients(store, id).map_err(|err| err.to_string())?;
    if usize::try_from(waiting).unwrap_or(usize::MAX) > WAITING_BYTES - text.len() {
        return Err(format!(
            "Too much is waiting for this session: at most {} KB of messages wait at once. \
             Take one back, or send this when some have been sent.",
            WAITING_BYTES / 1024
        ));
    }
    queue::push(store, id, Sender::Client, text, false).map_err(|err| err.to_string())
}

/// Refuses, with a sentence, a stop of a session that runs a `command` or
/// whose `input` has no key that stops a turn.
fn can_be_stopped(command: bool, input: Option<&AgentInput>) -> Result<(), String> {
    match input {
        _ if command => Err("The session runs a command, which has no turn to stop.".to_owned()),
        None => Err("The session has no turn to stop: it is not an agent.".to_owned()),
        Some(input) if input.stop.is_none() => Err(NO_STOP_KEY.to_owned()),
        Some(_) => Ok(()),
    }
}

pub(super) fn unknown(session: u64) -> String {
    format!("No session {session} is known to Floti on this host.")
}

/// `message` as its client is told it, in a session that holds its messages
/// for `held`. One that waits though the session could take a turn is behind
/// another, or being typed.
fn told(message: FromClient, held: Option<Hold>) -> ClientMessage {
    let state = match message.outcome {
        Outcome::Waiting => ClientMessageState::Queued,
        Outcome::Delivered => ClientMessageState::Sent,
        Outcome::Cancelled => ClientMessageState::Cancelled,
        Outcome::Dropped => ClientMessageState::Dropped,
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
        pictures: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn a_text_too_long_or_past_what_may_wait_for_a_session_is_refused() {
        let dirs = TestDirs::new();
        let store = Store::open(&dirs.data).unwrap();
        let id = SessionId(5);
        // Two bytes a character: bytes are what a frame holds.
        let longest = "é".repeat(TEXT_BYTES / 2);
        let refused = push(&store, id, &format!("{longest}x")).unwrap_err();
        assert!(refused.contains("too long"), "{refused}");
        let queued: Vec<i64> = (0..WAITING_BYTES / TEXT_BYTES)
            .map(|_| push(&store, id, &longest).unwrap())
            .collect();
        let refused = push(&store, id, "x").unwrap_err();
        assert!(refused.contains("Too much is waiting"), "{refused}");
        push(&store, SessionId(6), "x").expect("another session has its own room");
        queue::delivered(&store, queued[0]).unwrap();
        push(&store, id, "x").expect("one sent makes room");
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
                },
                held,
            );
            assert_eq!((told.id, told.at), (7, 1_791_536_000_000));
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
        ] {
            assert_eq!(message(outcome, Some(Hold::Prompt)), (state, None));
        }
    }
}
