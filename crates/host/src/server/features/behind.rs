//! Which sessions at rest still have something they started running. Such a
//! session goes on by itself: it is handed back and not done, which is
//! [`SessionActivity::Shell`], and on screen Waiting.
//!
//! **One rule for every agent.** An agent that says it is idle is told as at
//! rest with work behind it while its own records say something of its runs,
//! by the same look as `session:tasks` ([`Running`]). What an agent does not
//! record changes nothing. An agent that says so itself is taken at its word.
//!
//! **A phone is told that a session finished once nothing it started runs**, a
//! session or command it started included. Clients draw those from the list of
//! sessions, so they change no activity here.
//!
//! **The end of the last one is not yet the end.** Many an agent takes a turn
//! on it, a moment later, so the rest stays as it was for [`SETTLE_MS`].
//!
//! Records are read only while an agent says it is idle, and from where the
//! last look ended.

use std::collections::{HashMap, HashSet};

use floti_protocol::channels::sessions::{SessionActivity, SessionActivityState, SessionsOverview};

use super::background::Running;
use super::conversations::source;
use crate::server::hosted::{ConversationSource, Hosted};
use crate::session::HostedView;

/// How long a session is not idle yet after the last thing it started ended.
const SETTLE_MS: u64 = 3_000;

/// A rest that has, or had, something running behind it.
struct Rest {
    /// When it began, as the agent says.
    since: Option<u64>,
    /// When something was last seen to run.
    ran_ms: u64,
}

/// Sessions at rest, from pass to pass.
#[derive(Default)]
struct Rests(HashMap<u64, Rest>);

impl Rests {
    /// Whether session `id`, at rest since `since`, still has work behind it at
    /// `now`, and since when it is what it is.
    fn look(&mut self, id: u64, since: Option<u64>, runs: bool, now: u64) -> (bool, Option<u64>) {
        if runs {
            self.0.insert(id, Rest { since, ran_ms: now });
            return (true, since);
        }
        match self.0.get(&id) {
            Some(rest) if rest.since == since => {
                if now.saturating_sub(rest.ran_ms) < SETTLE_MS {
                    (true, since)
                } else {
                    (false, Some(rest.ran_ms))
                }
            }
            _ => {
                self.0.remove(&id);
                (false, since)
            }
        }
    }

    /// Only the sessions `ids` are at rest.
    fn keep(&mut self, ids: &HashSet<u64>) {
        self.0.retain(|id, _| ids.contains(id));
    }
}

/// Reads one idle session's records.
struct Record {
    running: Running,
    /// When the rest it was last read in began.
    rest: Option<u64>,
}

impl Record {
    fn new(session: u64) -> Self {
        Self {
            running: Running::new(session),
            rest: None,
        }
    }

    /// Whether something runs at `now` in the session `source` tells of, at
    /// rest since `since`. An agent may begin its record with its first turn,
    /// so the record is searched for anew in each rest.
    fn runs(&mut self, source: ConversationSource, since: Option<u64>, now: u64) -> bool {
        if self.rest != since {
            self.rest = since;
            self.running.look_again();
        }
        let look = self.running.look(source, |_| None, now);
        look.tasks.is_some_and(|tasks| !tasks.is_empty())
    }
}

/// What runs behind the host's sessions, from pass to pass.
#[derive(Default)]
pub(super) struct Behind {
    records: HashMap<u64, Record>,
    rests: Rests,
    /// Those whose sessions and commands run, for the phones.
    over: Rests,
}

impl Behind {
    /// Tells each idle session whose records say something runs as at rest with
    /// work behind it, in `states` and in `overview`. Blocking.
    pub fn mark(
        &mut self,
        hosted: &Hosted,
        states: &mut [SessionActivityState],
        overview: &mut SessionsOverview,
        now: u64,
    ) {
        let records = &mut self.records;
        records.retain(|id, _| states.iter().any(|state| state.id == *id));
        mark_with(&mut self.rests, states, overview, now, |id, since| {
            let record = records.entry(id).or_insert_with(|| Record::new(id));
            source(hosted, id).is_ok_and(|source| record.runs(source, since, now))
        });
    }

    /// The idle sessions a session or command they started still keeps going.
    pub fn over(
        &mut self,
        views: &[HostedView],
        states: &[SessionActivityState],
        now: u64,
    ) -> HashSet<u64> {
        let over = going_on_under(views, states);
        let idle = idle_in(states);
        self.over.keep(&idle);
        idle.into_iter()
            .filter(|id| self.over.look(*id, None, over.contains(id), now).0)
            .collect()
    }
}

fn idle_in(states: &[SessionActivityState]) -> HashSet<u64> {
    states
        .iter()
        .filter(|state| state.activity == Some(SessionActivity::Idle))
        .map(|state| state.id)
        .collect()
}

fn mark_with(
    rests: &mut Rests,
    states: &mut [SessionActivityState],
    overview: &mut SessionsOverview,
    now: u64,
    mut runs: impl FnMut(u64, Option<u64>) -> bool,
) {
    let idle = idle_in(states);
    rests.keep(&idle);
    for state in states.iter_mut().filter(|state| idle.contains(&state.id)) {
        let mut listed = overview
            .sessions
            .iter_mut()
            .find(|listed| listed.host_session_id == Some(state.id));
        let said = listed.as_ref().and_then(|listed| listed.status_since_ms);
        let (behind, since) = rests.look(state.id, said, runs(state.id, said), now);
        if behind {
            state.activity = Some(SessionActivity::Shell);
        }
        if let Some(listed) = &mut listed {
            listed.activity = state.activity;
            listed.status_since_ms = since;
        }
    }
}

/// The sessions with something under them, at any depth, that goes on: a
/// command that runs, or a session that works, has work behind it or needs its
/// user. `pendingSessions` in core is the same rule, for what clients draw.
fn going_on_under(views: &[HostedView], states: &[SessionActivityState]) -> HashSet<u64> {
    let parents: HashMap<u64, Option<u64>> =
        views.iter().map(|view| (view.id, view.parent)).collect();
    let mut over = HashSet::new();
    for view in views {
        let activity = states
            .iter()
            .find(|state| state.id == view.id)
            .and_then(|state| state.activity);
        let goes_on = view.is_command
            || matches!(
                activity,
                Some(SessionActivity::Busy | SessionActivity::Shell | SessionActivity::Waiting)
            );
        let mut parent = view.parent.filter(|_| goes_on);
        while let Some(id) = parent.filter(|id| parents.contains_key(id)) {
            // One that is in has all above it in too.
            if !over.insert(id) {
                break;
            }
            parent = parents[&id];
        }
    }
    over
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use floti_protocol::BackendId;
    use floti_protocol::channels::sessions::LiveSession;
    use serde_json::json;

    use super::*;
    use crate::testkit::{FakeCodex, TestDirs};

    fn state(id: u64, activity: Option<SessionActivity>) -> SessionActivityState {
        SessionActivityState {
            id,
            activity,
            waiting_for: None,
            message: None,
            progress: None,
            doing: None,
            conversation_id: None,
            prompt: None,
        }
    }

    fn listed(id: u64, activity: Option<SessionActivity>, since: u64) -> LiveSession {
        LiveSession {
            host_session_id: Some(id),
            backend: BackendId::new("agent"),
            pid: 1,
            registered: true,
            cwd: None,
            name: None,
            activity,
            waiting_for: None,
            message: None,
            status_since_ms: Some(since),
            version: None,
            entrypoint: None,
            started_at_ms: None,
            conversation_id: None,
            background: None,
            key: None,
            shared_process: None,
            details_pending: None,
        }
    }

    /// What a pass at `now` tells of a session that says `activity` since
    /// `since`, with something running or not.
    fn told(
        rests: &mut Rests,
        (activity, since): (SessionActivity, u64),
        runs: bool,
        now: u64,
    ) -> (SessionActivity, u64) {
        let mut states = [state(1, Some(activity))];
        let mut overview = SessionsOverview {
            sessions: vec![listed(1, Some(activity), since)],
            read_at_ms: now,
        };
        mark_with(rests, &mut states, &mut overview, now, |_, _| runs);
        let listed = &overview.sessions[0];
        assert_eq!(listed.activity, states[0].activity, "both say the same");
        (states[0].activity.unwrap(), listed.status_since_ms.unwrap())
    }

    #[test]
    fn an_idle_session_waits_from_its_turns_end_until_its_last_task_has_ended() {
        use SessionActivity::{Busy, Idle, Shell};
        let rests = &mut Rests::default();
        assert_eq!(told(rests, (Busy, 5), true, 10), (Busy, 5));
        assert_eq!(told(rests, (Idle, 20), true, 30), (Shell, 20));
        assert_eq!(told(rests, (Idle, 20), true, 9_000), (Shell, 20));
        let settled = 9_000 + SETTLE_MS;
        assert_eq!(told(rests, (Idle, 20), false, settled - 1), (Shell, 20));
        assert_eq!(told(rests, (Idle, 20), false, settled), (Idle, 9_000));
        assert_eq!(told(rests, (Idle, 20), false, 99_000), (Idle, 9_000));
        // One it starts by a new turn.
        assert_eq!(
            told(rests, (Idle, 100_000), true, 100_001),
            (Shell, 100_000)
        );
    }

    #[test]
    fn a_turn_taken_on_the_end_of_a_task_leaves_nothing_of_the_rest_before() {
        use SessionActivity::{Busy, Idle, Shell};
        let rests = &mut Rests::default();
        assert_eq!(told(rests, (Idle, 20), true, 30), (Shell, 20));
        assert_eq!(told(rests, (Busy, 40), false, 40), (Busy, 40));
        assert_eq!(told(rests, (Idle, 50), false, 50), (Idle, 50));
        // Seen only by its end, between two passes.
        assert_eq!(told(rests, (Idle, 50), true, 60), (Shell, 50));
        assert_eq!(told(rests, (Idle, 70), false, 70), (Idle, 70));
    }

    #[test]
    fn a_record_that_a_first_turn_began_is_found_in_the_rest_after_it() {
        let dirs = TestDirs::new();
        let codex = FakeCodex::install(&dirs);
        let id = "4c095d00-3a1e-4d5c-80c3-4b31db8947ed";
        let day = codex.home().join("sessions/2026/12/27");
        std::fs::create_dir_all(&day).unwrap();
        let source = || ConversationSource {
            backend: Some(Arc::new(codex.backend())),
            conversation: Some(id.to_owned()),
            runs_since: Some(1),
            launched: Default::default(),
            readings: Arc::default(),
        };
        let mut record = Record::new(1);
        assert!(!record.runs(source(), Some(10), 11), "nothing was said yet");

        let line = |payload: serde_json::Value| json!({ "timestamp": "2026-12-27T22:42:01.320Z", "type": "response_item", "payload": payload });
        let lines = [
            line(
                json!({ "type": "custom_tool_call", "name": "exec", "call_id": "one", "input": "x" }),
            ),
            line(json!({
                "type": "custom_tool_call_output", "call_id": "one",
                "output": [{ "type": "input_text", "text": "Script running with cell ID 1\nWall time 1.0 seconds\nOutput:\n" }],
            })),
        ];
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let file = day.join(format!("rollout-2026-12-27T15-41-06-{id}.jsonl"));
        std::fs::write(file, text).unwrap();
        assert!(record.runs(source(), Some(20), 21));
    }

    fn view(id: u64, parent: Option<u64>, is_command: bool) -> HostedView {
        HostedView {
            id,
            parent,
            is_command,
            backend: BackendId::new("agent"),
            pty_pid: 1,
            conversation_id: None,
            cwd: String::new(),
            label: String::new(),
            started_at_ms: None,
            report: None,
            hook: None,
            reports_first: false,
        }
    }

    #[test]
    fn what_goes_on_under_a_session_keeps_all_above_it_from_being_done() {
        use SessionActivity::{Busy, Error, Idle, Shell, Waiting};
        let views = [
            view(1, None, false),
            view(2, Some(1), false),
            view(3, Some(2), false),
        ];
        let idle = |child: Option<SessionActivity>| {
            let states = [state(1, Some(Idle)), state(2, Some(Idle)), state(3, child)];
            let mut over: Vec<u64> = Behind::default()
                .over(&views, &states, 0)
                .into_iter()
                .collect();
            over.sort_unstable();
            over
        };
        for activity in [Busy, Shell, Waiting] {
            assert_eq!(idle(Some(activity)), [1, 2], "{activity:?}");
        }
        for activity in [Some(Idle), Some(Error), None] {
            assert!(idle(activity).is_empty(), "{activity:?}");
        }
        let views = [view(1, None, false), view(2, Some(1), true)];
        let states = [state(1, Some(Idle)), state(2, None)];
        let mut behind = Behind::default();
        assert!(behind.over(&views, &states, 10).contains(&1), "a command");
        let ended = &views[..1];
        assert!(!behind.over(ended, &states[..1], 9 + SETTLE_MS).is_empty());
        assert!(behind.over(ended, &states[..1], 10 + SETTLE_MS).is_empty());
    }
}
