//! How a child's doings become news for its parent: the rules that turn what
//! its agent's records and its program say into the events, and the desk
//! that watches every child and writes them to the inbox.
//!
//! **Watched where activity is already read.** The activity reader
//! (`features/sessions.rs`) takes one pass over every hosted session, every
//! 750 ms and whenever a status moves; each pass is handed to
//! [`Hosted::observe_activity`], which is the only place a child's activity
//! becomes an event. Its one timer is the minute a child has to begin its
//! first turn (`startup`), and there is no client in it.
//!
//! **The events** (kinds in [`EventKind`]):
//!
//! - *report*: the child's `agents_report`, or, for an agent with no MCP
//!   tools, its program's OSC 7501 `done` with the program's message;
//! - *needs you*: the child's activity becomes waiting, with its kind. The
//!   backend's own records come first and OSC 7501 `blocked` after, as the
//!   merged activity already has it. A child that has not begun its first
//!   turn a minute after its launch is needs you too (`startup`);
//! - *turn ended*: working to idle with no report in that turn. A turn that
//!   ends with a report is one event, the report;
//! - *ended*: its session ended, with the exit code, or stopped and by whom;
//!   a command child that was lost with the computer says that;
//! - *error*: its launch failed, or its program reports `error`;
//! - *delivered*: a message the parent sent, which waited in the child's
//!   queue, has been typed into it as its next turn (`send`).
//!
//! No event carries the conversation: a report's text and a program's message
//! are all the words there are.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channels::common::ChildReport;
use floti_protocol::channels::sessions::{
    NoticeCause, SessionActivity, SessionActivityState, SessionsOverview, StandingNotice,
};
use tokio::sync::{broadcast, watch};
use tokio::time::Instant;

use super::inbox::{self, EventKind, Facts, Item, StoppedBy};
use super::startup::{NOT_STARTED, NOT_STARTED_NOTICE, Startups};
use super::{notices, rows};
use crate::server::hosted::{Hosted, session_id};
use crate::server::records;
use crate::session::{HostedView, ReportState, ReportedStatus, SessionId, at_rest, epoch_ms};

/// What a pass saw of one child.
pub(super) struct Observed<'a> {
    pub activity: Option<SessionActivity>,
    /// What a waiting child waits on, as the merged activity says it.
    pub waiting_for: Option<&'a str>,
    /// The program's own message for an error.
    pub message: Option<&'a str>,
    /// What its program last reported about itself (OSC 7501).
    pub report: Option<&'a ReportedStatus>,
    /// Whether the child has `agents_report`. An agent that does not is heard
    /// through its program's reports instead.
    pub reports_by_tool: bool,
}

/// What one pass turned up for one child.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Seen {
    /// Events to write, in order.
    pub events: Vec<(EventKind, Facts)>,
    /// The child's next turn started in this pass, so the report of the turn
    /// before it is no longer its latest. False when the child already
    /// reported in the turn this pass saw begin: that report is this turn's own.
    pub turn_started: bool,
    /// The child's turn ended in this pass (it went idle after being busy or
    /// after a dialog), with a report or without: what a person typed before
    /// it is spent. One that goes idle once its background task is done was
    /// at rest already, and ends no turn.
    pub turn_ended: bool,
    /// The child reports working or idle again after its program reported
    /// an error: the error is behind it.
    pub recovered: bool,
}

/// The rules for one child, a pure state machine over what passes see.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    activity: Option<SessionActivity>,
    /// The time of the program report last looked at, which names it.
    report_since: Option<u64>,
    /// The child reported in the turn it is in.
    reported_this_turn: bool,
    /// The child reported since the last pass, which may not have seen its
    /// turn start yet.
    reported_since_pass: bool,
}

/// Busy or running a command: the child has work in hand.
fn working(activity: Option<SessionActivity>) -> bool {
    matches!(
        activity,
        Some(SessionActivity::Busy | SessionActivity::Shell)
    )
}

/// The kinds of wait a child's records or program name.
const KINDS: [&str; 3] = ["permission prompt", "question", "sign-in"];

impl Tracker {
    /// A tracker for a child that was already running when the host started:
    /// whatever it is doing now was news, or not, before.
    pub fn baseline(now: &Observed<'_>) -> Self {
        Self {
            activity: now.activity,
            report_since: now.report.map(|status| status.since_ms),
            ..Self::default()
        }
    }

    /// The child called `agents_report`: that turn ends with a report.
    pub fn reported(&mut self) {
        self.reported_this_turn = true;
        self.reported_since_pass = true;
    }

    /// What `now` adds to what was seen before.
    pub fn observe(&mut self, now: &Observed<'_>) -> Seen {
        let mut seen = Seen::default();
        let reported_between = std::mem::take(&mut self.reported_since_pass);

        // A program's report that is new. Only an agent without
        // `agents_report` is heard this way: one with the tool reports there.
        if let Some(status) = now.report
            && self.report_since != Some(status.since_ms)
        {
            self.report_since = Some(status.since_ms);
            if !now.reports_by_tool && status.report.state == ReportState::Done {
                let message = status.report.message.trim();
                seen.events.push((
                    EventKind::Report,
                    Facts {
                        state: Some("done".to_owned()),
                        detail: (!message.is_empty()).then(|| message.to_owned()),
                        exit_code: None,
                    },
                ));
                self.reported_this_turn = true;
            }
        }

        if now.activity != self.activity {
            let before = std::mem::replace(&mut self.activity, now.activity);
            seen.turn_ended = now.activity == Some(SessionActivity::Idle)
                && matches!(
                    before,
                    Some(SessionActivity::Busy | SessionActivity::Waiting)
                );
            seen.recovered = before == Some(SessionActivity::Error)
                && (working(now.activity) || now.activity == Some(SessionActivity::Idle));
            match now.activity {
                Some(SessionActivity::Busy | SessionActivity::Shell) if !working(before) => {
                    self.reported_this_turn = reported_between;
                    // A report made before this pass saw the turn begin was
                    // made in it, so the turn starting does not take it away.
                    seen.turn_started = !reported_between;
                }
                Some(SessionActivity::Waiting) => {
                    seen.events
                        .push((EventKind::NeedsYou, needs_you(now.waiting_for)));
                }
                Some(SessionActivity::Error) => seen.events.push((
                    EventKind::Error,
                    Facts {
                        state: Some("program".to_owned()),
                        detail: now
                            .message
                            .map(str::trim)
                            .filter(|message| !message.is_empty())
                            .map(str::to_owned),
                        exit_code: None,
                    },
                )),
                Some(SessionActivity::Idle) if working(before) && !self.reported_this_turn => {
                    seen.events.push((EventKind::TurnEnded, Facts::default()));
                }
                _ => {}
            }
        }
        seen
    }
}

/// What a waiting child waits on: its kind when it is one of the three, else
/// its own sentence.
fn needs_you(waiting_for: Option<&str>) -> Facts {
    let text = waiting_for.map(str::trim).filter(|text| !text.is_empty());
    match text {
        Some(kind) if KINDS.contains(&kind) => Facts {
            state: Some(kind.to_owned()),
            ..Facts::default()
        },
        Some(sentence) => Facts {
            detail: Some(sentence.to_owned()),
            ..Facts::default()
        },
        None => Facts::default(),
    }
}

/// What a waiting child waits on, as its notice says it.
fn waiting_text(waiting_for: Option<&str>) -> String {
    waiting_for
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or("waiting for you")
        .to_owned()
}

/// A child's last report, for its record until its next turn starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastReport {
    /// `done`, `stuck` or `note`.
    pub state: String,
    pub text: String,
    /// When it was made, as the store writes a time.
    pub at: String,
}

impl From<LastReport> for ChildReport {
    fn from(report: LastReport) -> Self {
        Self {
            state: report.state,
            text: report.text,
            at: report.at,
        }
    }
}

/// What the host keeps in memory about the children it watches.
#[derive(Default)]
struct Watched {
    trackers: HashMap<SessionId, Tracker>,
    /// Sessions known not to be children, so a pass does not ask again.
    plain: HashSet<SessionId>,
    /// Sessions that were running when the host started.
    adopted: HashSet<SessionId>,
    /// What each session's activity was at the last pass: each child's, and
    /// each plain session's, which a peer's message waits on.
    activity: HashMap<SessionId, Option<SessionActivity>>,
    /// The sessions whose activity a pass has known since the host started.
    begun: HashSet<SessionId>,
    last_report: HashMap<SessionId, LastReport>,
    /// Counts the changes to `last_report` and to whose children are whose,
    /// which the clients' listing shows and the activity reader publishes
    /// again when it moves.
    report_revision: u64,
    /// The needs-you notice of each child whose activity is waiting, or that
    /// has not begun its first turn in time.
    needs_you: HashMap<SessionId, StandingNotice>,
    /// The children launched that have not begun their first turn.
    startups: Startups,
}

impl Watched {
    /// A pass found session `id`, which is nobody's child, doing `activity`.
    /// It is kept as a child's activity is, because a peer's message waits
    /// for it as a child's does ([`super::queue::hold`]), and it gives no news
    /// and no notice: those are a parent's. Whether its activity moved.
    fn observe_plain(&mut self, id: SessionId, activity: Option<SessionActivity>) -> bool {
        if activity.is_some() {
            self.begun.insert(id);
        }
        self.activity.insert(id, activity) != Some(activity)
    }
}

/// What a pass saw of the turns of a session that is nobody's child, for the
/// typing of a queued message: its signs, and a rest that spends what a
/// person typed or the turn the last message gave. A child's are taken the
/// same way, beside its news.
fn plain_signs(
    listed: Option<&floti_protocol::channels::sessions::LiveSession>,
    id: SessionId,
    activity: Option<SessionActivity>,
    signs: &mut Vec<(SessionId, Option<SessionActivity>, Option<u64>)>,
    rested: &mut Vec<(SessionId, u64)>,
) {
    let since = listed.and_then(|listed| listed.status_since_ms);
    signs.push((id, activity, since));
    rested.extend(rest_since(activity, since).map(|since| (id, since)));
}

/// Since when a session doing `activity` since `since` has been at rest, where
/// it is and that is known.
fn rest_since(activity: Option<SessionActivity>, since: Option<u64>) -> Option<u64> {
    since.filter(|_| activity.is_some_and(at_rest))
}

/// The children the host watches, and the signal waits sleep on.
pub(in crate::server::hosted) struct Desk {
    watched: Mutex<Watched>,
    /// Counts what changed for a wait: news written, a child's activity
    /// moved, a session ended.
    changes: watch::Sender<u64>,
    /// Counts the changes to the standing notices.
    standing: watch::Sender<u64>,
    /// When each child launched is due to have begun
    /// (`startup::after_each_launch`).
    launches: broadcast::Sender<Instant>,
    /// Counts the moments a message queued for a child may have become
    /// deliverable: a child's activity moved, or its turn ended
    /// (`send::deliver_at_each_moment`).
    queue_moments: watch::Sender<u64>,
    /// Counts the messages queued by a client, typed, dropped or taken back:
    /// a send that waits for its message looks again at each
    /// (`peer::Hosted::send_to_peer`), and so does what lists a client's.
    settled: watch::Sender<u64>,
    /// Counts the sessions started ([`super::ready::watch_starts`]).
    starts: watch::Sender<u64>,
}

impl Desk {
    pub fn new() -> Self {
        Self {
            watched: Mutex::new(Watched::default()),
            changes: watch::Sender::new(0),
            standing: watch::Sender::new(0),
            launches: broadcast::Sender::new(64),
            queue_moments: watch::Sender::new(0),
            settled: watch::Sender::new(0),
            starts: watch::Sender::new(0),
        }
    }

    /// A session has started.
    pub(super) fn started(&self) {
        self.starts.send_modify(|starts| *starts += 1);
    }

    /// Each start of a session, from now on.
    pub(super) fn starts(&self) -> watch::Receiver<u64> {
        self.starts.subscribe()
    }

    /// Each time where a message stands changes, from now on.
    pub fn messages_settled(&self) -> watch::Receiver<u64> {
        self.settled.subscribe()
    }

    /// Where a message stands changed.
    pub(super) fn message_settled(&self) {
        self.settled.send_modify(|settled| *settled += 1);
    }

    /// The moments a queued message may have become deliverable, from now on.
    pub fn queue_moments(&self) -> watch::Receiver<u64> {
        self.queue_moments.subscribe()
    }

    /// A queued message may have become deliverable.
    pub(super) fn queue_moment(&self) {
        self.queue_moments.send_modify(|moments| *moments += 1);
    }

    /// Child `id` has just been launched, and has a minute to begin.
    pub fn launched(&self, id: SessionId) {
        let due = self.watched().startups.launched(id, Instant::now());
        // No one listening is a host with no timer running, as in a test.
        let _ = self.launches.send(due);
    }

    /// When each child launched from now on is due to have begun.
    pub fn launches(&self) -> broadcast::Receiver<Instant> {
        self.launches.subscribe()
    }

    /// A child launched from now on has `grace` to begin.
    pub fn use_startup_grace(&self, grace: Duration) {
        self.watched().startups.use_grace(grace);
    }

    /// The needs-you notices standing now, by child.
    pub fn needs_you_notices(&self) -> Vec<StandingNotice> {
        let watched = self.watched();
        let mut standing: Vec<(&SessionId, &StandingNotice)> = watched.needs_you.iter().collect();
        standing.sort_by_key(|(id, _)| **id);
        standing
            .into_iter()
            .map(|(_, notice)| notice.clone())
            .collect()
    }

    /// Changes to the standing notices from now on.
    pub fn notices_changes(&self) -> watch::Receiver<u64> {
        self.standing.subscribe()
    }

    /// The standing notices have changed.
    pub fn notices_moved(&self) {
        self.standing.send_modify(|changes| *changes += 1);
    }

    /// What is kept of the children. The store may be taken with this held,
    /// and never this with the store held ([`records::HeldStore`]).
    fn watched(&self) -> MutexGuard<'_, Watched> {
        records::assert_store_not_held();
        self.watched.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Something a wait looks at has changed.
    pub fn bump(&self) {
        self.changes.send_modify(|changes| *changes += 1);
    }

    /// Changes from now on, for a wait to sleep on.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// Sessions running when the host started: a child's first pass is taken
    /// as where it was, not as news, and none has a first word to wait for
    /// ([`Self::first_word_due`]).
    pub fn adopt(&self, ids: impl IntoIterator<Item = SessionId>) {
        self.watched().adopted.extend(ids);
    }

    /// What child `id`'s activity was at the last pass; `None` when it is not
    /// known.
    pub fn activity_of(&self, id: SessionId) -> Option<SessionActivity> {
        self.watched().activity.get(&id).copied().flatten()
    }

    /// Whether child `id`'s activity has been known at some pass since the
    /// host started.
    pub fn has_begun(&self, id: SessionId) -> bool {
        self.watched().begun.contains(&id)
    }

    /// Whether the first word of session `id`, whose program reports its own
    /// status from its start, is still to come: this host launched it, and no
    /// pass has known its activity. One taken back from the keeper gave its
    /// first word to an earlier host, and says nothing more until its next
    /// turn.
    pub fn first_word_due(&self, id: SessionId) -> bool {
        let watched = self.watched();
        !watched.adopted.contains(&id) && !watched.begun.contains(&id)
    }

    /// Child `id`'s last report, until its next turn starts.
    pub fn last_report(&self, id: SessionId) -> Option<LastReport> {
        self.watched().last_report.get(&id).cloned()
    }

    /// How many times a child's last report has been set or cleared.
    pub fn report_revision(&self) -> u64 {
        self.watched().report_revision
    }

    /// Children `ids` are another session's now: a needs-you notice that stands
    /// for one is made again at the next pass, under that session, and the
    /// clients' listing, which shows whose each child is, is published again.
    pub fn readopted(&self, ids: &[SessionId]) {
        let mut watched = self.watched();
        for id in ids {
            watched.needs_you.remove(id);
        }
        watched.report_revision += 1;
    }

    /// Lets go of what is kept about session `id`. Whether it had a needs-you
    /// notice standing.
    fn forget(&self, id: SessionId) -> bool {
        let mut watched = self.watched();
        watched.trackers.remove(&id);
        watched.activity.remove(&id);
        watched.begun.remove(&id);
        watched.plain.remove(&id);
        watched.adopted.remove(&id);
        watched.startups.forget(id);
        if watched.last_report.remove(&id).is_some() {
            watched.report_revision += 1;
        }
        watched.needs_you.remove(&id).is_some()
    }
}

impl Hosted {
    /// One pass of the activity reader over the hosted sessions: the events
    /// each child's doings give its parent, and for every session, a child or
    /// not, what its message queue waits on (its activity and the signs of
    /// its turns). `views` and `states` are the
    /// pass's input and output, in the same order. `overview` is the pass's
    /// listing, which says since when each session has had its status: a
    /// session idle since after a person last typed has had a turn end since,
    /// even one no pass saw working.
    pub(crate) fn observe_activity(
        &self,
        views: &[HostedView],
        states: &[SessionActivityState],
        overview: &SessionsOverview,
    ) {
        let desk = &self.children.news;
        let mut events: Vec<(SessionId, EventKind, Facts)> = Vec::new();
        let mut moved = false;
        let mut noticed = false;
        let mut turns_ended: Vec<(SessionId, Option<u64>)> = Vec::new();
        let mut recovered: Vec<SessionId> = Vec::new();
        let mut rested: Vec<(SessionId, u64)> = Vec::new();
        let mut signs: Vec<(SessionId, Option<SessionActivity>, Option<u64>)> = Vec::new();
        {
            let mut watched = desk.watched();
            let live: HashSet<SessionId> = views
                .iter()
                .filter_map(|view| session_id(view.id))
                .collect();
            for (view, state) in views.iter().zip(states) {
                let Some(id) = session_id(view.id) else {
                    continue;
                };
                let listed = overview
                    .sessions
                    .iter()
                    .find(|listed| listed.host_session_id == Some(view.id));
                if watched.plain.contains(&id) {
                    if watched.observe_plain(id, state.activity) {
                        moved = true;
                    }
                    plain_signs(listed, id, state.activity, &mut signs, &mut rested);
                    continue;
                }
                let reports_by_tool = self
                    .find_backend(&view.backend)
                    .is_some_and(|backend| backend.tool_support().mcp_tools);
                let observed = Observed {
                    activity: state.activity,
                    waiting_for: state.waiting_for.as_deref(),
                    message: state.message.as_deref(),
                    report: view.report.as_ref(),
                    reports_by_tool,
                };
                if !watched.trackers.contains_key(&id) {
                    match rows::link_of(&self.ledger.store(), id) {
                        Ok(Some(_)) => {
                            let tracker = if watched.adopted.contains(&id) {
                                Tracker::baseline(&observed)
                            } else {
                                Tracker::default()
                            };
                            watched.trackers.insert(id, tracker);
                        }
                        Ok(None) => {
                            watched.plain.insert(id);
                            if watched.observe_plain(id, state.activity) {
                                moved = true;
                            }
                            plain_signs(listed, id, state.activity, &mut signs, &mut rested);
                            continue;
                        }
                        Err(err) => {
                            log_line!("floti host: {err}");
                            continue;
                        }
                    }
                }
                let seen = watched
                    .trackers
                    .get_mut(&id)
                    .map(|tracker| tracker.observe(&observed))
                    .unwrap_or_default();
                if watched.activity.insert(id, state.activity) != Some(state.activity) {
                    moved = true;
                }
                if state.activity.is_some() {
                    watched.begun.insert(id);
                }
                signs.push((
                    id,
                    state.activity,
                    listed.and_then(|listed| listed.status_since_ms),
                ));
                // Its agent's record, its program's report or a known
                // activity: the child has begun.
                if listed.is_some_and(|listed| listed.registered)
                    || view.report.is_some()
                    || state.activity.is_some()
                {
                    watched.startups.begun(id);
                }
                let standing = if state.activity == Some(SessionActivity::Waiting) {
                    Some(waiting_text(state.waiting_for.as_deref()))
                } else if watched.startups.stalled(id) {
                    Some(NOT_STARTED_NOTICE.to_owned())
                } else {
                    None
                };
                if let Some(text) = standing {
                    match watched.needs_you.get_mut(&id) {
                        Some(notice) if notice.text != text => {
                            notice.text = text;
                            noticed = true;
                        }
                        Some(_) => {}
                        None => {
                            let began = listed.and_then(|listed| listed.status_since_ms);
                            if let Some(notice) = self.needs_you_notice(id, &text, began) {
                                watched.needs_you.insert(id, notice);
                                noticed = true;
                            }
                        }
                    }
                } else if watched.needs_you.remove(&id).is_some() {
                    noticed = true;
                }
                if seen.recovered {
                    recovered.push(id);
                }
                let since = listed.and_then(|listed| listed.status_since_ms);
                if seen.turn_ended {
                    turns_ended.push((id, since));
                } else {
                    rested.extend(rest_since(state.activity, since).map(|since| (id, since)));
                }
                if seen.turn_started && watched.last_report.remove(&id).is_some() {
                    watched.report_revision += 1;
                    moved = true;
                }
                events.extend(
                    seen.events
                        .into_iter()
                        .map(|(kind, facts)| (id, kind, facts)),
                );
            }
            let ended: Vec<SessionId> = watched
                .plain
                .iter()
                .filter(|id| !live.contains(id))
                .copied()
                .collect();
            for id in ended {
                watched.plain.remove(&id);
                watched.activity.remove(&id);
                watched.begun.remove(&id);
            }
        }
        // What the pass saw of each child's turns, for the typing that waits
        // on the turn a message began to show.
        let now = epoch_ms();
        for (id, activity, since) in signs {
            if let Some(session) = self.sessions.get(id) {
                session.turn_signs().saw(activity, since, now);
            }
        }
        // A turn that ended, or a rest that spent what a person typed or the
        // turn a message gave, is a moment a queued message may be taken.
        let mut spent = false;
        for (session, since) in turns_ended
            .into_iter()
            .filter_map(|(id, since)| self.sessions.get(id).map(|session| (session, since)))
        {
            session.turn_ended(since);
            spent = true;
        }
        for (session, since) in rested
            .into_iter()
            .filter_map(|(id, since)| self.sessions.get(id).map(|session| (session, since)))
        {
            spent |= session.rested_since(since);
        }
        for child in recovered {
            self.notices_of_recovered(child);
        }
        for (child, kind, facts) in events {
            if kind == EventKind::Error {
                self.program_error_noticed(child, &facts);
            }
            self.write_news(child, kind, &facts);
        }
        if noticed {
            desk.notices_moved();
        }
        // A turn a message gave that was spent is a child a wait may no
        // longer count as working.
        if moved || spent {
            desk.bump();
            desk.queue_moment();
        }
    }

    /// The needs-you notice for child `child`, waiting on `text`, or `None`
    /// when it is not a child with a parent. The notice began when the agent
    /// says its status did (`began`, milliseconds since the epoch), so a host
    /// that starts again, or a pass that loses the notice and finds it again,
    /// does not make a child that has waited all along begin to wait anew; with
    /// no such time it began now.
    fn needs_you_notice(
        &self,
        child: SessionId,
        text: &str,
        began: Option<u64>,
    ) -> Option<StandingNotice> {
        let store = self.ledger.store();
        let link = match rows::link_of(&store, child) {
            Ok(link) => link?,
            Err(err) => {
                log_line!("floti host: {err}");
                return None;
            }
        };
        let parent = rows::label_of(&store, link.parent)
            .ok()
            .flatten()
            .unwrap_or_default();
        Some(notices::needs_you(
            child,
            &link.name,
            link.parent,
            &parent,
            text,
            began
                .and_then(|ms| store_time(&store, ms))
                .unwrap_or_else(|| store_now(&store)),
        ))
    }

    /// Child `child`'s program reported an error: a notice stands until it is
    /// dismissed, the parent ends, or the child reports working or idle again
    /// or is resumed.
    fn program_error_noticed(&self, child: SessionId, facts: &Facts) {
        let link = match rows::link_of(&self.ledger.store(), child) {
            Ok(Some(link)) => link,
            Ok(None) => return,
            Err(err) => {
                log_line!("floti host: {err}");
                return;
            }
        };
        let text = match facts.detail.as_deref() {
            Some(message) => format!("{} reported an error: {message}", link.name),
            None => format!("{} reported an error.", link.name),
        };
        self.error_noticed(&link, Some(child), &text, NoticeCause::Report);
    }

    /// Writes `facts` as an event of child `child` into its parent's inbox,
    /// and wakes the waits. A child with no parent has no inbox to write to.
    pub(super) fn write_news(&self, child: SessionId, kind: EventKind, facts: &Facts) {
        let link = match rows::link_of(&self.ledger.store(), child) {
            Ok(Some(link)) => link,
            Ok(None) => return,
            Err(err) => {
                log_line!("floti host: {err}");
                return;
            }
        };
        self.write_news_to(&link, Some(child), kind, facts);
    }

    fn write_news_to(
        &self,
        link: &rows::Link,
        child: Option<SessionId>,
        kind: EventKind,
        facts: &Facts,
    ) {
        let written = inbox::record(
            &self.ledger.store(),
            &Item {
                parent: link.parent,
                parent_conversation: link.conversation.as_deref(),
                child,
                child_name: &link.name,
                event: kind,
                facts,
            },
        );
        if let Err(err) = written {
            log_line!("floti host: {err}");
        }
        self.children.news.bump();
    }

    /// Child `child` called `agents_report`: the report is news for its
    /// parent, and that turn ends with it.
    ///
    /// # Errors
    ///
    /// A sentence when the child has no parent to tell.
    pub(crate) fn child_reported(
        &self,
        child: SessionId,
        state: &str,
        text: &str,
    ) -> Result<(), String> {
        let link = rows::link_of(&self.ledger.store(), child)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| {
                "You were not started by another agent, so you have no one to report to.".to_owned()
            })?;
        let facts = Facts {
            state: Some(state.to_owned()),
            detail: Some(text.to_owned()),
            exit_code: None,
        };
        {
            let mut watched = self.children.news.watched();
            if let Some(tracker) = watched.trackers.get_mut(&child) {
                tracker.reported();
            }
            let at = store_now(&self.ledger.store());
            watched.last_report.insert(
                child,
                LastReport {
                    state: state.to_owned(),
                    text: text.to_owned(),
                    at,
                },
            );
            watched.report_revision += 1;
        }
        self.write_news_to(&link, Some(child), EventKind::Report, &facts);
        // The child's card shows the report now, not at the next time
        // something else about the child moves.
        self.sessions.status_moved();
        Ok(())
    }

    /// How many times a child's last report has been set or cleared, for the
    /// reader of the sessions' activity to tell a listing has changed.
    pub(crate) fn report_revision(&self) -> u64 {
        self.children.news.report_revision()
    }

    /// Who `by` is, as news keeps it: a word, or the name and number of the
    /// session that stopped it.
    fn stopper(&self, by: StoppedBy) -> String {
        let StoppedBy::Session(id) = by else {
            return by.word().into_owned();
        };
        rows::name_shown(&self.ledger.store(), id)
            .ok()
            .flatten()
            .map_or_else(
                || by.said().into_owned(),
                |name| format!("{name} (session {})", id.0),
            )
    }

    /// Child `child`'s session has ended: the parent is told how, from the
    /// row the ledger wrote.
    pub(crate) fn child_ended(&self, child: SessionId) {
        let desk = &self.children.news;
        if self.leaves_running(&self.ledger.store(), child) {
            // The next host finds it lost, says so and offers it back.
            desk.forget(child);
            return;
        }
        let ended = rows::ended_of(&self.ledger.store(), child);
        match ended {
            Ok(Some(ended)) => {
                let facts = if ended.lost && ended.command {
                    lost_facts()
                } else if let Some(by) = ended.stopped_by {
                    Facts {
                        state: Some("stopped".to_owned()),
                        detail: Some(self.stopper(by)),
                        exit_code: None,
                    }
                } else {
                    // A command child's parent is told what it last printed
                    // with its exit. An agent's screen is its user's to see.
                    let last_lines = if ended.command {
                        self.ledger.last_lines_of(child)
                    } else {
                        Vec::new()
                    };
                    Facts {
                        state: Some(inbox::EXITED.to_owned()),
                        detail: (!last_lines.is_empty()).then(|| told_lines(&last_lines)),
                        exit_code: ended.exit_code,
                    }
                };
                self.write_news_to(&ended.link, Some(child), EventKind::Ended, &facts);
                // A command that failed (a test run, a build) is its parent's
                // to deal with, from the news above: no notice stands for it.
                if ended.stopped_by.is_none()
                    && !ended.command
                    && let Some(code) = ended.exit_code.filter(|code| *code != 0)
                {
                    self.error_noticed(
                        &ended.link,
                        Some(child),
                        &format!(
                            "{} ended in error: it exited with code {code}.",
                            ended.link.name
                        ),
                        NoticeCause::Ended,
                    );
                }
            }
            Ok(None) => {}
            Err(err) => log_line!("floti host: {err}"),
        }
        self.children.pictures.forget(child);
        // What was queued for it is never delivered: no delivered news comes.
        let dropped = super::queue::drop_waiting(&self.ledger.store(), child);
        match dropped {
            Ok(0) => {}
            Ok(_) => desk.message_settled(),
            Err(err) => log_line!("floti host: {err}"),
        }
        // What it was waiting on is no longer standing, and nothing stands
        // under a session that has ended.
        if desk.forget(child) {
            desk.notices_moved();
        }
        self.notices_of_ended(child);
        // A wait on a parent that has ended looks again.
        desk.bump();
    }

    /// Whether the host is stopping for an update and has ended session `id`
    /// with its row left running, for the next host to find lost.
    pub(super) fn leaves_running(&self, store: &crate::store::Store, id: SessionId) -> bool {
        self.stopped.load(Ordering::SeqCst) && rows::is_running(store, id).unwrap_or(false)
    }

    /// An agent child of `parent` could not be started: `reason` is news for
    /// it, and a notice stands for the person until that child starts.
    pub(super) fn launch_failed(&self, link: &rows::Link, reason: &str) {
        self.error_noticed(
            link,
            None,
            &format!("{} could not be started: {reason}", link.name),
            NoticeCause::Launch,
        );
        self.launch_failed_news(link, reason);
    }

    /// A command child of `parent` could not be started: `reason` is news for
    /// it, and its parent's alone, as a command's exit is. No notice stands.
    pub(super) fn command_launch_failed(&self, link: &rows::Link, reason: &str) {
        self.launch_failed_news(link, reason);
    }

    /// The parent's news that its child named by `link` never ran.
    fn launch_failed_news(&self, link: &rows::Link, reason: &str) {
        self.write_news_to(
            link,
            None,
            EventKind::Error,
            &Facts {
                state: Some("launch".to_owned()),
                detail: Some(reason.to_owned()),
                exit_code: None,
            },
        );
    }

    /// Child `id` has just been launched on an agent that tells its start
    /// (`tells_its_start`): it has a minute to begin its first turn. One on an
    /// agent that does not cannot be told from one that has begun, so it is
    /// not watched.
    pub(super) fn child_launched(&self, id: u64, tells_its_start: bool) {
        if let Some(id) = session_id(id).filter(|_| tells_its_start) {
            self.children.news.launched(id);
        }
    }

    /// When each child launched from now on is due to have begun.
    pub(crate) fn child_launches(&self) -> broadcast::Receiver<Instant> {
        self.children.news.launches()
    }

    /// A child launched from now on has `grace` to begin its first turn, in
    /// place of a minute.
    pub(crate) fn use_startup_grace(&self, grace: Duration) {
        self.children.news.use_startup_grace(grace);
    }

    /// Every running child launched at least a minute ago that has not begun
    /// its first turn: needs-you news for its parent, saying it has not
    /// started its task, and a needs-you notice for the person, once each.
    /// The notice stands until the child begins or ends.
    pub(crate) fn startups_overdue(&self) {
        let desk = &self.children.news;
        let overdue = desk.watched().startups.overdue(Instant::now());
        let mut noticed = false;
        for child in overdue
            .into_iter()
            .filter(|id| self.sessions.get(*id).is_some())
        {
            self.write_news(
                child,
                EventKind::NeedsYou,
                &Facts {
                    state: None,
                    detail: Some(NOT_STARTED.to_owned()),
                    exit_code: None,
                },
            );
            if let Some(notice) = self.needs_you_notice(child, NOT_STARTED_NOTICE, None) {
                desk.watched().needs_you.entry(child).or_insert(notice);
                noticed = true;
            }
        }
        if noticed {
            desk.notices_moved();
        }
    }

    /// Session `id` is about to be ended by `by`: its row says so before it
    /// is ended, for its record and, for a child, its parent's news, and
    /// whether a child stays under its parent as a stopped row (`keep`). The
    /// first to say wins.
    pub(crate) fn note_stopped(&self, id: SessionId, by: StoppedBy, keep: bool) {
        if let Err(err) = records::record_stopping(&self.ledger.store(), id, by, keep) {
            log_line!("floti host: {err}");
        }
    }

    /// Child `child`'s last report, until its next turn starts.
    pub(crate) fn last_report_of(&self, child: SessionId) -> Option<LastReport> {
        self.children.news.last_report(child)
    }

    /// Whether session `id` is a child with a parent to report to.
    pub(crate) fn reports_to_parent(&self, id: SessionId) -> bool {
        rows::link_of(&self.ledger.store(), id)
            .map(|link| link.is_some())
            .unwrap_or_else(|err| {
                log_line!("floti host: {err}");
                false
            })
    }
}

/// The command children among `lost`, which the last host or the computer
/// took with it: each is news for its parent, as nothing brings a command
/// back and no exit of it will come. An agent's child is offered for
/// restore instead.
pub(super) fn commands_lost(store: &crate::store::Store, lost: &[records::LostRow]) {
    let commands = lost.iter().filter_map(|row| {
        let link = row.parent.as_ref()?;
        link.command.is_some().then_some((row.id, link))
    });
    for (id, link) in commands {
        let written = inbox::record(
            store,
            &Item {
                parent: link.session,
                parent_conversation: link.conversation_id.as_deref(),
                child: Some(id),
                child_name: &link.name,
                event: EventKind::Ended,
                facts: &lost_facts(),
            },
        );
        if let Err(err) = written {
            log_line!("floti host: {err}");
        }
    }
}

/// What the parent of a command that was lost is told.
fn lost_facts() -> Facts {
    Facts {
        state: Some(inbox::LOST.to_owned()),
        ..Facts::default()
    }
}

/// The most characters of one line of a command's output a parent is told.
const TOLD_LINE_CHARS: usize = 400;

/// A command child's last lines as one text, each cut to a length a parent
/// can read.
fn told_lines(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| line.chars().take(TOLD_LINE_CHARS).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The store's own "now", in the text it writes times in.
/// `ms` milliseconds since the epoch, written as `store_now` writes a time.
fn store_time(store: &crate::store::Store, ms: u64) -> Option<String> {
    let seconds = i64::try_from(ms).ok()? as f64 / 1000.0;
    store
        .connection()
        .query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'unixepoch')",
            [seconds],
            |row| row.get(0),
        )
        .ok()
}

fn store_now(store: &crate::store::Store) -> String {
    store
        .connection()
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
            row.get(0)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::SessionActivity::{Busy, Idle, Shell, Waiting};

    use super::*;
    use floti_protocol::BackendId;

    use std::sync::Arc;

    use floti_protocol::channels::host::HostStopReason;
    use floti_protocol::channels::sessions::StartSessionRequest;

    use crate::session::ClientId;
    use crate::session::{
        BlockedKind, NewSessionRow, ParentLink, SessionLedger as _, SessionOrigin, StatusReport,
    };
    use crate::testkit::{OtherAgent, PATIENCE, TestDirs};

    #[test]
    fn a_delivery_waits_for_a_pass_over_the_children_with_the_store_let_go() {
        let dirs = TestDirs::new();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let store = Arc::new(Mutex::new(crate::store::Store::open(&dirs.data).unwrap()));
        let agent = OtherAgent::new(&dirs);
        let finished = runtime.block_on(async {
            let hosted = Arc::new(
                Hosted::new(
                    store,
                    dirs.data.clone(),
                    vec![Arc::new(agent.backend_without_tools())],
                    std::env::vars_os().collect(),
                    None,
                )
                .unwrap(),
            );
            let started = hosted
                .start(
                    ClientId(1),
                    StartSessionRequest {
                        cwd: dirs.folder("work").display().to_string(),
                        cols: 80,
                        rows: 24,
                        ..StartSessionRequest::default()
                    },
                )
                .unwrap();
            let child = session_id(started.session.id).unwrap();
            super::super::queue::push_from_client(
                &hosted.ledger.store(),
                child,
                "go on",
                &[],
                None,
            )
            .unwrap();

            // A pass holds what is kept of the children, and takes the store
            // once a delivery is under way.
            let (begin, begun) = std::sync::mpsc::channel();
            let pass = tokio::task::spawn_blocking({
                let hosted = Arc::clone(&hosted);
                move || {
                    let watched = hosted.children.news.watched();
                    begin.send(()).unwrap();
                    while hosted.children.typing_lock(child).try_lock().is_ok() {
                        std::thread::yield_now();
                    }
                    let link = rows::link_of(&hosted.ledger.store(), child);
                    drop(watched);
                    link.unwrap()
                }
            });
            tokio::task::spawn_blocking(move || begun.recv().unwrap())
                .await
                .unwrap();
            let delivery = tokio::spawn({
                let hosted = Arc::clone(&hosted);
                async move { hosted.deliver_to(child, None).await }
            });
            let finished = tokio::time::timeout(PATIENCE, async {
                (pass.await.unwrap(), delivery.await.map(drop))
            })
            .await;
            if finished.is_ok() {
                tokio::task::spawn_blocking(move || hosted.stop(HostStopReason::Stop))
                    .await
                    .unwrap();
            }
            finished
        });
        // Threads that wait for each other are not waited for.
        runtime.shutdown_background();
        let (link, delivered) = finished.expect("the pass and the delivery to finish");
        assert!(link.is_none(), "a plain session is nobody's child");
        delivered.expect("a delivery that takes its locks in order");
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "takes a lock that comes before it")]
    fn what_is_kept_of_the_children_is_not_taken_with_the_store_held() {
        let dirs = TestDirs::new();
        let store = crate::store::Store::open(&dirs.data).unwrap();
        let ledger = records::HostLedger::new(Arc::new(Mutex::new(store)));
        let _held = ledger.store();
        drop(Desk::new().watched());
    }

    #[test]
    fn a_command_lost_with_the_computer_is_news_to_its_parent_and_an_agent_is_not() {
        let dirs = crate::testkit::TestDirs::new();
        let store = Mutex::new(crate::store::Store::open(&dirs.data).unwrap());
        let start = |name: &str, parent: Option<ParentLink>| {
            store
                .started(&NewSessionRow {
                    name: name.to_owned(),
                    cwd: dirs.folder("work"),
                    argv: Vec::new(),
                    conversation_id: Some(format!("conversation of {name}")),
                    backend: BackendId::claude_code(),
                    origin: SessionOrigin {
                        parent,
                        ..SessionOrigin::default()
                    },
                })
                .unwrap()
        };
        let lead = start("lead", None);
        for (name, command) in [("tests", Some("pnpm test")), ("builder", None)] {
            start(
                name,
                Some(ParentLink {
                    session: lead,
                    conversation_id: Some("conversation of lead".to_owned()),
                    name: name.to_owned(),
                    command: command.map(str::to_owned),
                    outlive: false,
                    can_start: false,
                    worktree: false,
                }),
            );
        }

        let store = store.lock().unwrap();
        let lost = records::reconcile_running(&store, &[]).unwrap();
        commands_lost(&store, &lost);
        let news = inbox::unseen(&store, lead, None).unwrap();
        assert_eq!(news.len(), 1, "{news:?}");
        assert_eq!(news[0].event, EventKind::Ended);
        assert_eq!(news[0].facts, lost_facts());
        assert!(
            news[0]
                .line()
                .starts_with("tests was cut off before it finished"),
            "{}",
            news[0].line()
        );
    }

    fn at(activity: Option<SessionActivity>) -> Observed<'static> {
        Observed {
            activity,
            waiting_for: None,
            message: None,
            report: None,
            reports_by_tool: true,
        }
    }

    fn kinds(seen: &Seen) -> Vec<EventKind> {
        seen.events.iter().map(|(kind, _)| *kind).collect()
    }

    #[test]
    fn a_turn_that_ends_with_no_report_is_a_turn_ended_event_and_one_that_reported_is_not() {
        let mut tracker = Tracker::default();
        assert!(tracker.observe(&at(Some(Busy))).events.is_empty());
        assert_eq!(
            kinds(&tracker.observe(&at(Some(Idle)))),
            [EventKind::TurnEnded]
        );

        // The next turn reports: the report is the event, the idle is not.
        assert!(tracker.observe(&at(Some(Busy))).turn_started);
        tracker.reported();
        assert!(tracker.observe(&at(Some(Idle))).events.is_empty());

        // And the turn after that has its own.
        tracker.observe(&at(Some(Busy)));
        assert_eq!(
            kinds(&tracker.observe(&at(Some(Idle)))),
            [EventKind::TurnEnded]
        );
    }

    #[test]
    fn a_turn_ends_when_the_child_goes_idle_after_working_or_after_a_dialog_with_or_without_a_report()
     {
        let mut tracker = Tracker::default();
        assert!(!tracker.observe(&at(Some(Idle))).turn_ended);
        assert!(!tracker.observe(&at(Some(Busy))).turn_ended);
        assert!(tracker.observe(&at(Some(Idle))).turn_ended);
        // A turn that reported ends all the same.
        tracker.observe(&at(Some(Busy)));
        tracker.reported();
        assert!(tracker.observe(&at(Some(Idle))).turn_ended);
        // A dialog that is answered and then leaves the child idle.
        tracker.observe(&at(Some(Waiting)));
        assert!(tracker.observe(&at(Some(Idle))).turn_ended);
        // Passes that change nothing end nothing.
        assert!(!tracker.observe(&at(Some(Idle))).turn_ended);
        // Nor does a background task that is done: the turn ended when the
        // child handed back.
        tracker.observe(&at(Some(Busy)));
        assert!(!tracker.observe(&at(Some(Shell))).turn_ended);
        assert!(!tracker.observe(&at(Some(Idle))).turn_ended);
    }

    #[test]
    fn a_session_is_at_rest_idle_or_with_a_background_task_running_since_its_status_began() {
        for (activity, rests) in [
            (Some(Idle), true),
            (Some(Shell), true),
            (Some(Busy), false),
            (Some(Waiting), false),
            (Some(SessionActivity::Error), false),
            (None, false),
        ] {
            assert_eq!(
                rest_since(activity, Some(7)),
                rests.then_some(7),
                "{activity:?}"
            );
            assert_eq!(rest_since(activity, None), None);
        }
    }

    #[test]
    fn a_report_made_before_the_pass_saw_the_turn_start_still_ends_that_turn() {
        let mut tracker = Tracker::default();
        tracker.reported();
        tracker.observe(&at(Some(Busy)));
        assert!(tracker.observe(&at(Some(Idle))).events.is_empty());
    }

    #[test]
    fn a_report_made_before_the_pass_saw_its_turn_start_stays_until_the_turn_after() {
        let mut tracker = Tracker::default();
        tracker.observe(&at(Some(Busy)));
        tracker.observe(&at(Some(Idle)));

        // The child begins a turn and reports in it, between two passes: the
        // pass that sees the turn begin does not take its report away.
        tracker.reported();
        assert!(!tracker.observe(&at(Some(Busy))).turn_started);
        tracker.observe(&at(Some(Idle)));

        // The turn after it does, as a turn whose report came later would.
        assert!(tracker.observe(&at(Some(Busy))).turn_started);
    }

    #[test]
    fn running_a_command_is_working_and_a_pass_that_changes_nothing_adds_nothing() {
        let mut tracker = Tracker::default();
        tracker.observe(&at(Some(Busy)));
        assert!(tracker.observe(&at(Some(Shell))).events.is_empty());
        assert!(tracker.observe(&at(Some(Shell))).events.is_empty());
        assert_eq!(
            kinds(&tracker.observe(&at(Some(Idle)))),
            [EventKind::TurnEnded]
        );
        assert!(tracker.observe(&at(Some(Idle))).events.is_empty());
        // Idle with no turn before it is not the end of one.
        let mut fresh = Tracker::default();
        assert!(fresh.observe(&at(Some(Idle))).events.is_empty());
    }

    #[test]
    fn waiting_is_needs_you_with_its_kind_once_per_wait() {
        let mut tracker = Tracker::default();
        tracker.observe(&at(Some(Busy)));
        let waiting = |waiting_for| Observed {
            waiting_for,
            ..at(Some(Waiting))
        };
        let seen = tracker.observe(&waiting(Some("permission prompt")));
        assert_eq!(
            seen.events,
            [(
                EventKind::NeedsYou,
                Facts {
                    state: Some("permission prompt".into()),
                    ..Facts::default()
                }
            )]
        );
        // Still waiting, on another sentence: not a new event.
        assert!(
            tracker
                .observe(&waiting(Some("approve Bash")))
                .events
                .is_empty()
        );
        // Answering is not news, and waiting again is.
        assert!(tracker.observe(&at(Some(Busy))).events.is_empty());
        let again = tracker.observe(&waiting(Some("approve Bash")));
        assert_eq!(again.events[0].1.detail.as_deref(), Some("approve Bash"));
        assert_eq!(again.events[0].1.state, None);
    }

    #[test]
    fn a_child_that_started_waiting_before_any_pass_still_gives_the_event_but_an_adopted_one_does_not()
     {
        let waiting = Observed {
            waiting_for: Some("question"),
            ..at(Some(Waiting))
        };
        assert_eq!(
            kinds(&Tracker::default().observe(&waiting)),
            [EventKind::NeedsYou]
        );
        let mut adopted = Tracker::baseline(&waiting);
        assert!(adopted.observe(&waiting).events.is_empty());
        assert_eq!(
            kinds(&adopted.observe(&at(Some(Busy)))),
            Vec::<EventKind>::new()
        );
    }

    #[test]
    fn a_program_that_reports_an_error_gives_an_error_event_with_its_message() {
        let mut tracker = Tracker::default();
        tracker.observe(&at(Some(Busy)));
        let seen = tracker.observe(&Observed {
            message: Some("the build broke"),
            ..at(Some(SessionActivity::Error))
        });
        assert_eq!(
            seen.events,
            [(
                EventKind::Error,
                Facts {
                    state: Some("program".into()),
                    detail: Some("the build broke".into()),
                    exit_code: None,
                }
            )]
        );
    }

    #[test]
    fn a_child_that_reports_working_or_idle_after_an_error_has_recovered_and_one_that_waits_has_not()
     {
        for (after, recovered) in [
            (Some(Busy), true),
            (Some(SessionActivity::Shell), true),
            (Some(SessionActivity::Idle), true),
            (Some(SessionActivity::Waiting), false),
            (None, false),
        ] {
            let mut tracker = Tracker::default();
            tracker.observe(&at(Some(Busy)));
            assert!(!tracker.observe(&at(Some(SessionActivity::Error))).recovered);
            assert_eq!(
                tracker.observe(&at(after)).recovered,
                recovered,
                "{after:?}"
            );
        }
        // Going from working to idle with no error before is no recovery.
        let mut tracker = Tracker::default();
        tracker.observe(&at(Some(Busy)));
        assert!(!tracker.observe(&at(Some(SessionActivity::Idle))).recovered);
    }

    fn done_report(since_ms: u64, message: &str) -> ReportedStatus {
        ReportedStatus {
            report: StatusReport {
                state: ReportState::Done,
                kind: None::<BlockedKind>,
                progress: None,
                id: String::new(),
                app: String::new(),
                title: String::new(),
                message: message.to_owned(),
            },
            since_ms,
        }
    }

    #[test]
    fn a_program_that_says_done_is_a_done_report_with_its_message_unless_the_agent_has_the_tool() {
        let report = done_report(10, "Wrote the file.");
        let mut tracker = Tracker::default();
        tracker.observe(&at(Some(Busy)));
        let heard = tracker.observe(&Observed {
            report: Some(&report),
            reports_by_tool: false,
            ..at(Some(Idle))
        });
        // One event, the report: the idle after it is not a turn ended.
        assert_eq!(
            heard.events,
            [(
                EventKind::Report,
                Facts {
                    state: Some("done".into()),
                    detail: Some("Wrote the file.".into()),
                    exit_code: None,
                }
            )]
        );
        // The same report seen again is not a second one.
        assert!(
            tracker
                .observe(&Observed {
                    report: Some(&report),
                    reports_by_tool: false,
                    ..at(Some(Idle))
                })
                .events
                .is_empty()
        );

        // An agent with agents_report reports there, not by its program.
        let mut with_tool = Tracker::default();
        with_tool.observe(&at(Some(Busy)));
        let heard = with_tool.observe(&Observed {
            report: Some(&report),
            reports_by_tool: true,
            ..at(Some(Idle))
        });
        assert_eq!(kinds(&heard), [EventKind::TurnEnded]);
    }

    #[test]
    fn a_new_turn_is_what_clears_a_childs_last_report() {
        let mut tracker = Tracker::default();
        assert!(tracker.observe(&at(Some(Busy))).turn_started);
        assert!(!tracker.observe(&at(Some(Shell))).turn_started);
        tracker.observe(&at(Some(Idle)));
        assert!(tracker.observe(&at(Some(Busy))).turn_started);
    }
}
