//! Peer messages: what `sessions_send` and `floti session send` do. A session
//! sends another live session on the same host a text, whoever started
//! either and whichever backend each runs, and the text arrives as the
//! recipient's next turn under one line that says who sent it.
//!
//! **The child send queue, with all its safety.** A peer's message waits in
//! the recipient's queue ([`super::queue`]) behind whatever was sent to it
//! before, and is typed by the same delivery as a parent's message
//! ([`super::send`]): only when the recipient can take a turn, never over a
//! person's typing since its last turn, never into a permission prompt or a
//! dialog, and kept across a host restart. A peer has no interrupt. It may ask
//! for its text to be given during the recipient's turn, where the agent takes
//! one then ([`Hosted::give_now_locked`]).
//!
//! **Never read as the user.** The text is typed under
//! [`peer_message`]'s line, naming the sender and its session number and
//! saying it is another agent session, not the recipient's user.
//!
//! **Reach.** Any live session the host runs that was given the
//! floti-sessions family, by the stable number `sessions_list` and
//! `session_detail` show. An ended or unknown number is refused, never
//! redirected to another session. A session's own children are reached with
//! `agents_send`, and its parent hears from it through `agents_report`, so
//! both are refused here with the tool that reaches them: nothing is typed
//! into a parent. Nothing here reads, stops or interrupts another session.
//!
//! **What the sender hears.** A send answers at once that its text was
//! delivered, or that it is queued and why. With a wait it holds until the
//! text is delivered or can never be, a person types into the sender, or its
//! patience runs out, and says which. A peer's message is news to nobody's
//! inbox: the recipient's parent did not send it.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::queue::{self, Hold, Outcome, Sender, TakeBack};
use super::{off_runtime, rows};
use crate::agent::live::peer_message;
use crate::server::hosted::{Hosted, session_id};
use crate::server::records;
use crate::server::session_tools::SESSIONS_FAMILY;
use crate::session::SessionId;
use floti_protocol::channels::common::SessionStatus;

/// What `sessions_send` was asked: the recipient's session number, the text
/// and, when the send waits for the text to be delivered, for how long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SendPeer {
    pub session: u64,
    pub text: String,
    /// Given during the recipient's turn, where its agent takes a text then.
    pub now: bool,
    pub patience: Option<Duration>,
}

/// What a peer send did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PeerSent {
    /// The recipient's session number.
    pub session: u64,
    /// The recipient's name.
    pub name: String,
    pub state: PeerState,
}

/// Where a peer's message stands when the send answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeerState {
    /// Typed into the recipient's terminal, during the turn it was in or as
    /// its next one.
    Delivered { during_turn: bool },
    /// It waits in the recipient's queue.
    Queued {
        /// The message's number, to take it back by.
        id: i64,
        /// How many messages sent to the recipient before it wait too.
        ahead: usize,
        /// Why the first of them cannot be typed now.
        why: Hold,
        /// Why a send that waited stopped waiting before it was delivered.
        cut: Option<WaitCut>,
    },
}

/// Why a send that waited answered while its message still waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaitCut {
    /// A person typed into the sender's terminal: its turn is theirs.
    PersonTyped,
    /// Its patience ran out.
    Patience(Duration),
}

/// A recipient the send may reach: its row and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Peer {
    id: SessionId,
    name: String,
}

/// What the host knows of a recipient, for [`reach`] to decide on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Facts {
    /// Its name, or `None` when the host has no row for the number.
    name: Option<String>,
    /// Its row says it runs and the host holds its terminal.
    running: bool,
    /// The child name it has when it is the sender's own child.
    senders_child: Option<String>,
    /// It is the sender's parent.
    senders_parent: bool,
    /// Its launch was given the floti-sessions family.
    has_sessions_family: bool,
    /// Its backend takes typed turns.
    takes_turns: bool,
}

/// Whether a send from `sender` reaches session `asked`, known by `facts`:
/// the recipient, or the sentence that refuses it. Nothing is redirected: a
/// number that is not a recipient is refused, naming why.
fn reach(sender: SessionId, asked: u64, facts: &Facts) -> Result<String, String> {
    let Some(name) = &facts.name else {
        return Err(format!(
            "No session {asked} is known to Floti on this host, so nothing was sent. sessions_list shows the sessions it hosts, each with its number."
        ));
    };
    if i64::try_from(asked).is_ok_and(|asked| asked == sender.0) {
        return Err(format!(
            "Session {asked} is this session, so nothing was sent."
        ));
    }
    if !facts.running {
        return Err(format!(
            "{name} (session {asked}) has ended, so it takes nothing more. Nothing was sent, to it or to any other session."
        ));
    }
    if let Some(child) = &facts.senders_child {
        return Err(format!(
            "{name} (session {asked}) is your own agent: send it a turn with agents_send, child \"{child}\". Nothing was sent."
        ));
    }
    if facts.senders_parent {
        return Err(format!(
            "{name} (session {asked}) started you: tell it what it needs to know with agents_report, which reaches it as news. Nothing is typed into a parent, and nothing was sent."
        ));
    }
    if !facts.has_sessions_family {
        return Err(format!(
            "{name} (session {asked}) was not given Floti's session tools (they are off for it), so it takes no messages from other sessions. Nothing was sent."
        ));
    }
    if !facts.takes_turns {
        return Err(format!(
            "{name} (session {asked}) takes no typed turns: it is not an agent. Nothing was sent."
        ));
    }
    Ok(name.clone())
}

impl Hosted {
    /// Queues `request.text`, under the line naming `sender`, for the session
    /// `request.session`, delivers that session's queue as far as it can be
    /// now and, with patience, waits for the text to be delivered.
    ///
    /// # Errors
    ///
    /// A sentence when the text is empty, the number is no session this
    /// host knows, the session has ended (before the send or before its text
    /// could be typed), is the sender itself, its own child or its parent,
    /// was not given the floti-sessions family, or takes no typed turns.
    pub(crate) async fn send_to_peer(
        self: &Arc<Self>,
        sender: SessionId,
        request: SendPeer,
    ) -> Result<PeerSent, String> {
        if request.text.trim().is_empty() {
            return Err("Give the text to send: text is the session's next turn.".to_owned());
        }
        let asked = request.session;
        let (peer, sender_name) = {
            let hosted = Arc::clone(self);
            off_runtime(move || hosted.peer_of(sender, asked)).await?
        };
        let text = peer_message(&sender_name, sender, &request.text);
        // Subscribed before anything is typed, so a wait misses no message
        // settled after its look.
        let mut settled = self.children.news.messages_settled();
        let recipient = peer.id;
        let (id, delivery, ahead) = {
            // Held from before the text is queued until the send knows what
            // became of it, as a parent's send is.
            let turn = self.children.typing_lock(recipient);
            let _one_at_a_time = turn.lock().await;
            let id = {
                let hosted = Arc::clone(self);
                off_runtime(move || {
                    queue::push(
                        &hosted.ledger.store(),
                        recipient,
                        Sender::Peer(sender),
                        &text,
                        false,
                    )
                    .map_err(|err| err.to_string())
                })
                .await?
            };
            self.children.news.message_settled();
            let delivery = if request.now {
                self.give_now_locked(recipient, id, Some(id)).await
            } else {
                self.deliver_locked(recipient, Some(id)).await
            };
            if !delivery.delivered.contains(&id) {
                self.not_broken_off(id, &peer.name).await?;
            }
            let ahead = self.ahead_of(recipient, id).await?;
            (id, delivery, ahead)
        };
        let sent = |state| PeerSent {
            session: asked,
            name: peer.name.clone(),
            state,
        };
        if delivery.delivered.contains(&id) {
            return Ok(sent(PeerState::Delivered {
                during_turn: delivery.during_turn,
            }));
        }
        let queued = PeerState::Queued {
            id,
            ahead,
            why: delivery.held.unwrap_or(Hold::Working),
            cut: None,
        };
        let Some(patience) = request.patience else {
            return Ok(sent(queued));
        };
        let cut = match self
            .wait_for_message(sender, id, patience, &mut settled)
            .await
        {
            Waited::Settled(Outcome::Delivered) => {
                return Ok(sent(PeerState::Delivered { during_turn: false }));
            }
            Waited::Settled(Outcome::Cancelled) => return Err(taken_back(&peer.name, asked)),
            Waited::Settled(Outcome::Dropped | Outcome::BrokenOff) => {
                return Err(format!(
                    "{} (session {asked}) ended before it could take the message, so it was never delivered.",
                    peer.name
                ));
            }
            Waited::Settled(Outcome::Waiting) => return Ok(sent(queued)),
            Waited::Cut(cut) => cut,
        };
        // Where it stands now, rather than when it was queued.
        let delivery = self.deliver_to(recipient, None).await;
        match self.outcome_of(id).await? {
            Outcome::Delivered => Ok(sent(PeerState::Delivered { during_turn: false })),
            Outcome::Cancelled => Err(taken_back(&peer.name, asked)),
            Outcome::Dropped | Outcome::BrokenOff => Err(format!(
                "{} (session {asked}) ended before it could take the message, so it was never delivered.",
                peer.name
            )),
            Outcome::Waiting => Ok(sent(PeerState::Queued {
                id,
                ahead: self.ahead_of(recipient, id).await?,
                why: delivery.held.unwrap_or(Hold::Working),
                cut: Some(cut),
            })),
        }
    }

    /// Takes back message `message`, which `sender` sent session `asked`, if it
    /// still waits: the session's name, and what came of it. Call it from a
    /// blocking thread.
    ///
    /// # Errors
    ///
    /// A sentence when the host has no such session.
    pub(crate) fn cancel_to_peer(
        &self,
        sender: SessionId,
        asked: u64,
        message: i64,
    ) -> Result<(String, TakeBack), String> {
        let unknown = || {
            format!("No session {asked} is known to Floti on this host, so nothing was taken back.")
        };
        let id = session_id(asked).ok_or_else(unknown)?;
        let name = rows::name_shown(&self.ledger.store(), id)
            .map_err(|err| err.to_string())?
            .ok_or_else(unknown)?;
        self.cancel_from_agent(id, Sender::Peer(sender), message)
            .map(|became| (name, became))
    }

    /// The recipient session number `asked` names for `sender`, and the
    /// sender's own name, or the sentence that refuses it.
    fn peer_of(&self, sender: SessionId, asked: u64) -> Result<(Peer, String), String> {
        let store = self.ledger.store();
        let sender_name = rows::name_shown(&store, sender)
            .map_err(|err| err.to_string())?
            .unwrap_or_else(|| format!("session {}", sender.0));
        let id = session_id(asked);
        let record = id.and_then(|id| records::read_record(&store, id).ok());
        let facts = match (id, record) {
            (Some(id), Some(record)) => {
                let name = rows::name_shown(&store, id)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| format!("session {asked}"));
                let running = record.status == SessionStatus::Running
                    && self
                        .sessions
                        .get(id)
                        .is_some_and(|session| session.exit().is_none());
                let senders_child = rows::link_of(&store, id)
                    .map_err(|err| err.to_string())?
                    .filter(|link| link.parent == sender)
                    .map(|link| link.name);
                let senders_parent = rows::link_of(&store, sender)
                    .map_err(|err| err.to_string())?
                    .is_some_and(|link| link.parent == id);
                let has_sessions_family = records::kept_agent_tools(&store, id)
                    .map_err(|err| err.to_string())?
                    .is_some_and(|kept| kept.families.iter().any(|f| f == SESSIONS_FAMILY));
                let takes_turns = self
                    .find_backend(&record.backend)
                    .and_then(|backend| backend.input())
                    .is_some();
                Facts {
                    name: Some(name),
                    running,
                    senders_child,
                    senders_parent,
                    has_sessions_family,
                    takes_turns,
                }
            }
            _ => Facts {
                name: None,
                running: false,
                senders_child: None,
                senders_parent: false,
                has_sessions_family: false,
                takes_turns: false,
            },
        };
        let name = reach(sender, asked, &facts)?;
        let id = id.ok_or_else(|| "A session number is a whole number.".to_owned())?;
        Ok((Peer { id, name }, sender_name))
    }

    /// How many messages sent to `recipient` before message `id` still wait.
    async fn ahead_of(self: &Arc<Self>, recipient: SessionId, id: i64) -> Result<usize, String> {
        let hosted = Arc::clone(self);
        off_runtime(move || {
            queue::waiting(&hosted.ledger.store(), recipient)
                .map(|waiting| waiting.iter().take_while(|queued| queued.id != id).count())
                .map_err(|err| err.to_string())
        })
        .await
    }

    /// Where message `id` stands.
    async fn outcome_of(self: &Arc<Self>, id: i64) -> Result<Outcome, String> {
        let hosted = Arc::clone(self);
        off_runtime(move || {
            queue::outcome(&hosted.ledger.store(), id)
                .map(|outcome| outcome.unwrap_or(Outcome::Dropped))
                .map_err(|err| err.to_string())
        })
        .await
    }

    /// Waits until message `id` is typed or dropped, a person types into
    /// `sender`, or `patience` has passed, looking again at each message
    /// settled (`settled`).
    async fn wait_for_message(
        self: &Arc<Self>,
        sender: SessionId,
        id: i64,
        patience: Duration,
        settled: &mut watch::Receiver<u64>,
    ) -> Waited {
        let deadline = Instant::now() + patience;
        let mut typing = self.sessions.get(sender).map(|session| session.typing());
        loop {
            match self.outcome_of(id).await {
                Ok(Outcome::Waiting) => {}
                Ok(outcome) => return Waited::Settled(outcome),
                Err(err) => {
                    log_line!("floti host: {err}");
                    return Waited::Settled(Outcome::Waiting);
                }
            }
            tokio::select! {
                changed = settled.changed() => {
                    if changed.is_err() {
                        return Waited::Settled(Outcome::Waiting);
                    }
                }
                () = typed(typing.as_mut()) => return Waited::Cut(WaitCut::PersonTyped),
                () = sleep_until(deadline) => return Waited::Cut(WaitCut::Patience(patience)),
            }
        }
    }
}

/// What a send that waited says of a message its sender took back meanwhile.
fn taken_back(name: &str, asked: u64) -> String {
    format!("You took the message back before {name} (session {asked}) was given it.")
}

/// How a wait for a message ended.
enum Waited {
    /// The message was typed or dropped, or the host is stopping (waiting).
    Settled(Outcome),
    /// The wait stopped while the message still waits.
    Cut(WaitCut),
}

/// Resolves once a person types into the session whose typing `typing`
/// counts; never for a session there is none for, or once it has ended.
async fn typed(typing: Option<&mut watch::Receiver<u64>>) {
    if let Some(typing) = typing
        && typing.changed().await.is_ok()
    {
        return;
    }
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    use super::*;

    const SENDER: SessionId = SessionId(3);

    fn reachable() -> Facts {
        Facts {
            name: Some("agnostic".to_owned()),
            running: true,
            senders_child: None,
            senders_parent: false,
            has_sessions_family: true,
            takes_turns: true,
        }
    }

    #[test]
    fn the_text_is_typed_under_a_line_naming_the_sender_as_another_session_not_the_user() {
        assert_eq!(
            peer_message("dev", SessionId(12), "Brief: the launcher work is merged."),
            "Message from dev (session 12), another agent session, not your user:\n\nBrief: the launcher work is merged."
        );
    }

    #[test]
    fn a_live_session_given_the_session_tools_that_takes_turns_is_reached() {
        assert_eq!(reach(SENDER, 7, &reachable()), Ok("agnostic".to_owned()));
    }

    #[test]
    fn an_unknown_or_ended_number_is_refused_and_never_redirected() {
        let unknown = Facts {
            name: None,
            ..reachable()
        };
        let refused = reach(SENDER, 7, &unknown).unwrap_err();
        assert!(refused.starts_with("No session 7 is known"), "{refused}");
        assert!(refused.contains("sessions_list"), "{refused}");

        let ended = Facts {
            running: false,
            ..reachable()
        };
        let refused = reach(SENDER, 7, &ended).unwrap_err();
        assert!(refused.contains("(session 7) has ended"), "{refused}");
        assert!(
            refused.contains("to it or to any other session"),
            "{refused}"
        );
    }

    #[test]
    fn the_senders_own_child_and_its_parent_are_refused_with_the_tool_that_reaches_them() {
        let child = Facts {
            senders_child: Some("worker".to_owned()),
            ..reachable()
        };
        let refused = reach(SENDER, 7, &child).unwrap_err();
        assert!(
            refused.contains("agents_send") && refused.contains("\"worker\""),
            "{refused}"
        );

        let parent = Facts {
            senders_parent: true,
            ..reachable()
        };
        let refused = reach(SENDER, 7, &parent).unwrap_err();
        assert!(refused.contains("agents_report"), "{refused}");
        assert!(
            refused.contains("Nothing is typed into a parent"),
            "{refused}"
        );
    }

    #[test]
    fn a_session_without_the_session_tools_or_that_takes_no_turns_is_refused() {
        let off = Facts {
            has_sessions_family: false,
            ..reachable()
        };
        let refused = reach(SENDER, 7, &off).unwrap_err();
        assert!(refused.contains("off for it"), "{refused}");

        let plain = Facts {
            takes_turns: false,
            ..reachable()
        };
        let refused = reach(SENDER, 7, &plain).unwrap_err();
        assert!(refused.contains("takes no typed turns"), "{refused}");
    }

    #[test]
    fn the_sender_itself_is_refused() {
        let refused = reach(SENDER, 3, &reachable()).unwrap_err();
        assert!(refused.contains("is this session"), "{refused}");
    }
}
