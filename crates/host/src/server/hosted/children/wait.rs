//! Waiting on news: what `agents_wait`, `floti agent wait` and a start with
//! `wait` do once they know whether their call holds.
//!
//! **A wait answers from the inbox.** *Any* answers with the unseen news at
//! once when there is some, else holds for the next event. *All* holds until
//! none of the children it names (all of the caller's when it names none) is
//! working, then answers with their unseen news; a child with a message
//! waiting in its queue, or with the turn a message gave it not yet seen to
//! end, is still working. *After delivery*, which a send whose text was
//! queued waits with, holds until news follows a delivered message (or the
//! child ends), and answers with all of it. A name that is not one of the
//! caller's children is not found, before anything waits.
//!
//! **A call that does not hold answers at once** with what is unseen and who
//! is still working, and says nothing is new when nothing is. Which calls hold
//! is the caller's backend's (`Hosted::waits_hold`), not this module's.
//!
//! **A held wait either holds up the caller's turn or runs in the background**
//! ([`Holding`]). One that holds up the turn (a held tool call that is not a
//! task, `floti agent wait` without `--background`) ends early, with what is
//! unseen, when a person types into the caller's terminal, so a person is
//! never queued behind it. Where the agent keeps the call open to its end
//! ([`crate::agent::ToolSupport::keeps_long_calls`]) it ends too while a
//! message waits in the caller's own queue, which only the turn's end
//! delivers. One in the background (an MCP task,
//! `floti agent wait --background`) blocks nothing, since the agent takes a
//! person's message as a turn of its own meanwhile, so the caller's terminal
//! does not end it: a person can talk to the caller while it waits on its
//! children as if they had not typed. Either ends when the caller ends. None
//! ends on a timer: the stream the listener answers a held call with says it
//! is still there.
//!
//! **Nothing is lost.** News is read, not taken: the answer carries the ids of
//! what it holds, and [`Waited::confirm`] marks them heard once the answer has
//! reached its caller in full. A wait dropped before that, because it was
//! cancelled or its connection went or the host restarted, leaves it unseen.
//!
//! **A wait can be an MCP task** (`Hosted::waits_as_task`): where the caller's
//! backend declares MCP tasks and the call carries the tasks extension, the
//! listener answers it at once with a working task and runs the wait inside
//! it. Inside a task the wait always holds, whatever the backend says about
//! moving long calls to the background, since the task is the background and
//! nothing keeps a connection open for it. It ends as a wait in the
//! background ends: the child's next news, every child it is about idle, or
//! the caller ending, and never because a person typed into the caller. The
//! task then completes with the same answer a held wait gives, and the news counts
//! as heard (`Waited::confirm`, through the call's delivery) once that result
//! has been fetched in full. A task cancelled, dropped with its session or
//! cut off by a host restart leaves the news unseen.

use std::sync::Arc;

use tokio::sync::watch;

use super::inbox::{self, EventKind, News};
use super::{off_runtime, queue, rows, send};
use crate::server::hosted::Hosted;
use crate::session::SessionId;

/// What a wait waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaitFor {
    /// News from any child.
    Any,
    /// Every child it names to stop working.
    All,
    /// News from any child that follows a delivered message: what a child
    /// did with a message that waited in its queue. A child that ended is
    /// news too, since what waited for it was never delivered.
    AfterDelivery,
}

/// What a wait was asked.
#[derive(Debug, Clone)]
pub(crate) struct WaitRequest {
    pub wait_for: WaitFor,
    /// The children it is about, as the caller names them; none for all of
    /// the caller's.
    pub children: Vec<String>,
    /// The queued message it waits to see delivered, if it waits for one.
    pub message: Option<i64>,
    /// Whether it may stay unanswered until something happens, and what it
    /// holds up while it does.
    pub holding: Holding,
}

/// Whether a wait holds, and what waits on it while it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holding {
    /// It answers at once.
    No,
    /// It holds, and the caller's turn waits on it: a person's key in the
    /// caller's terminal ends it at once, so they are never queued behind it.
    BlockingTurn,
    /// It holds in the background (an MCP task, or a background command the
    /// caller is woken by when it finishes), and the caller takes a person's
    /// message as a turn of its own meanwhile: the caller's terminal does not
    /// end it.
    InBackground,
}

/// Why a wait answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaitEnd {
    /// There was news to give.
    News,
    /// Every child it was about had stopped working.
    Idle,
    /// The message it waited to see delivered was taken back.
    TakenBack,
    /// There was nothing new and the call does not hold.
    NothingNew,
    /// A person typed into the caller's terminal while the wait held up its
    /// turn.
    Typed,
    /// A message waits in the caller's queue for the turn the wait held up.
    MessageWaits,
    /// The caller ended.
    CallerEnded,
}

/// What a wait answers.
pub(crate) struct Waited {
    pub news: Vec<News>,
    /// The children it was about that are still working.
    pub working: Vec<String>,
    pub end: WaitEnd,
}

impl Waited {
    /// Marks this answer's news heard. Run when the answer has reached its
    /// caller, and not before.
    ///
    /// The marker is kept by the answer, which the listener's task table holds
    /// until the answer is fetched, and the host owns that table: holding the
    /// host strongly would make the host keep itself alive, and the session
    /// keeper's connection with it. A host that has gone marks nothing, and
    /// the news is heard by the next wait.
    pub fn confirm(&self, hosted: &Arc<Hosted>) -> Box<dyn FnOnce() + Send + Sync> {
        let hosted = Arc::downgrade(hosted);
        let ids: Vec<i64> = self.news.iter().map(|news| news.id).collect();
        Box::new(move || {
            if ids.is_empty() {
                return;
            }
            let Some(hosted) = hosted.upgrade() else {
                return;
            };
            if let Err(err) = inbox::mark_seen(&hosted.ledger.store(), &ids) {
                log_line!("floti host: {err}");
            }
        })
    }
}

/// What the inbox and the children said at one look.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub news: Vec<News>,
    pub working: Vec<String>,
    pub caller_runs: bool,
    /// The message the wait is for was taken back.
    pub taken_back: bool,
    /// A message waits in the caller's own queue.
    pub message_waits: bool,
}

/// Whether a wait for `wait_for` has what it waits for in `snapshot`.
pub(super) fn ready(wait_for: WaitFor, snapshot: &Snapshot) -> bool {
    match wait_for {
        WaitFor::Any => !snapshot.news.is_empty(),
        WaitFor::All => snapshot.working.is_empty(),
        WaitFor::AfterDelivery => {
            let delivered = snapshot
                .news
                .iter()
                .position(|news| news.event == EventKind::Delivered);
            snapshot.news.iter().enumerate().any(|(at, news)| {
                news.event == EventKind::Ended
                    || delivered.is_some_and(|delivered| {
                        at > delivered && news.event != EventKind::Delivered
                    })
            })
        }
    }
}

impl Hosted {
    /// Waits for news for `parent` as `request` says.
    ///
    /// # Errors
    ///
    /// A sentence when `parent` has ended or names a child that is not its
    /// own.
    pub(crate) async fn wait_for_news(
        self: &Arc<Self>,
        parent: SessionId,
        request: WaitRequest,
    ) -> Result<Waited, String> {
        // Typing that already happened does not end this wait. The session is
        // not kept: its keys' watch closing is the caller ending.
        let mut typed = self
            .sessions
            .get(parent)
            .ok_or_else(|| "Your session has ended, so there is nothing to wait for.".to_owned())?
            .typing();
        typed.borrow_and_update();
        let mut changes = self.children.news.changes();
        let mut messages = self.children.news.messages_settled();
        // An agent that moves the call to the background may be at rest by now,
        // and take the message meanwhile.
        let gives_way = request.holding == Holding::BlockingTurn && self.keeps_long_calls(parent);
        let asked = {
            let hosted = Arc::clone(self);
            let asked = request.children.clone();
            off_runtime(move || hosted.resolve_children(parent, &asked)).await?
        };
        let message = request.message;
        loop {
            changes.borrow_and_update();
            messages.borrow_and_update();
            let snapshot = {
                let hosted = Arc::clone(self);
                let asked = asked.clone();
                off_runtime(move || hosted.snapshot(parent, &asked, message)).await?
            };
            let ended = if !snapshot.caller_runs {
                Some(WaitEnd::CallerEnded)
            } else if ready(request.wait_for, &snapshot) {
                Some(if snapshot.news.is_empty() {
                    WaitEnd::Idle
                } else {
                    WaitEnd::News
                })
            } else if snapshot.taken_back {
                Some(WaitEnd::TakenBack)
            } else if request.holding == Holding::No {
                Some(WaitEnd::NothingNew)
            } else if gives_way && snapshot.message_waits {
                Some(WaitEnd::MessageWaits)
            } else {
                None
            };
            if let Some(end) = ended {
                return Ok(Waited {
                    news: snapshot.news,
                    working: snapshot.working,
                    end,
                });
            }
            tokio::select! {
                moved = changes.changed() => {
                    if moved.is_err() {
                        return Err("The host is stopping.".to_owned());
                    }
                }
                moved = messages.changed(), if gives_way => {
                    if moved.is_err() {
                        return Err("The host is stopping.".to_owned());
                    }
                }
                end = from_the_callers_terminal(&mut typed, request.holding) => {
                    let hosted = Arc::clone(self);
                    let asked = asked.clone();
                    let latest =
                        off_runtime(move || hosted.snapshot(parent, &asked, message)).await?;
                    return Ok(Waited { news: latest.news, working: latest.working, end });
                }
            }
        }
    }

    /// The children a wait is about: the newest row of each asked name, or none
    /// for all of them. A row and not its name, which the caller may change
    /// while it waits.
    fn resolve_children(
        &self,
        parent: SessionId,
        asked: &[String],
    ) -> Result<Vec<SessionId>, String> {
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let store = self.ledger.store();
        let facts = rows::parent_facts(&store, parent).map_err(|err| err.to_string())?;
        let children = rows::children_of(&store, parent, facts.conversation_id.as_deref())
            .map_err(|err| err.to_string())?;
        let mut resolved = Vec::new();
        for name in asked {
            match children
                .iter()
                .rev()
                .find(|child| child.name.eq_ignore_ascii_case(name.trim()))
            {
                Some(child) => resolved.push(child.id),
                None => {
                    let known: Vec<&str> =
                        children.iter().map(|child| child.name.as_str()).collect();
                    return Err(if known.is_empty() {
                        format!("{name} is not one of your agents: you have started none.")
                    } else {
                        format!(
                            "{name} is not one of your agents. Yours are: {}.",
                            known.join(", ")
                        )
                    });
                }
            }
        }
        Ok(resolved)
    }

    /// What the inbox and the children say now, about the children `asked` or,
    /// with none, about all of `parent`'s, and whether `message` was taken
    /// back.
    fn snapshot(
        &self,
        parent: SessionId,
        asked: &[SessionId],
        message: Option<i64>,
    ) -> Result<Snapshot, String> {
        let store = self.ledger.store();
        let facts = rows::parent_facts(&store, parent).map_err(|err| err.to_string())?;
        let conversation = facts.conversation_id.as_deref();
        let children =
            rows::children_of(&store, parent, conversation).map_err(|err| err.to_string())?;
        // By the names they have now, which a child resumed keeps on a row of
        // its own.
        let names: Vec<&str> = children
            .iter()
            .filter(|child| asked.contains(&child.id))
            .map(|child| child.name.as_str())
            .collect();
        let in_scope =
            |name: &str| asked.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case(name));
        let news = inbox::unseen(&store, parent, conversation)
            .map_err(|err| err.to_string())?
            .into_iter()
            .filter(|news| in_scope(&news.child))
            .collect();
        let taken_back = match message {
            Some(message) => {
                queue::outcome(&store, message).map_err(|err| err.to_string())?
                    == Some(queue::Outcome::Cancelled)
            }
            None => false,
        };
        let queued = queue::children_waiting(&store).map_err(|err| err.to_string())?;
        drop(store);
        let working = children
            .iter()
            .filter(|child| in_scope(&child.name))
            .filter_map(|child| {
                let session = self.sessions.get(child.id).filter(|_| child.running)?;
                send::still_working(
                    self.children.news.activity_of(child.id),
                    queued.contains(&child.id),
                    session.given_a_turn(),
                )
                .then(|| child.name.clone())
            })
            .collect();
        Ok(Snapshot {
            news,
            working,
            caller_runs: self.sessions.get(parent).is_some(),
            taken_back,
            message_waits: queued.contains(&parent),
        })
    }

    /// Whether a wait by session `caller` holds: it can wait in the background
    /// ([`Self::waits_in_background`]), or for the agent's own tool call its
    /// backend declares that it keeps a long one open, its turn waiting on it.
    /// Any other backend's wait answers at once.
    pub(crate) fn waits_hold(&self, caller: SessionId, from_shell: bool) -> bool {
        self.waits_in_background(caller, from_shell)
            || (!from_shell && self.keeps_long_calls(caller))
    }

    /// Whether session `caller`'s backend declares that it keeps a long tool
    /// call open, its turn waiting on it.
    fn keeps_long_calls(&self, caller: SessionId) -> bool {
        self.tool_support_of(caller)
            .is_some_and(|support| support.keeps_long_calls)
    }

    /// Whether session `caller` can wait in the background: its backend
    /// declares that a held tool call is moved there (for the agent's own tool
    /// call) or that a finished background command wakes it (for a command in
    /// its shell).
    pub(crate) fn waits_in_background(&self, caller: SessionId, from_shell: bool) -> bool {
        self.tool_support_of(caller).is_some_and(|support| {
            if from_shell {
                support.background_command_wakes
            } else {
                support.backgrounds_long_calls
            }
        })
    }

    /// Whether a wait by session `caller` is answered as an MCP task when the
    /// call asks for one: the caller's backend declares MCP tasks, and the
    /// call is the agent's own tool call, not a command in its shell (which
    /// reads one reply and has no tasks to poll). A backend that declares none
    /// is answered as `waits_hold` says, never as a task.
    pub(crate) fn waits_as_task(&self, caller: SessionId, from_shell: bool) -> bool {
        !from_shell
            && self
                .tool_support_of(caller)
                .is_some_and(|support| support.mcp_tasks)
    }

    /// What the backend session `caller` runs declares of its tool calls, or
    /// none when its row or its backend is not known.
    fn tool_support_of(&self, caller: SessionId) -> Option<crate::agent::ToolSupport> {
        let backend = {
            let store = self.ledger.store();
            records_backend(&store, caller)
        };
        backend
            .and_then(|id| self.find_backend(&id))
            .map(|backend| backend.tool_support())
    }
}

/// What ends a held wait from the caller's terminal, once it does: a
/// person's key, for a wait that holds up the caller's turn, and the terminal
/// going with its session, for any wait. A key does not end a wait in the
/// background, which goes on watching for the terminal to go. A key it ended
/// on has been seen, so the next look waits for a later one.
async fn from_the_callers_terminal(typed: &mut watch::Receiver<u64>, holding: Holding) -> WaitEnd {
    loop {
        match typed.changed().await {
            Ok(()) if holding == Holding::InBackground => {}
            Ok(()) => return WaitEnd::Typed,
            Err(_) => return WaitEnd::CallerEnded,
        }
    }
}

/// The backend session `id`'s row says it runs.
fn records_backend(
    store: &crate::store::Store,
    id: SessionId,
) -> Option<floti_protocol::BackendId> {
    crate::server::records::read_record(store, id)
        .ok()
        .map(|record| record.backend)
}

#[cfg(test)]
mod tests {
    use std::pin::{Pin, pin};
    use std::task::{Context, Poll, Waker};

    use super::super::inbox::Facts;
    use super::*;

    /// What `ends` has come to at one look, with nothing run in between: a
    /// key sent on the watch before the look is there to be seen.
    fn look(ends: Pin<&mut impl Future<Output = WaitEnd>>) -> Poll<WaitEnd> {
        ends.poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn a_wait_in_the_background_goes_on_through_a_persons_keys_and_ends_when_the_callers_terminal_goes()
     {
        let (keys, mut typed) = watch::channel(0_u64);
        let mut ends = pin!(from_the_callers_terminal(&mut typed, Holding::InBackground));
        assert_eq!(look(ends.as_mut()), Poll::Pending);
        for _ in 0..3 {
            keys.send_modify(|typed| *typed += 1);
            assert_eq!(look(ends.as_mut()), Poll::Pending, "a key ended it");
        }
        drop(keys);
        assert_eq!(look(ends.as_mut()), Poll::Ready(WaitEnd::CallerEnded));
    }

    #[test]
    fn a_wait_that_holds_up_the_callers_turn_ends_at_its_first_key_and_when_the_terminal_goes() {
        let (keys, mut typed) = watch::channel(0_u64);
        {
            let mut ends = pin!(from_the_callers_terminal(&mut typed, Holding::BlockingTurn));
            assert_eq!(look(ends.as_mut()), Poll::Pending);
            keys.send_modify(|typed| *typed += 1);
            assert_eq!(look(ends.as_mut()), Poll::Ready(WaitEnd::Typed));
        }
        // The key it ended on was seen: the next look waits for another.
        let mut ends = pin!(from_the_callers_terminal(&mut typed, Holding::BlockingTurn));
        assert_eq!(look(ends.as_mut()), Poll::Pending);
        drop(keys);
        assert_eq!(look(ends.as_mut()), Poll::Ready(WaitEnd::CallerEnded));
    }

    fn news(child: &str) -> News {
        event(child, EventKind::TurnEnded)
    }

    fn event(child: &str, event: EventKind) -> News {
        News {
            id: 1,
            child: child.to_owned(),
            event,
            facts: Facts::default(),
            at: String::new(),
        }
    }

    #[test]
    fn a_wait_after_delivery_is_ready_only_with_news_after_a_delivered_message_or_an_end() {
        let mut snapshot = Snapshot {
            caller_runs: true,
            ..Snapshot::default()
        };
        // The turn before the message ended: that is not what it did with it.
        snapshot.news.push(news("a"));
        assert!(!ready(WaitFor::AfterDelivery, &snapshot));
        snapshot.news.push(event("a", EventKind::Delivered));
        assert!(!ready(WaitFor::AfterDelivery, &snapshot));
        snapshot.news.push(event("a", EventKind::Report));
        assert!(ready(WaitFor::AfterDelivery, &snapshot));
        // A child that ends never takes it.
        let ended = Snapshot {
            news: vec![event("a", EventKind::Ended)],
            caller_runs: true,
            ..Snapshot::default()
        };
        assert!(ready(WaitFor::AfterDelivery, &ended));
    }

    #[test]
    fn a_wait_for_any_is_ready_with_news_and_not_without() {
        let mut snapshot = Snapshot {
            working: vec!["a".into()],
            caller_runs: true,
            ..Snapshot::default()
        };
        assert!(!ready(WaitFor::Any, &snapshot));
        snapshot.news.push(news("a"));
        assert!(ready(WaitFor::Any, &snapshot));
    }

    #[test]
    fn a_wait_for_all_is_ready_only_when_none_of_them_is_working_whatever_the_news() {
        let mut snapshot = Snapshot {
            news: vec![news("a")],
            working: vec!["b".into()],
            caller_runs: true,
            ..Snapshot::default()
        };
        assert!(!ready(WaitFor::All, &snapshot));
        snapshot.working.clear();
        assert!(ready(WaitFor::All, &snapshot));
    }
}
