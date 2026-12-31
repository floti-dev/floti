//! The queue: what a session has been sent that it has not been given yet,
//! kept in floti.db beside the inbox so it outlasts a host restart. A parent
//! sends its child a turn; any session sends another a peer message
//! ([`super::peer`]); a client queues the user's own words for one
//! ([`super::client`]). All wait in one queue, under the same gates.
//!
//! **Keyed by the recipient's row.** A host that takes its sessions back from
//! the keeper keeps their rows, so what was queued before a restart is
//! delivered after it. What waited for a session that was lost waits on, and
//! goes to the one that reopens its conversation ([`hand_over`]). A child
//! that ended and is resumed is a new row and is sent afresh.
//!
//! **In the order sent.** A message waits until every one sent to the same
//! session before it has been delivered, whoever sent it; the queue's id is
//! that order. One its sender wants given now ([`may_send_now`]) goes during
//! the turn, before those, and they keep their order.
//!
//! **When a child can take a message** is [`hold`], over what the host already
//! reads of the child ([`Moment`]): a person's keys, a dialog, its activity and
//! whether the turn a message gave it has ended. Nothing on its screen is read.

use floti_protocol::channels::sessions::SessionActivity;
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::pictures::Sent;
use crate::agent::transcript::parse_instant;
use crate::session::{SessionId, at_rest};
use crate::store::Store;
use crate::{Error, Result};

/// One message that waits for its recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Queued {
    pub id: i64,
    pub text: String,
    /// The recipient's turn in progress is stopped first.
    pub interrupt: bool,
    /// The recipient's parent sent it, and hears in its inbox that it was
    /// delivered. One from a peer or a client is news to nobody's.
    pub from_parent: bool,
    /// The pictures typed before its text.
    pub pictures: Vec<Sent>,
    /// The moment, in milliseconds since the epoch, up to which what a person
    /// typed in the terminal does not hold it. For the user's own from a
    /// client that is when they sent it: the same person typed those keys, and
    /// has moved on from them. For an agent's it is 0, and all they typed
    /// since the last turn holds it.
    pub typed_until: u64,
}

/// Who sent a message: the recipient's parent, giving its child a turn, a
/// peer, or the user from one of their clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sender {
    Parent(SessionId),
    Peer(SessionId),
    Client,
}

/// Puts `text` at the end of `child`'s queue, sent by `sender`, and the id it
/// was given.
pub(super) fn push(
    store: &Store,
    child: SessionId,
    sender: Sender,
    text: &str,
    interrupt: bool,
) -> Result<i64> {
    insert(store, child, sender, text, interrupt, None, None)
}

/// Puts a message at the end of `child`'s queue, with `pictures` and `once` as
/// their columns keep them, and the id it was given.
fn insert(
    store: &Store,
    child: SessionId,
    sender: Sender,
    text: &str,
    interrupt: bool,
    pictures: Option<String>,
    once: Option<&str>,
) -> Result<i64> {
    let (from, peer) = match sender {
        Sender::Parent(id) => (Some(id.0), false),
        Sender::Peer(id) => (Some(id.0), true),
        Sender::Client => (None, false),
    };
    store
        .connection()
        .query_row(
            "INSERT INTO agent_messages (child_session_id, parent_session_id, text, interrupt, peer, \
             pictures, once) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
            params![child.0, from, text, interrupt, peer, pictures, once],
            |row| row.get(0),
        )
        .map_err(sql("queue a message for an agent"))
}

/// Puts a client's `text` with `pictures` at the end of `child`'s queue, under
/// `once` where it has one, and the id it was given.
pub(super) fn push_from_client(
    store: &Store,
    child: SessionId,
    text: &str,
    pictures: &[Sent],
    once: Option<&str>,
) -> Result<i64> {
    let pictures =
        (!pictures.is_empty()).then(|| serde_json::to_string(pictures).expect("names serialise"));
    insert(store, child, Sender::Client, text, false, pictures, once)
}

/// The message `child` was sent under `once`, wherever it stands now.
pub(super) fn sent_once(store: &Store, child: SessionId, once: &str) -> Result<Option<i64>> {
    store
        .connection()
        .query_row(
            "SELECT id FROM agent_messages WHERE child_session_id = ?1 AND once = ?2",
            params![child.0, once],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql("look for a message sent before"))
}

/// The pictures in column `at` of `row`.
fn pictures_at(row: &Row<'_>, at: usize) -> rusqlite::Result<Vec<Sent>> {
    row.get::<_, Option<String>>(at)?
        .map_or(Ok(Vec::new()), |listed| {
            serde_json::from_str(&listed).map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(at, Type::Text, err.into())
            })
        })
}

/// Where one message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// It waits for its recipient.
    Waiting,
    /// It was typed into its recipient.
    Delivered,
    /// Its recipient ended, or its terminal took no more, before it could be.
    Dropped,
    /// Its typing was broken off between two of its parts.
    BrokenOff,
    /// Its sender took it back before it was typed.
    Cancelled,
}

/// What an agent's wish to take back a message came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TakeBack {
    /// It waits no more, and is never given.
    Taken,
    /// It was not taken back: where it stands, and the session it was for
    /// when that is another than the one named.
    Stands {
        outcome: Outcome,
        elsewhere: Option<SessionId>,
    },
    /// No message of the sender's has that number.
    NotTheirs,
}

impl TakeBack {
    /// What became of message `message`, which its sender said was for `to`:
    /// the sentence of one taken back, or the one that says why not.
    pub fn said(self, message: i64, to: &str) -> Result<String, String> {
        let (outcome, elsewhere) = match self {
            Self::Taken => {
                return Ok(format!(
                    "Took back message {message}: {to} is not given it."
                ));
            }
            Self::NotTheirs => return Err(format!("Message {message} is not one you sent {to}.")),
            Self::Stands { outcome, elsewhere } => (outcome, elsewhere),
        };
        let to = elsewhere.map_or_else(|| to.to_owned(), |id| format!("session {}", id.0));
        Err(match outcome {
            Outcome::Delivered => {
                format!(
                    "Message {message} was delivered to {to} already, so it cannot be taken back."
                )
            }
            Outcome::Cancelled => {
                format!("Message {message} was taken back before: {to} is not given it.")
            }
            Outcome::Dropped => format!(
                "Message {message} will never be delivered, so there is nothing to take back: {to} ended, or could not take it, first."
            ),
            Outcome::BrokenOff => format!(
                "Message {message} was typed into {to} only in part and is not typed again, so there is nothing to take back."
            ),
            Outcome::Waiting if elsewhere.is_some() => {
                format!("Message {message} waits for {to}: take it back from there.")
            }
            Outcome::Waiting => {
                format!(
                    "Message {message} is being typed into {to} now, so it cannot be taken back."
                )
            }
        })
    }
}

/// The columns [`outcome_at`] reads an outcome from.
const OUTCOME_COLUMNS: &str = "delivered_at IS NOT NULL, dropped_at IS NOT NULL, cancelled_at IS NOT NULL, \
     broken_off_at IS NOT NULL";

/// What says that a message still waits.
const WAITS: &str = "delivered_at IS NULL AND dropped_at IS NULL AND cancelled_at IS NULL";

/// The outcome in the [`OUTCOME_COLUMNS`] of `row`, the first of them column
/// `first`.
fn outcome_at(row: &Row<'_>, first: usize) -> rusqlite::Result<Outcome> {
    Ok(if row.get(first)? {
        Outcome::Delivered
    } else if row.get(first + 3)? {
        Outcome::BrokenOff
    } else if row.get(first + 1)? {
        Outcome::Dropped
    } else if row.get(first + 2)? {
        Outcome::Cancelled
    } else {
        Outcome::Waiting
    })
}

/// Where message `id` stands; `None` for an id the queue never gave.
pub(super) fn outcome(store: &Store, id: i64) -> Result<Option<Outcome>> {
    store
        .connection()
        .query_row(
            &format!("SELECT {OUTCOME_COLUMNS} FROM agent_messages WHERE id = ?1"),
            [id],
            |row| outcome_at(row, 0),
        )
        .optional()
        .map_err(sql("read where a message stands"))
}

/// What waits for `child`, oldest first.
pub(super) fn waiting(store: &Store, child: SessionId) -> Result<Vec<Queued>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "SELECT id, text, interrupt, parent_session_id IS NOT NULL AND NOT peer, pictures, \
             CASE WHEN parent_session_id IS NULL AND NOT peer THEN at END \
             FROM agent_messages WHERE child_session_id = ?1 AND {WAITS} ORDER BY id"
        ))
        .map_err(sql("read an agent's queued messages"))?;
    select
        .query_map([child.0], |row| {
            Ok(Queued {
                id: row.get(0)?,
                text: row.get(1)?,
                interrupt: row.get(2)?,
                from_parent: row.get(3)?,
                pictures: pictures_at(row, 4)?,
                typed_until: row
                    .get::<_, Option<String>>(5)?
                    .and_then(|at| parse_instant(&at))
                    .unwrap_or_default(),
            })
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read an agent's queued messages"))
}

/// What says that a message is for a session that was lost: nothing can be
/// typed into it, and what waits for it is kept for the one that reopens it.
const FOR_A_LOST_ONE: &str = "child_session_id IN (SELECT id FROM sessions WHERE status = 'lost')";

/// Gives `session`, which has reopened `conversation`, what still waits for
/// the lost sessions that were in it, in the order it was sent. How many
/// messages there were.
pub(super) fn hand_over(store: &Store, conversation: &str, session: SessionId) -> Result<usize> {
    store
        .connection()
        .execute(
            &format!(
                "UPDATE agent_messages SET child_session_id = ?2 WHERE {WAITS} \
                 AND child_session_id IN (SELECT id FROM sessions WHERE status = 'lost' \
                 AND coalesce(last_claude_session_id, claude_session_id) = ?1)"
            ),
            params![conversation, session.0],
        )
        .map_err(sql("give a reopened session its messages"))
}

/// Every child something waits for that can still take it, in the order its
/// oldest was sent.
pub(super) fn children_waiting(store: &Store) -> Result<Vec<SessionId>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "SELECT child_session_id FROM agent_messages WHERE {WAITS} AND NOT {FOR_A_LOST_ONE} \
             GROUP BY child_session_id ORDER BY MIN(id)"
        ))
        .map_err(sql("read the agents with queued messages"))?;
    select
        .query_map([], |row| row.get(0).map(SessionId))
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the agents with queued messages"))
}

/// Message `id` has been typed into its child.
pub(super) fn delivered(store: &Store, id: i64) -> Result<()> {
    store
        .connection()
        .execute(
            "UPDATE agent_messages SET delivered_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') \
             WHERE id = ?1 AND delivered_at IS NULL",
            [id],
        )
        .map(drop)
        .map_err(sql("mark an agent's message delivered"))
}

/// Message `id` is never to be delivered: its child could not take it.
pub(super) fn dropped(store: &Store, id: i64) -> Result<()> {
    store
        .connection()
        .execute(
            &format!(
                "UPDATE agent_messages SET dropped_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') \
                 WHERE id = ?1 AND {WAITS}"
            ),
            [id],
        )
        .map(drop)
        .map_err(sql("drop an agent's message"))
}

/// Marks that the typing of message `id` is about to begin. Whether it may:
/// not where it waits no more, or began before. The mark is on the disk by
/// then, so a computer that loses power meanwhile has it too.
pub(super) fn begin_typing(store: &Store, id: i64) -> Result<bool> {
    const ACTION: &str = "mark that a message is being typed";
    let conn = store.connection();
    let synced = |level: &str| conn.pragma_update(None, "synchronous", level);
    synced("FULL").map_err(sql(ACTION))?;
    let marked = conn
        .execute(
            &format!(
                "UPDATE agent_messages SET typing_began_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') \
                 WHERE id = ?1 AND typing_began_at IS NULL AND {WAITS}"
            ),
            [id],
        )
        .map(|marked| marked > 0)
        .map_err(sql(ACTION));
    synced("NORMAL").map_err(sql(ACTION))?;
    marked
}

/// Takes back the mark [`begin_typing`] made: nothing of message `id` was
/// typed.
pub(super) fn began_nothing(store: &Store, id: i64) -> Result<()> {
    store
        .connection()
        .execute(
            "UPDATE agent_messages SET typing_began_at = NULL WHERE id = ?1",
            [id],
        )
        .map(drop)
        .map_err(sql("mark that a message was not typed"))
}

/// Breaks off every message a host that ended was typing: nobody knows how
/// much of it was. Run at the host's start, before any delivery. How many
/// there were.
pub(super) fn break_off_begun(store: &Store) -> Result<usize> {
    store
        .connection()
        .execute(
            &format!(
                "UPDATE agent_messages SET dropped_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), \
                 broken_off_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') \
                 WHERE typing_began_at IS NOT NULL AND {WAITS}"
            ),
            [],
        )
        .map_err(sql("break off the messages being typed"))
}

/// Message `id` was typed in part and is not to be typed again.
pub(super) fn broken_off(store: &Store, id: i64) -> Result<()> {
    store
        .connection()
        .execute(
            &format!(
                "UPDATE agent_messages SET dropped_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), \
                 broken_off_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1 AND {WAITS}"
            ),
            [id],
        )
        .map(drop)
        .map_err(sql("break off an agent's message"))
}

/// Everything waiting for `child` is never to be delivered: it has ended.
/// One being typed then is broken off. Of a lost child only that one goes,
/// and the rest waits for the session that reopens it. How many there were.
pub(super) fn drop_waiting(store: &Store, child: SessionId) -> Result<usize> {
    store
        .connection()
        .execute(
            &format!(
                "UPDATE agent_messages SET dropped_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), \
                 broken_off_at = CASE WHEN typing_began_at IS NOT NULL \
                 THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END \
                 WHERE child_session_id = ?1 AND {WAITS} \
                 AND (typing_began_at IS NOT NULL OR NOT {FOR_A_LOST_ONE})"
            ),
            [child.0],
        )
        .map_err(sql("drop an ended agent's messages"))
}

/// Takes back message `id`, a client's to `child`, if it still waits. The
/// pictures it had, or `None` where it waited no more.
pub(super) fn cancel_from_client(
    store: &Store,
    child: SessionId,
    id: i64,
) -> Result<Option<Vec<Sent>>> {
    store
        .connection()
        .query_row(
            &format!(
                "UPDATE agent_messages SET cancelled_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') \
                 WHERE id = ?1 AND child_session_id = ?2 AND parent_session_id IS NULL AND {WAITS} \
                 RETURNING pictures"
            ),
            [id, child.0],
            |row| pictures_at(row, 0),
        )
        .optional()
        .map_err(sql("take back a queued message"))
}

/// Takes back message `id`, which an agent sent to `child`, if it still waits
/// and is the one `sender` may take back: a parent any its child was sent as
/// its parent's, a peer only its own. Whether it did.
pub(super) fn cancel_from_agent(
    store: &Store,
    child: SessionId,
    sender: Sender,
    id: i64,
) -> Result<bool> {
    let (from, peer) = match sender {
        Sender::Parent(_) => (None, false),
        Sender::Peer(id) => (Some(id.0), true),
        Sender::Client => return Ok(false),
    };
    store
        .connection()
        .execute(
            &format!(
                "UPDATE agent_messages SET cancelled_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') \
                 WHERE id = ?1 AND child_session_id = ?2 AND peer = ?3 \
                 AND parent_session_id IS NOT NULL \
                 AND (?4 IS NULL OR parent_session_id = ?4) \
                 AND typing_began_at IS NULL AND {WAITS}"
            ),
            params![id, child.0, peer, from],
        )
        .map(|cancelled| cancelled > 0)
        .map_err(sql("take back a queued message"))
}

/// Where message `id` stands, which `sender` could not take back from
/// `child`: said only of a message that is `sender`'s own, or for a parent
/// one its child was sent as its parent's.
pub(super) fn not_taken_back(
    store: &Store,
    child: SessionId,
    sender: Sender,
    id: i64,
) -> Result<TakeBack> {
    let (from, peer) = match sender {
        Sender::Parent(from) => (from, false),
        Sender::Peer(from) => (from, true),
        Sender::Client => return Ok(TakeBack::NotTheirs),
    };
    store
        .connection()
        .query_row(
            &format!(
                "SELECT child_session_id, {OUTCOME_COLUMNS} FROM agent_messages \
                 WHERE id = ?1 AND peer = ?2 AND (parent_session_id = ?3 \
                 OR (NOT peer AND parent_session_id IS NOT NULL AND child_session_id = ?4))"
            ),
            params![id, peer, from.0, child.0],
            |row| {
                let at = SessionId(row.get(0)?);
                Ok(TakeBack::Stands {
                    outcome: outcome_at(row, 1)?,
                    elsewhere: (at != child).then_some(at),
                })
            },
        )
        .optional()
        .map(|found| found.unwrap_or(TakeBack::NotTheirs))
        .map_err(sql("read where a message stands"))
}

/// The pictures of every message sent to `child` that was not taken back.
pub(super) fn pictures_of(store: &Store, child: SessionId) -> Result<Vec<Sent>> {
    let mut select = store
        .connection()
        .prepare(
            "SELECT pictures FROM agent_messages WHERE child_session_id = ?1 \
             AND pictures IS NOT NULL AND cancelled_at IS NULL",
        )
        .map_err(sql("read the pictures sent to a session"))?;
    select
        .query_map([child.0], |row| pictures_at(row, 0))
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map(|sent| sent.concat())
        .map_err(sql("read the pictures sent to a session"))
}

/// A message a client sent, and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FromClient {
    pub id: i64,
    pub text: String,
    /// When it was queued.
    pub at: String,
    pub outcome: Outcome,
    pub pictures: Vec<Sent>,
}

/// How many of the messages that wait no more [`from_clients`] lists.
const SETTLED_LISTED: i64 = 10;

/// The messages clients sent `child`, oldest first: every one that waits, and
/// the latest [`SETTLED_LISTED`] of the others.
pub(super) fn from_clients(store: &Store, child: SessionId) -> Result<Vec<FromClient>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "SELECT id, text, at, pictures, {OUTCOME_COLUMNS} FROM agent_messages \
             WHERE child_session_id = ?1 AND parent_session_id IS NULL AND (({WAITS}) OR id IN \
             (SELECT id FROM agent_messages WHERE child_session_id = ?1 \
              AND parent_session_id IS NULL AND NOT ({WAITS}) ORDER BY id DESC LIMIT ?2)) \
             ORDER BY id"
        ))
        .map_err(sql("read the messages clients queued"))?;
    select
        .query_map([child.0, SETTLED_LISTED], |row| {
            Ok(FromClient {
                id: row.get(0)?,
                text: row.get(1)?,
                at: row.get(2)?,
                outcome: outcome_at(row, 4)?,
                pictures: pictures_at(row, 3)?,
            })
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the messages clients queued"))
}

/// How many bytes of text, and how many pictures, clients have waiting for
/// `child`.
pub(super) fn waiting_from_clients(store: &Store, child: SessionId) -> Result<(i64, i64)> {
    store
        .connection()
        .query_row(
            &format!(
                "SELECT COALESCE(SUM(LENGTH(CAST(text AS BLOB))), 0), \
                 COALESCE(SUM(json_array_length(pictures)), 0) FROM agent_messages \
                 WHERE child_session_id = ?1 AND parent_session_id IS NULL AND {WAITS}"
            ),
            [child.0],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(sql("read the messages clients queued"))
}

/// What the host knows of a child at the moment a message could be typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Moment {
    /// A person has typed into its terminal since its last turn ended, and
    /// after the message's [`Queued::typed_until`].
    pub person_typed: bool,
    /// It waits on a permission prompt or any other dialog: its backend's
    /// records say so, or its program reported `blocked`.
    pub at_a_prompt: bool,
    /// It takes a message at all: what its rules need of the agent is in place
    /// ([`crate::agent::AgentBackend::readiness`]).
    pub ready: bool,
    /// Its activity at the last pass.
    pub activity: Option<SessionActivity>,
    /// Its activity has been known at some pass since the host started: one
    /// pass that could not tell it does not make it a child yet to begin.
    pub begun: bool,
    /// Anything tells its turns: its backend keeps records of its sessions,
    /// or its program reports its status, or is starting and will. With none
    /// of these, there is no turn to wait for.
    pub signals: bool,
    /// A message was typed into it and the turn that gave it has not ended.
    pub given_a_turn: bool,
}

/// Why a message waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// A person has typed in the child's terminal since its last turn.
    Person,
    /// The child waits on a prompt only a person answers.
    Prompt,
    /// The child has not begun its first turn.
    NotStarted,
    /// The child is in a turn.
    Working,
}

impl Hold {
    /// The word a program reads.
    pub fn word(self) -> &'static str {
        match self {
            Self::Person => "person_typed",
            Self::Prompt => "prompt",
            Self::NotStarted => "not_started",
            Self::Working => "working",
        }
    }

    /// Why, as a sentence about `name` says it.
    pub fn said(self, name: &str) -> String {
        match self {
            Self::Person => format!(
                "a person has typed in {name}'s terminal since its last turn, and their keys come first"
            ),
            Self::Prompt => format!("{name} is waiting on a prompt a person must answer"),
            Self::NotStarted => format!("{name} has not begun its first turn yet"),
            Self::Working => format!("{name} is in a turn"),
        }
    }
}

/// Why a message that does (`interrupt`) or does not stop the child's turn
/// cannot be typed at `moment`, or `None` when it can.
///
/// A person's keys and a dialog hold every message, an interrupt too: nothing
/// is typed over a person or into a prompt. A child whose turns something
/// tells takes a message once it has begun and is at rest: idle, handed back
/// with a background task still running, or stopped on an error its program
/// reported, and not still in the turn the last message gave it. An interrupt does
/// not wait for the turn to end, since stopping it is what it asks. A child
/// that nothing tells the turns of takes each message as soon as no person has
/// typed. One that is not ready takes nothing, whatever it does.
pub(super) fn hold(moment: &Moment, interrupt: bool) -> Option<Hold> {
    if moment.person_typed {
        return Some(Hold::Person);
    }
    if waits_at_a_prompt(moment) {
        return Some(Hold::Prompt);
    }
    if !moment.ready {
        return Some(Hold::NotStarted);
    }
    if !moment.signals {
        return None;
    }
    if moment.activity.is_none() && !moment.begun {
        return Some(Hold::NotStarted);
    }
    if interrupt {
        return None;
    }
    if moment.given_a_turn {
        return Some(Hold::Working);
    }
    match moment.activity {
        Some(SessionActivity::Error) => None,
        Some(activity) if at_rest(activity) => None,
        _ => Some(Hold::Working),
    }
}

/// Whether a message can be given at `moment` to an agent that takes one
/// during its turn: the turn is all that holds it. The child is seen at work,
/// so it is not a turn that a message gave and nothing has shown yet, nor a
/// child whose activity is not known.
pub(super) fn may_send_now(moment: &Moment) -> bool {
    hold(moment, false) == Some(Hold::Working) && moment.activity == Some(SessionActivity::Busy)
}

/// Whether a stop key pressed at `moment` stops a turn and does nothing
/// else: the session's signals have it at work, and no prompt is open, which
/// the key would answer. One that handed back with a background task still
/// running ([`SessionActivity::Shell`]) is at its own prompt, not in a turn.
/// What a person has half typed there does not hold it: they asked for the
/// stop. An agent's is held by it ([`holds_a_stop`]).
///
/// With `refusing`, the stop is no key and refuses what a prompt asks, so an
/// open prompt is stopped too.
pub(super) fn may_stop(moment: &Moment, refusing: bool) -> bool {
    if waits_at_a_prompt(moment) {
        return refusing;
    }
    moment.activity == Some(SessionActivity::Busy)
}

/// Whether a prompt or a dialog waits on a person at `moment`.
pub(super) fn waits_at_a_prompt(moment: &Moment) -> bool {
    moment.at_a_prompt || moment.activity == Some(SessionActivity::Waiting)
}

/// What keeps an agent from stopping the child's turn at `moment` with nothing
/// said: a person's keys or a prompt, as they hold an interrupt with a text
/// ([`hold`]).
pub(super) fn holds_a_stop(moment: &Moment) -> Option<Hold> {
    hold(moment, true).filter(|hold| matches!(hold, Hold::Person | Hold::Prompt))
}

/// Whether the rest of a message typed in part may follow at `moment`: no
/// person has typed since its first part, and no prompt or dialog has opened.
/// `typed` is whether [`Session::typing`] has moved since: it outlasts a turn
/// they gave the session and saw end, which [`Moment::person_typed`] does not,
/// and never moves for the mouse or a change of focus. The message's turn has
/// not begun, so what the session does otherwise holds nothing.
///
/// [`Session::typing`]: crate::session::Session::typing
pub(super) fn may_go_on(moment: &Moment, typed: bool) -> bool {
    !typed
        && !moment.person_typed
        && !moment.at_a_prompt
        && moment.activity != Some(SessionActivity::Waiting)
}

/// Whether the submit key of a message already typed may be pressed once
/// more, at `moment`, when no turn has shown for it: the gates a message
/// itself passes, but the turn it gave, which is the one not shown. Never
/// after a person has typed (their keys come first), never at a prompt or
/// dialog (the key would answer it), and never into a session nothing tells
/// the turns of (no turn could show).
pub(super) fn may_submit_again(moment: &Moment) -> bool {
    may_go_on(moment, false) && moment.signals
}

fn sql(action: &'static str) -> impl Fn(rusqlite::Error) -> Error {
    move |err| Error::io(action, std::io::Error::other(err))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    fn store() -> (TestDirs, Store) {
        let dirs = TestDirs::new();
        let store = Store::open(&dirs.data).expect("open the store");
        (dirs, store)
    }

    const CHILD: SessionId = SessionId(5);
    const PARENT: Sender = Sender::Parent(SessionId(1));

    #[test]
    fn messages_wait_in_the_order_sent_for_their_own_child_only() {
        let (_dirs, store) = store();
        push(&store, CHILD, PARENT, "first", false).unwrap();
        push(&store, SessionId(6), PARENT, "other child", false).unwrap();
        push(&store, CHILD, PARENT, "second", true).unwrap();
        let texts: Vec<(String, bool)> = waiting(&store, CHILD)
            .unwrap()
            .into_iter()
            .map(|queued| (queued.text, queued.interrupt))
            .collect();
        assert_eq!(
            texts,
            [("first".to_owned(), false), ("second".to_owned(), true)]
        );
        assert_eq!(
            children_waiting(&store).unwrap(),
            [CHILD, SessionId(6)],
            "by the oldest message each has waiting"
        );
    }

    #[test]
    fn an_agent_takes_back_only_its_own_message_and_only_while_it_waits() {
        let (_dirs, store) = store();
        let peer = Sender::Peer(SessionId(2));
        let from_parent = push(&store, CHILD, PARENT, "from its parent", false).unwrap();
        let from_peer = push(&store, CHILD, peer, "from a peer", false).unwrap();
        let from_user = push(&store, CHILD, Sender::Client, "from the user", false).unwrap();
        let given = push(&store, CHILD, PARENT, "given", false).unwrap();
        delivered(&store, given).unwrap();
        let takes = |sender, id| cancel_from_agent(&store, CHILD, sender, id).unwrap();
        for (sender, id) in [
            (Sender::Peer(SessionId(3)), from_peer),
            (peer, from_parent),
            (peer, from_user),
            (PARENT, from_peer),
            (PARENT, from_user),
            (PARENT, given),
        ] {
            assert!(!takes(sender, id), "{sender:?} {id}");
        }
        // Another child's queue holds none of them.
        assert!(!cancel_from_agent(&store, SessionId(6), PARENT, from_parent).unwrap());
        let why = |sender, id| not_taken_back(&store, CHILD, sender, id).unwrap();
        let stands = |outcome| TakeBack::Stands {
            outcome,
            elsewhere: None,
        };
        assert_eq!(why(PARENT, given), stands(Outcome::Delivered));
        for (sender, id) in [
            (Sender::Peer(SessionId(3)), from_peer),
            (peer, from_parent),
            (PARENT, from_peer),
            (PARENT, from_user),
            (PARENT, 9_999),
        ] {
            assert_eq!(why(sender, id), TakeBack::NotTheirs, "{sender:?} {id}");
        }
        assert_eq!(
            not_taken_back(&store, SessionId(6), peer, from_peer).unwrap(),
            TakeBack::Stands {
                outcome: Outcome::Waiting,
                elsewhere: Some(CHILD)
            },
            "it waits for another session than the one named"
        );
        assert!(takes(PARENT, from_parent));
        assert!(takes(peer, from_peer));
        assert_eq!(why(peer, from_peer), stands(Outcome::Cancelled));
        let late = push(&store, SessionId(7), peer, "late", false).unwrap();
        drop_waiting(&store, SessionId(7)).unwrap();
        assert_eq!(
            not_taken_back(&store, SessionId(7), peer, late).unwrap(),
            stands(Outcome::Dropped)
        );
        assert!(!takes(peer, from_peer), "once");
        let left = waiting(&store, CHILD).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text, "from the user");
    }

    #[test]
    fn a_message_not_taken_back_says_where_it_stands() {
        let said = |outcome, elsewhere| {
            TakeBack::Stands { outcome, elsewhere }
                .said(4, "builder")
                .unwrap_err()
        };
        for (outcome, says) in [
            (Outcome::Delivered, "was delivered to builder already"),
            (Outcome::Cancelled, "was taken back before"),
            (Outcome::Dropped, "builder ended, or could not take it"),
            (Outcome::BrokenOff, "only in part"),
            (Outcome::Waiting, "is being typed into builder now"),
        ] {
            let said = said(outcome, None);
            assert!(said.contains(says), "{said}");
        }
        let moved = said(Outcome::Waiting, Some(SessionId(9)));
        assert!(moved.contains("waits for session 9"), "{moved}");
        assert!(TakeBack::Taken.said(4, "builder").is_ok());
        let not = TakeBack::NotTheirs.said(4, "builder").unwrap_err();
        assert!(not.contains("not one you sent builder"), "{not}");
    }

    #[test]
    fn a_persons_keys_and_a_prompt_hold_an_agents_stop_and_not_the_persons_own() {
        let busy = Moment {
            person_typed: false,
            at_a_prompt: false,
            ready: true,
            activity: Some(SessionActivity::Busy),
            begun: true,
            signals: true,
            given_a_turn: true,
        };
        let typed = Moment {
            person_typed: true,
            ..busy
        };
        let asked = Moment {
            at_a_prompt: true,
            ..busy
        };
        assert_eq!(holds_a_stop(&busy), None);
        assert_eq!(holds_a_stop(&typed), Some(Hold::Person));
        assert_eq!(holds_a_stop(&asked), Some(Hold::Prompt));
        assert!(may_stop(&typed, false), "the person asked for it");
    }

    #[test]
    fn a_delivered_or_dropped_message_waits_no_more_and_a_child_that_ended_has_nothing_waiting() {
        let (_dirs, store) = store();
        let first = push(&store, CHILD, PARENT, "first", false).unwrap();
        let second = push(&store, CHILD, PARENT, "second", false).unwrap();
        push(&store, CHILD, PARENT, "third", false).unwrap();
        delivered(&store, first).unwrap();
        dropped(&store, second).unwrap();
        // Delivered once is delivered; a delivered one is not dropped after.
        delivered(&store, first).unwrap();
        dropped(&store, first).unwrap();
        let left = waiting(&store, CHILD).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text, "third");
        assert_eq!(drop_waiting(&store, CHILD).unwrap(), 1);
        assert!(waiting(&store, CHILD).unwrap().is_empty());
        assert!(children_waiting(&store).unwrap().is_empty());
    }

    #[test]
    fn what_waits_for_a_lost_session_waits_on_for_the_one_that_reopens_its_conversation() {
        use crate::server::records;
        use crate::session::{NewSessionRow, SessionExit, SessionLedger as _, SessionOrigin};

        let dirs = TestDirs::new();
        let store = std::sync::Mutex::new(Store::open(&dirs.data).unwrap());
        let start = |conversation: &str| {
            store
                .started(&NewSessionRow {
                    name: conversation.to_owned(),
                    cwd: dirs.folder("work"),
                    argv: Vec::new(),
                    conversation_id: Some(conversation.to_owned()),
                    backend: floti_protocol::BackendId::claude_code(),
                    origin: SessionOrigin::default(),
                })
                .unwrap()
        };
        let (lost, other, ended) = (start("one"), start("two"), start("three"));
        let begun = {
            let store = store.lock().unwrap();
            let begun = push(&store, lost, Sender::Client, "half typed", false).unwrap();
            assert!(begin_typing(&store, begun).unwrap());
            for (to, text) in [
                (lost, "first"),
                (other, "the other's"),
                (lost, "second"),
                (ended, "too late"),
            ] {
                push(&store, to, Sender::Client, text, false).unwrap();
            }
            begun
        };
        let exit = SessionExit {
            code: 0,
            signal: None,
        };
        store.finished(ended, &exit).unwrap();
        records::reconcile_running(&store.lock().unwrap(), &[]).unwrap();
        let reopened = start("one");

        let store = store.lock().unwrap();
        // Nothing can be typed into any of them, and only what one that
        // ended was sent is let go, with what was broken off in the typing.
        assert_eq!(children_waiting(&store).unwrap(), [ended]);
        assert_eq!(drop_waiting(&store, ended).unwrap(), 1);
        assert_eq!(drop_waiting(&store, lost).unwrap(), 1);
        assert_eq!(outcome(&store, begun).unwrap(), Some(Outcome::BrokenOff));
        assert_eq!(hand_over(&store, "one", reopened).unwrap(), 2);
        let texts: Vec<String> = waiting(&store, reopened)
            .unwrap()
            .into_iter()
            .map(|queued| queued.text)
            .collect();
        assert_eq!(texts, ["first", "second"]);
        assert_eq!(children_waiting(&store).unwrap(), [reopened]);
        assert_eq!(waiting(&store, other).unwrap().len(), 1);
    }

    #[test]
    fn every_senders_message_waits_in_one_queue_in_the_order_sent_and_only_a_parents_is_its_news() {
        let (_dirs, store) = store();
        push(&store, CHILD, PARENT, "from the parent", false).unwrap();
        push(
            &store,
            CHILD,
            Sender::Peer(SessionId(9)),
            "from a peer",
            false,
        )
        .unwrap();
        push(&store, CHILD, Sender::Client, "from a client", false).unwrap();
        let waiting: Vec<(String, bool)> = waiting(&store, CHILD)
            .unwrap()
            .into_iter()
            .map(|queued| (queued.text, queued.from_parent))
            .collect();
        assert_eq!(
            waiting,
            [
                ("from the parent".to_owned(), true),
                ("from a peer".to_owned(), false),
                ("from a client".to_owned(), false),
            ]
        );
    }

    #[test]
    fn a_client_takes_back_only_its_own_message_to_that_session_and_only_while_it_waits() {
        let (_dirs, store) = store();
        let sent = push(&store, CHILD, Sender::Client, "sent", false).unwrap();
        let parents = push(&store, CHILD, PARENT, "a parent's", false).unwrap();
        let mine = push(&store, CHILD, Sender::Client, "mine", false).unwrap();
        delivered(&store, sent).unwrap();
        let cancel = |child, id| cancel_from_client(&store, child, id).unwrap().is_some();
        assert!(!cancel(CHILD, sent), "it was typed");
        assert!(!cancel(CHILD, parents), "no client sent it");
        assert!(!cancel(SessionId(6), mine), "another session's");
        assert!(!cancel(CHILD, mine + 100));
        assert!(cancel(CHILD, mine));
        assert!(!cancel(CHILD, mine), "taken back already");
        assert_eq!(outcome(&store, mine).unwrap(), Some(Outcome::Cancelled));
        // It waits no more, and stays taken back when the session ends.
        assert_eq!(drop_waiting(&store, CHILD).unwrap(), 1);
        dropped(&store, mine).unwrap();
        assert_eq!(outcome(&store, mine).unwrap(), Some(Outcome::Cancelled));
        assert!(children_waiting(&store).unwrap().is_empty());
    }

    #[test]
    fn a_message_keeps_its_pictures_until_it_is_taken_back() {
        let (_dirs, store) = store();
        let picture = |name: &str| Sent {
            id: format!("{name}'s id"),
            file: format!("{name}.png"),
        };
        let (one, two, three) = (picture("one"), picture("two"), picture("three"));
        let typed =
            push_from_client(&store, CHILD, "a", &[one.clone(), two.clone()], None).unwrap();
        let taken =
            push_from_client(&store, CHILD, "", std::slice::from_ref(&three), None).unwrap();
        push_from_client(&store, CHILD, "words", &[], None).unwrap();
        let pictures: Vec<usize> = waiting(&store, CHILD)
            .unwrap()
            .iter()
            .map(|queued| queued.pictures.len())
            .collect();
        assert_eq!(pictures, [2, 1, 0]);
        assert_eq!(waiting_from_clients(&store, CHILD).unwrap(), (6, 3));

        delivered(&store, typed).unwrap();
        let taken_back = cancel_from_client(&store, CHILD, taken).unwrap();
        assert_eq!(taken_back, Some(vec![three]));
        assert_eq!(waiting_from_clients(&store, CHILD).unwrap(), (5, 0));
        assert_eq!(
            pictures_of(&store, CHILD).unwrap(),
            [one.clone(), two.clone()]
        );
        assert_eq!(pictures_of(&store, SessionId(6)).unwrap(), []);
        assert_eq!(from_clients(&store, CHILD).unwrap()[0].pictures, [one, two]);
    }

    #[test]
    fn a_message_a_host_ended_while_typing_is_broken_off_and_never_typed_again() {
        let (_dirs, store) = store();
        let push = |text| push(&store, CHILD, Sender::Client, text, false).unwrap();
        let (typing, untyped, typed, waits) = (push("1"), push("2"), push("3"), push("4"));
        for id in [typing, untyped, typed] {
            assert!(begin_typing(&store, id).unwrap());
        }
        assert!(!begin_typing(&store, typing).unwrap(), "it began before");
        began_nothing(&store, untyped).unwrap();
        delivered(&store, typed).unwrap();

        assert_eq!(break_off_begun(&store).unwrap(), 1);
        let left: Vec<i64> = waiting(&store, CHILD)
            .unwrap()
            .iter()
            .map(|queued| queued.id)
            .collect();
        assert_eq!(left, [untyped, waits]);
        let stands = |id| outcome(&store, id).unwrap().unwrap();
        assert_eq!(stands(typing), Outcome::BrokenOff);
        assert_eq!(stands(typed), Outcome::Delivered);

        // The session ends while one is typed.
        assert!(begin_typing(&store, untyped).unwrap());
        assert_eq!(drop_waiting(&store, CHILD).unwrap(), 2);
        assert_eq!(stands(untyped), Outcome::BrokenOff);
        assert_eq!(stands(waits), Outcome::Dropped);
    }

    #[test]
    fn a_message_broken_off_waits_no_more_and_says_so() {
        let (_dirs, store) = store();
        let id = push(&store, CHILD, Sender::Client, "in part", false).unwrap();
        broken_off(&store, id).unwrap();
        assert!(waiting(&store, CHILD).unwrap().is_empty());
        assert_eq!(outcome(&store, id).unwrap(), Some(Outcome::BrokenOff));
        assert_eq!(
            from_clients(&store, CHILD).unwrap()[0].outcome,
            Outcome::BrokenOff
        );
    }

    #[test]
    fn clients_messages_are_listed_all_that_wait_and_the_latest_others() {
        let (_dirs, store) = store();
        let oldest = push(&store, CHILD, Sender::Client, "waits", false).unwrap();
        push(&store, CHILD, PARENT, "a parent's", false).unwrap();
        push(&store, SessionId(6), Sender::Client, "another's", false).unwrap();
        let settled: Vec<i64> = (0..=SETTLED_LISTED)
            .map(|n| {
                let id = push(&store, CHILD, Sender::Client, &n.to_string(), false).unwrap();
                delivered(&store, id).unwrap();
                id
            })
            .collect();
        let listed = from_clients(&store, CHILD).unwrap();
        let ids: Vec<i64> = listed.iter().map(|message| message.id).collect();
        let expected: Vec<i64> = std::iter::once(oldest)
            .chain(settled[1..].iter().copied())
            .collect();
        assert_eq!(ids, expected);
        assert_eq!(listed[0].outcome, Outcome::Waiting);
        assert_eq!(listed[1].outcome, Outcome::Delivered);
    }

    #[test]
    fn a_messages_outcome_is_waiting_then_delivered_or_dropped_and_none_for_an_unknown_id() {
        let (_dirs, store) = store();
        let first = push(&store, CHILD, PARENT, "first", false).unwrap();
        let second = push(&store, CHILD, PARENT, "second", false).unwrap();
        assert_eq!(outcome(&store, first).unwrap(), Some(Outcome::Waiting));
        delivered(&store, first).unwrap();
        assert_eq!(outcome(&store, first).unwrap(), Some(Outcome::Delivered));
        assert_eq!(drop_waiting(&store, CHILD).unwrap(), 1);
        assert_eq!(outcome(&store, second).unwrap(), Some(Outcome::Dropped));
        assert_eq!(outcome(&store, second + 100).unwrap(), None);
    }

    #[test]
    fn the_queue_is_kept_in_the_database_and_read_back_when_it_is_opened_again() {
        let dirs = TestDirs::new();
        {
            let store = Store::open(&dirs.data).unwrap();
            push(&store, CHILD, PARENT, "across a restart", false).unwrap();
        }
        let store = Store::open(&dirs.data).unwrap();
        assert_eq!(waiting(&store, CHILD).unwrap()[0].text, "across a restart");
    }

    fn resting() -> Moment {
        Moment {
            person_typed: false,
            at_a_prompt: false,
            ready: true,
            activity: Some(SessionActivity::Idle),
            begun: true,
            signals: true,
            given_a_turn: false,
        }
    }

    #[test]
    fn the_submit_key_is_pressed_again_only_for_a_child_whose_turn_it_gave_has_not_shown() {
        // The turn the message gave is in hand: that is what the key is for.
        let given = Moment {
            given_a_turn: true,
            ..resting()
        };
        assert!(may_submit_again(&given));
        assert!(may_go_on(&given, false));
        assert!(!may_go_on(&given, true), "a person came and went");
        assert!(may_submit_again(&Moment {
            activity: Some(SessionActivity::Error),
            ..given
        }));
    }

    #[test]
    fn the_submit_key_is_never_pressed_again_at_a_prompt_after_a_persons_keys_or_with_no_signals() {
        let given = Moment {
            given_a_turn: true,
            ..resting()
        };
        // Blocked on a permission prompt or any dialog: Enter would answer it,
        // whether its records or its own report say so.
        assert!(!may_submit_again(&Moment {
            at_a_prompt: true,
            ..given
        }));
        assert!(!may_submit_again(&Moment {
            activity: Some(SessionActivity::Waiting),
            ..given
        }));
        assert!(!may_submit_again(&Moment {
            person_typed: true,
            ..given
        }));
        assert!(!may_submit_again(&Moment {
            signals: false,
            activity: None,
            ..given
        }));
    }

    #[test]
    fn a_child_at_rest_that_nobody_typed_into_takes_a_message() {
        for activity in [
            SessionActivity::Idle,
            SessionActivity::Shell,
            SessionActivity::Error,
        ] {
            let resting = Moment {
                activity: Some(activity),
                ..resting()
            };
            assert_eq!(hold(&resting, false), None, "{activity:?}");
            assert_eq!(hold(&resting, true), None, "{activity:?}");
            // Not while the turn the last message gave it is in hand.
            let given = Moment {
                given_a_turn: true,
                ..resting
            };
            assert_eq!(hold(&given, false), Some(Hold::Working), "{activity:?}");
        }
    }

    #[test]
    fn what_a_person_typed_before_a_message_was_sent_holds_an_agents_and_not_the_users_own() {
        let (_dirs, store) = store();
        push(&store, CHILD, PARENT, "a parent's", false).unwrap();
        push(&store, CHILD, Sender::Peer(SessionId(9)), "a peer's", false).unwrap();
        push(&store, CHILD, Sender::Client, "the user's", false).unwrap();
        let waits = waiting(&store, CHILD).unwrap();
        let until: Vec<u64> = waits.iter().map(|queued| queued.typed_until).collect();
        let sent = parse_instant(&from_clients(&store, CHILD).unwrap()[0].at).unwrap();
        assert_eq!(until, [0, 0, sent]);
    }

    #[test]
    fn a_stop_key_is_pressed_only_in_a_turn_with_no_prompt_open() {
        for person_typed in [false, true] {
            let busy = Moment {
                person_typed,
                activity: Some(SessionActivity::Busy),
                ..resting()
            };
            assert!(may_stop(&busy, false));
            let asked = Moment {
                at_a_prompt: true,
                ..busy
            };
            assert!(!may_stop(&asked, false));
            assert!(may_stop(&asked, true), "it refuses what is asked");
        }
        for activity in [
            None,
            Some(SessionActivity::Idle),
            Some(SessionActivity::Shell),
            Some(SessionActivity::Waiting),
            Some(SessionActivity::Error),
        ] {
            assert!(
                !may_stop(
                    &Moment {
                        activity,
                        given_a_turn: true,
                        ..resting()
                    },
                    false
                ),
                "{activity:?}"
            );
        }
    }

    #[test]
    fn a_persons_keys_and_a_prompt_hold_every_message_an_interrupt_too() {
        for interrupt in [false, true] {
            let typed = Moment {
                person_typed: true,
                ..resting()
            };
            assert_eq!(hold(&typed, interrupt), Some(Hold::Person));
            let blocked = Moment {
                at_a_prompt: true,
                ..resting()
            };
            assert_eq!(hold(&blocked, interrupt), Some(Hold::Prompt));
            let waiting = Moment {
                activity: Some(SessionActivity::Waiting),
                ..resting()
            };
            assert_eq!(hold(&waiting, interrupt), Some(Hold::Prompt));
            // A person's keys come first even for a child nothing tells the
            // turns of.
            let silent = Moment {
                person_typed: true,
                signals: false,
                activity: None,
                ..resting()
            };
            assert_eq!(hold(&silent, interrupt), Some(Hold::Person));
        }
    }

    #[test]
    fn a_working_child_takes_a_message_when_its_turn_ends_and_an_interrupt_at_once() {
        let working = Moment {
            activity: Some(SessionActivity::Busy),
            ..resting()
        };
        assert_eq!(hold(&working, false), Some(Hold::Working));
        assert_eq!(hold(&working, true), None);
        // Idle again, but the turn the last message gave it has not ended.
        let given = Moment {
            given_a_turn: true,
            ..resting()
        };
        assert_eq!(hold(&given, false), Some(Hold::Working));
        assert_eq!(hold(&given, true), None);
    }

    #[test]
    fn a_message_is_given_during_a_turn_only_where_the_turn_is_all_that_holds_it() {
        let working = Moment {
            activity: Some(SessionActivity::Busy),
            given_a_turn: true,
            ..resting()
        };
        assert!(may_send_now(&working));
        for (moment, why) in [
            (
                Moment {
                    person_typed: true,
                    ..working
                },
                "a person typed",
            ),
            (
                Moment {
                    at_a_prompt: true,
                    ..working
                },
                "a prompt its program reports",
            ),
            (
                Moment {
                    activity: Some(SessionActivity::Waiting),
                    ..working
                },
                "a prompt its records tell",
            ),
            (
                Moment {
                    activity: None,
                    begun: false,
                    given_a_turn: false,
                    ..working
                },
                "it is starting",
            ),
            (
                Moment {
                    activity: None,
                    ..working
                },
                "what it does is not known",
            ),
            (
                Moment {
                    activity: Some(SessionActivity::Idle),
                    ..working
                },
                "a turn given that nothing has shown",
            ),
            (resting(), "it takes its next turn"),
        ] {
            assert!(!may_send_now(&moment), "{why}");
        }
    }

    #[test]
    fn a_child_that_has_not_begun_waits_and_one_nothing_tells_the_turns_of_takes_it_at_once() {
        let unstarted = Moment {
            activity: None,
            begun: false,
            ..resting()
        };
        assert_eq!(hold(&unstarted, false), Some(Hold::NotStarted));
        assert_eq!(hold(&unstarted, true), Some(Hold::NotStarted));
        // One whose activity a pass could not tell, after others could, has
        // begun: a message waits for its turn, and an interrupt does not.
        let untold = Moment {
            activity: None,
            ..resting()
        };
        assert_eq!(hold(&untold, false), Some(Hold::Working));
        assert_eq!(hold(&untold, true), None);
        let silent = Moment {
            activity: None,
            signals: false,
            given_a_turn: true,
            ..resting()
        };
        assert_eq!(hold(&silent, false), None);
        for unready in [resting(), silent] {
            let unready = Moment {
                ready: false,
                ..unready
            };
            assert_eq!(hold(&unready, false), Some(Hold::NotStarted));
            assert_eq!(hold(&unready, true), Some(Hold::NotStarted));
        }
    }
}
