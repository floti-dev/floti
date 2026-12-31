//! What the host's sessions are doing, and every live agent session on the
//! machine, from the source each backend names (its own records, or the
//! record `floti hook` writes into the session's launch folder), or else from
//! the OSC 7501 reports a session's program writes.
//!
//! One pass joins each hosted session to its backend's records
//! ([`join_record`]) and lists every record nobody claimed as a session the
//! host does not run. A backend's own record, or the hook's for a backend
//! whose status comes from the hook, wins wherever it says what the session
//! is doing, and its conversation id is the session's. A hosted session with
//! neither, or one that says nothing, takes the latest report its program
//! wrote, as its backend reads it
//! ([`crate::agent::AgentBackend::read_status_report`]); with none it is still listed, with no
//! activity: it is running, the host holds its pid, and it may simply not
//! have registered yet. Its activity is never a stale answer: no record and
//! no report means none, and a hook's record whose agent has gone is not
//! given to a pass at all.
//!
//! The process a session's records came from is pinned once found and
//! followed after, so a cleared conversation, which gets a new id in the same
//! process, stays joined. The pin goes when the session does, so a pid the
//! machine reuses is never picked up by a session that has ended.
//!
//! A record kept in a process the agent shares between its sessions (Codex's
//! server) outlives the session: Codex holds a thread for about a minute
//! after its TUI ends. The conversations hosted sessions were in are
//! remembered, so such a record is never listed as a session started
//! elsewhere once its hosted session has ended. One is forgotten when its
//! agent lets it go, or [`FORGET_UNSEEN_MS`] after its session ended where
//! no record of it was ever read.
//!
//! A backend whose status is its own reports keeps no status in a record of
//! its own process (Antigravity's presence lock): such a record says only
//! that the session is live. A hosted session claims its own, so it is not
//! listed again as started elsewhere, and reads as before.

use std::collections::{HashMap, HashSet};

use floti_protocol::channels::sessions::{LiveSession, SessionActivityState, SessionsOverview};
use floti_protocol::{BackendId, Knowable};

use floti_protocol::channels::sessions::{SessionActivity, TerminalReport};

use super::report::{ReportState, ReportedStatus};
use crate::agent::launch_folder::{HookState, HookStatus};
use crate::agent::{LiveRecord, RecordJoin, RecordPin, join_record};

/// One hosted session, as a pass sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedView {
    /// Its row id.
    pub id: u64,
    /// The session that started it.
    pub parent: Option<u64>,
    /// A command a session runs, not an agent.
    pub is_command: bool,
    pub backend: BackendId,
    /// The pid of the program its pty runs.
    pub pty_pid: u32,
    /// The conversation it is known to be in.
    pub conversation_id: Option<String>,
    pub cwd: String,
    /// What it is called.
    pub label: String,
    pub started_at_ms: Option<u64>,
    /// What its program last reported about itself (OSC 7501), as its backend
    /// reads it.
    pub report: Option<ReportedStatus>,
    /// What `floti hook` last wrote into its launch folder, for a backend
    /// whose status comes from the hook, or whose hook names its
    /// conversation, while the agent it names runs.
    pub hook: Option<HookStatus>,
    /// Whether its program's own reports say what it is doing ahead of the
    /// hook's record: an agent that writes OSC 7501 itself, whose hook's
    /// record names its conversation and says its state only until the
    /// agent has reported anything.
    pub reports_first: bool,
}

/// What a session is doing, from whichever source says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Status {
    activity: Option<SessionActivity>,
    waiting_for: Option<String>,
    message: Option<String>,
    /// How far a busy program says it is, 0 to 100.
    progress: Option<u8>,
    since_ms: Option<u64>,
}

impl Status {
    /// What a backend's record says, when it says anything.
    fn of_record(record: &LiveRecord) -> Option<Self> {
        record.activity.map(|activity| Self {
            activity: Some(activity),
            waiting_for: record.waiting_for.clone(),
            message: None,
            progress: None,
            since_ms: record.status_since_ms,
        })
    }

    /// What a program's report says: working is busy, idle and done are
    /// idle, blocked is waiting on its kind (or on what its message says
    /// when it gave none), and error is error, with its message. How far it is
    /// stands only while it works.
    fn of_report(status: &ReportedStatus) -> Self {
        let report = &status.report;
        let said = || Some(report.message.clone()).filter(|message| !message.is_empty());
        let (activity, waiting_for, message) = match report.state {
            ReportState::Working => (SessionActivity::Busy, None, None),
            ReportState::Idle | ReportState::Done => (SessionActivity::Idle, None, None),
            ReportState::Blocked => (
                SessionActivity::Waiting,
                report
                    .kind
                    .map(|kind| kind.words().to_owned())
                    .or_else(said),
                None,
            ),
            ReportState::Error => (SessionActivity::Error, None, said()),
            // A clear is never kept.
            ReportState::Clear => return Self::default(),
        };
        Self {
            activity: Some(activity),
            waiting_for,
            message,
            progress: report
                .progress
                .filter(|_| report.state == ReportState::Working),
            since_ms: Some(status.since_ms),
        }
    }

    /// What the hook's record says: working is busy, idle is idle, blocked
    /// is waiting on its kind, and error is error, with its message.
    fn of_hook(status: &HookStatus) -> Self {
        let (activity, waiting_for, message) = match &status.state {
            HookState::Working => (SessionActivity::Busy, None, None),
            HookState::Idle => (SessionActivity::Idle, None, None),
            HookState::Blocked(kind) => (
                SessionActivity::Waiting,
                Some(kind.words().to_owned()),
                None,
            ),
            HookState::Error(message) => (SessionActivity::Error, None, message.clone()),
        };
        Self {
            activity: Some(activity),
            waiting_for,
            message,
            progress: None,
            since_ms: Some(status.at_ms),
        }
    }

    /// The record's status where it has one, then the hook's, or else the
    /// report's; with `reports_first`, the report's before the hook's. Such an
    /// agent may report a turn that failed as a rest like any other, so an
    /// error the hook wrote stands while the report is of a rest: the turn after
    /// it writes over it. A backend has one source, so a session has a record
    /// or a hook's record, never both.
    fn of(
        record: Option<&LiveRecord>,
        hook: Option<&HookStatus>,
        report: Option<&ReportedStatus>,
        reports_first: bool,
    ) -> Self {
        let hook = || hook.map(Self::of_hook);
        let report = || report.map(Self::of_report);
        let found = record.and_then(Self::of_record);
        if reports_first {
            let failed = hook().filter(|status| status.activity == Some(SessionActivity::Error));
            let report = report();
            let rests = report
                .as_ref()
                .is_some_and(|status| status.activity == Some(SessionActivity::Idle));
            found.or(failed.filter(|_| rests)).or(report).or_else(hook)
        } else {
            found.or_else(hook).or_else(report)
        }
        .unwrap_or_default()
    }
}

/// What a program's own report (OSC 7501) says it is doing, as a pass reads
/// it, or `None` for a clear.
pub fn activity_of_report(status: &ReportedStatus) -> Option<SessionActivity> {
    Status::of_report(status).activity
}

/// What a program in a plain terminal reports, as the list of terminals has
/// it, or `None` for a clear.
pub(super) fn terminal_report(status: &ReportedStatus) -> Option<TerminalReport> {
    let said = Status::of_report(status);
    Some(TerminalReport {
        activity: said.activity?,
        progress: said.progress,
        waiting_for: said.waiting_for,
        message: said.message,
        since_ms: status.since_ms,
    })
}

/// What one pass found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityPass {
    /// Each hosted session's activity, in the order given. A pass reads no
    /// prompt: the host adds the one a session has open.
    pub states: Vec<SessionActivityState>,
    /// Every live session on the machine, hosted first.
    pub overview: SessionsOverview,
    /// Hosted sessions whose records name a conversation other than the one
    /// they were known to be in, with that conversation.
    pub moved: Vec<(u64, String)>,
}

/// How long a conversation a hosted session was in is remembered after the
/// session ends, where no record of it was ever read.
pub const FORGET_UNSEEN_MS: u64 = 10 * 60 * 1000;

/// A conversation a hosted session was in.
#[derive(Debug, Clone, Copy)]
struct HostedThread {
    /// When a hosted session was last seen in it.
    hosted_at_ms: u64,
    /// Whether a record of it in a shared process has been read.
    seen: bool,
}

/// Joins passes over time: the pins, and the conversations hosted sessions
/// were in, live here.
#[derive(Debug, Default)]
pub struct ActivityTracker {
    pins: HashMap<u64, RecordPin>,
    hosted_threads: HashMap<(BackendId, String), HostedThread>,
}

impl ActivityTracker {
    /// One pass over `hosted`, with each backend's records as `registries`
    /// read them at `read_at_ms`. A backend missing from `registries`, or
    /// answering Unknown, has nothing to join to.
    pub fn pass(
        &mut self,
        hosted: &[HostedView],
        registries: &[(BackendId, Knowable<Vec<LiveRecord>>)],
        read_at_ms: u64,
    ) -> ActivityPass {
        let records_of = |backend: &BackendId| -> &[LiveRecord] {
            registries
                .iter()
                .find(|(id, _)| id == backend)
                .and_then(|(_, records)| match records {
                    Knowable::Known(records) => Some(records.as_slice()),
                    Knowable::Unknown => None,
                })
                .unwrap_or(&[])
        };

        let mut states = Vec::with_capacity(hosted.len());
        let mut listed = Vec::new();
        let mut moved = Vec::new();
        let mut claimed: HashSet<(&BackendId, &str)> = HashSet::new();
        for session in hosted {
            let records = records_of(&session.backend);
            // A record its agent keeps of this session in a process it shares
            // is this session's, not one started elsewhere: it is claimed,
            // and says nothing of the session's status or pid.
            let hooked_conversation = session
                .hook
                .as_ref()
                .and_then(|hook| hook.conversation_id.as_ref());
            for record in records.iter().filter(|record| {
                record.shared_process
                    && record.conversation_id.as_ref().is_some_and(|id| {
                        session.conversation_id.as_ref() == Some(id)
                            || hooked_conversation == Some(id)
                    })
            }) {
                claimed.insert((&session.backend, record.file.as_str()));
            }
            for conversation in session.conversation_id.iter().chain(hooked_conversation) {
                self.hosted_threads
                    .entry((session.backend.clone(), conversation.clone()))
                    .and_modify(|thread| thread.hosted_at_ms = read_at_ms)
                    .or_insert(HostedThread {
                        hosted_at_ms: read_at_ms,
                        seen: false,
                    });
            }
            let found = join_record(
                records,
                &RecordJoin {
                    conversation_id: session.conversation_id.clone(),
                    pty_pid: Some(session.pty_pid),
                    pinned: self.pins.get(&session.id).cloned(),
                    started_at_ms: session.started_at_ms,
                },
            );
            // An agent that reports its own status keeps no status in its
            // records (Antigravity's presence lock): its own record is
            // claimed and pinned, and the session reads as its reports and
            // hook say, its conversation the hook's.
            let found = match found {
                Some(record) if session.reports_first => {
                    claimed.insert((&session.backend, record.file.as_str()));
                    self.pins.insert(
                        session.id,
                        RecordPin {
                            pid: record.pid,
                            proc_start: record.proc_start.clone(),
                        },
                    );
                    None
                }
                found => found,
            };
            let Some(found) = found else {
                let hook = session.hook.as_ref();
                let status = Status::of(None, hook, session.report.as_ref(), session.reports_first);
                // The hook's record names the conversation the agent is in,
                // as a backend's own record does.
                let hooked = hook.and_then(|hook| hook.conversation_id.clone());
                if let Some(conversation) = &hooked
                    && session.conversation_id.as_ref() != Some(conversation)
                {
                    moved.push((session.id, conversation.clone()));
                }
                let pid = hook
                    .and_then(|hook| hook.agent_pid)
                    .unwrap_or(session.pty_pid);
                states.push(SessionActivityState {
                    id: session.id,
                    activity: status.activity,
                    waiting_for: status.waiting_for.clone(),
                    message: status.message.clone(),
                    progress: status.progress,
                    doing: None,
                    conversation_id: hooked.clone(),
                    prompt: None,
                });
                listed.push(LiveSession {
                    host_session_id: Some(session.id),
                    backend: session.backend.clone(),
                    pid,
                    registered: hook.is_some(),
                    cwd: Some(session.cwd.clone()),
                    name: Some(session.label.clone()),
                    activity: status.activity,
                    waiting_for: status.waiting_for,
                    message: status.message,
                    // No backend record: the hook's or a report's status is
                    // the one to time from.
                    status_since_ms: status.since_ms,
                    version: None,
                    entrypoint: None,
                    started_at_ms: session.started_at_ms,
                    conversation_id: hooked.or_else(|| session.conversation_id.clone()),
                    // The host runs none of its sessions in the background.
                    background: None,
                    key: Some(pid.to_string()),
                    shared_process: None,
                    details_pending: None,
                });
                continue;
            };
            claimed.insert((&session.backend, found.file.as_str()));
            self.pins.insert(
                session.id,
                RecordPin {
                    pid: found.pid,
                    proc_start: found.proc_start.clone(),
                },
            );
            if let Some(conversation) = &found.conversation_id
                && session.conversation_id.as_ref() != Some(conversation)
            {
                moved.push((session.id, conversation.clone()));
            }
            let status = Status::of(Some(found), None, session.report.as_ref(), false);
            states.push(SessionActivityState {
                id: session.id,
                activity: status.activity,
                waiting_for: status.waiting_for.clone(),
                message: status.message.clone(),
                progress: status.progress,
                doing: None,
                conversation_id: found.conversation_id.clone(),
                prompt: None,
            });
            listed.push(LiveSession {
                host_session_id: Some(session.id),
                backend: session.backend.clone(),
                pid: found.pid,
                registered: true,
                // The host's own row for both: the folder it launched into
                // and the name it has are what a user acts on.
                cwd: Some(session.cwd.clone()),
                name: Some(session.label.clone()),
                activity: status.activity,
                waiting_for: status.waiting_for,
                message: status.message,
                status_since_ms: status.since_ms.or(found.status_since_ms),
                version: found.version.clone(),
                entrypoint: found.entrypoint.clone(),
                started_at_ms: found.started_at_ms.or(session.started_at_ms),
                conversation_id: found.conversation_id.clone(),
                background: None,
                key: Some(found.key.clone()),
                shared_process: None,
                details_pending: None,
            });
        }

        for (backend, records) in registries {
            let Knowable::Known(records) = records else {
                continue;
            };
            for record in records {
                if claimed.contains(&(backend, record.file.as_str())) {
                    continue;
                }
                if record.shared_process
                    && let Some(conversation) = &record.conversation_id
                    && self
                        .hosted_threads
                        .contains_key(&(backend.clone(), conversation.clone()))
                {
                    continue;
                }
                listed.push(LiveSession {
                    host_session_id: None,
                    backend: backend.clone(),
                    pid: record.pid,
                    registered: true,
                    cwd: record.cwd.clone(),
                    name: record.name.clone(),
                    activity: record.activity,
                    waiting_for: record.waiting_for.clone(),
                    message: None,
                    status_since_ms: record.status_since_ms,
                    version: record.version.clone(),
                    entrypoint: record.entrypoint.clone(),
                    started_at_ms: record.started_at_ms,
                    conversation_id: record.conversation_id.clone(),
                    background: record.background.clone(),
                    key: Some(record.key.clone()),
                    shared_process: record.shared_process.then_some(true),
                    details_pending: record.details_pending.then_some(true),
                });
            }
        }

        // Hosted first, then by start time, pid and key, so the order holds
        // from one pass to the next whatever order the folder listed in.
        listed.sort_by(|a, b| {
            (
                a.host_session_id.is_none(),
                a.started_at_ms.unwrap_or(0),
                a.pid,
                &a.key,
            )
                .cmp(&(
                    b.host_session_id.is_none(),
                    b.started_at_ms.unwrap_or(0),
                    b.pid,
                    &b.key,
                ))
        });
        let ids: HashSet<u64> = hosted.iter().map(|session| session.id).collect();
        self.pins.retain(|id, _| ids.contains(id));
        self.forget_let_go(hosted, registries, read_at_ms);
        ActivityPass {
            states,
            overview: SessionsOverview {
                sessions: listed,
                read_at_ms,
            },
            moved,
        }
    }
}

impl ActivityTracker {
    /// Marks each remembered conversation a shared record still holds as
    /// seen, and forgets one its agent has let go: seen before and in no
    /// record now, or never seen and its session long ended. One a hosted
    /// session is in this pass is kept.
    fn forget_let_go(
        &mut self,
        hosted: &[HostedView],
        registries: &[(BackendId, Knowable<Vec<LiveRecord>>)],
        read_at_ms: u64,
    ) {
        let hosted_now = |backend: &BackendId, conversation: &String| {
            hosted.iter().any(|session| {
                &session.backend == backend
                    && (session.conversation_id.as_ref() == Some(conversation)
                        || session
                            .hook
                            .as_ref()
                            .and_then(|hook| hook.conversation_id.as_ref())
                            == Some(conversation))
            })
        };
        self.hosted_threads
            .retain(|(backend, conversation), thread| {
                let records = registries
                    .iter()
                    .find(|(id, _)| id == backend)
                    .map(|(_, records)| records);
                let held = match records {
                    Some(Knowable::Known(records)) => Some(records.iter().any(|record| {
                        record.shared_process
                            && record.conversation_id.as_ref() == Some(conversation)
                    })),
                    Some(Knowable::Unknown) | None => None,
                };
                if held == Some(true) {
                    thread.seen = true;
                }
                if hosted_now(backend, conversation) {
                    return true;
                }
                let let_go = thread.seen && held == Some(false);
                let long_ended = read_at_ms.saturating_sub(thread.hosted_at_ms) > FORGET_UNSEEN_MS;
                !(let_go || (!thread.seen && long_ended))
            });
    }
}

#[cfg(test)]
mod tests {
    use super::super::report::{BlockedKind, MAX_MESSAGE_CHARS, ProgramStatus, StatusReport};
    use super::*;

    fn claude() -> BackendId {
        BackendId::claude_code()
    }

    fn record(
        file: &str,
        pid: u32,
        conversation: &str,
        activity: Option<SessionActivity>,
    ) -> LiveRecord {
        LiveRecord {
            file: file.into(),
            key: pid.to_string(),
            pid,
            shared_process: false,
            details_pending: false,
            proc_start: Some(format!("start-{pid}")),
            conversation_id: Some(conversation.into()),
            cwd: Some(format!("C:/elsewhere/{pid}")),
            name: Some(format!("outside {pid}")),
            version: Some("2.1.238".into()),
            entrypoint: Some("cli".into()),
            started_at_ms: Some(u64::from(pid)),
            activity,
            waiting_for: None,
            status_since_ms: Some(5),
            background: None,
        }
    }

    fn hosted(id: u64, pty_pid: u32, conversation: &str) -> HostedView {
        HostedView {
            id,
            parent: None,
            is_command: false,
            backend: claude(),
            pty_pid,
            conversation_id: Some(conversation.into()),
            cwd: format!("C:/work/{id}"),
            label: format!("tab {id}"),
            started_at_ms: Some(1),
            report: None,
            hook: None,
            reports_first: false,
        }
    }

    fn reported(state: ReportState, kind: Option<BlockedKind>, message: &str) -> ReportedStatus {
        ReportedStatus {
            report: StatusReport {
                state,
                kind,
                progress: None,
                id: String::new(),
                app: "tool".into(),
                title: String::new(),
                message: message.into(),
            },
            since_ms: 42,
        }
    }

    /// A hosted session no backend keeps records for, whose program reported.
    fn plain(id: u64, report: ReportedStatus) -> HostedView {
        HostedView {
            backend: BackendId::new("plain-cli"),
            report: Some(report),
            ..hosted(id, 700, "c-none")
        }
    }

    #[test]
    fn a_backends_own_record_wins_over_what_its_program_reports() {
        let mut tracker = ActivityTracker::default();
        let session = HostedView {
            report: Some(reported(ReportState::Error, None, "it broke")),
            ..hosted(7, 4068, "c-1")
        };
        let busy = record("4068.json", 4068, "c-1", Some(SessionActivity::Busy));
        let pass = tracker.pass(&[session], &[(claude(), Knowable::Known(vec![busy]))], 1);
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Busy));
        assert_eq!(pass.states[0].message, None);
        let listed = &pass.overview.sessions[0];
        assert_eq!(listed.activity, Some(SessionActivity::Busy));
        assert_eq!(listed.message, None);
        assert_eq!(listed.status_since_ms, Some(5), "the record's time");
    }

    #[test]
    fn a_report_is_used_where_the_record_has_no_status() {
        let mut tracker = ActivityTracker::default();
        let session = HostedView {
            report: Some(reported(ReportState::Working, None, "")),
            ..hosted(7, 4068, "c-1")
        };
        let silent = record("4068.json", 4068, "c-1", None);
        let pass = tracker.pass(&[session], &[(claude(), Knowable::Known(vec![silent]))], 1);
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Busy));
        assert!(pass.overview.sessions[0].registered);
        assert_eq!(pass.overview.sessions[0].status_since_ms, Some(42));
    }

    #[test]
    fn with_no_record_a_report_says_working_idle_needs_you_or_error() {
        use SessionActivity::{Busy, Error, Idle, Waiting};
        let cases = [
            (reported(ReportState::Working, None, ""), Busy, None, None),
            (reported(ReportState::Idle, None, ""), Idle, None, None),
            (
                reported(ReportState::Done, None, "all done"),
                Idle,
                None,
                None,
            ),
            (
                reported(
                    ReportState::Blocked,
                    Some(BlockedKind::Permission),
                    "Apply?",
                ),
                Waiting,
                Some("permission prompt"),
                None,
            ),
            (
                reported(ReportState::Blocked, Some(BlockedKind::Question), ""),
                Waiting,
                Some("question"),
                None,
            ),
            (
                reported(ReportState::Blocked, Some(BlockedKind::Auth), ""),
                Waiting,
                Some("sign-in"),
                None,
            ),
            (
                reported(ReportState::Blocked, None, "Pick a branch"),
                Waiting,
                Some("Pick a branch"),
                None,
            ),
            (
                reported(ReportState::Error, None, "build failed"),
                Error,
                None,
                Some("build failed"),
            ),
            (reported(ReportState::Error, None, ""), Error, None, None),
        ];
        for (report, activity, waiting_for, message) in cases {
            let mut tracker = ActivityTracker::default();
            let pass = tracker.pass(&[plain(3, report.clone())], &[], 9);
            let state = &pass.states[0];
            assert_eq!(state.activity, Some(activity), "{report:?}");
            assert_eq!(state.waiting_for.as_deref(), waiting_for, "{report:?}");
            assert_eq!(state.message.as_deref(), message, "{report:?}");
            let listed = &pass.overview.sessions[0];
            assert!(!listed.registered);
            assert_eq!(listed.activity, Some(activity));
            assert_eq!(listed.message.as_deref(), message);
            assert_eq!(listed.status_since_ms, Some(42));
        }
    }

    #[test]
    fn how_far_a_program_says_it_is_reaches_the_pass_only_while_it_works() {
        for (state, progress) in [("working", Some(40)), ("blocked", None)] {
            let mut status = ProgramStatus::default();
            let bytes = format!("\x1b]7501;state={state}:progress=40\x07");
            status.feed(bytes.as_bytes(), 1);
            let report = status.current().cloned().unwrap();
            assert_eq!(terminal_report(&report).unwrap().progress, progress);
            let mut tracker = ActivityTracker::default();
            let pass = tracker.pass(&[plain(3, report)], &[], 9);
            assert_eq!(pass.states[0].progress, progress, "{state}");
        }
    }

    #[test]
    fn a_reported_message_reaches_the_pass_cut_to_two_hundred_characters() {
        use base64::Engine;
        let long = "x".repeat(MAX_MESSAGE_CHARS * 2);
        let bytes = format!(
            "\x1b]7501;state=error:msg={}\x07",
            base64::engine::general_purpose::STANDARD.encode(&long)
        );
        let mut status = ProgramStatus::default();
        status.feed(bytes.as_bytes(), 1);
        let report = status.current().cloned().unwrap();
        let mut tracker = ActivityTracker::default();
        let pass = tracker.pass(&[plain(3, report)], &[], 9);
        let message = pass.states[0].message.clone().unwrap();
        assert_eq!(message, "x".repeat(MAX_MESSAGE_CHARS));
    }

    /// A hosted session of a backend whose status comes from the hook.
    fn hooked(id: u64, state: HookState, report: Option<ReportedStatus>) -> HostedView {
        HostedView {
            backend: BackendId::new("other-agent"),
            report,
            hook: Some(HookStatus {
                state,
                conversation_id: Some("c-hook".into()),
                conversation_file: None,
                agent_pid: Some(5120),
                mode: None,
                at_ms: 77,
            }),
            ..hosted(id, 700, "c-launched")
        }
    }

    #[test]
    fn the_hooks_record_says_working_idle_needs_you_or_error() {
        use super::super::report::BlockedKind;
        use SessionActivity::{Busy, Error, Idle, Waiting};
        let cases = [
            (HookState::Working, Busy, None, None),
            (HookState::Idle, Idle, None, None),
            (
                HookState::Blocked(BlockedKind::Permission),
                Waiting,
                Some("permission prompt"),
                None,
            ),
            (
                HookState::Blocked(BlockedKind::Question),
                Waiting,
                Some("question"),
                None,
            ),
            (
                HookState::Blocked(BlockedKind::Auth),
                Waiting,
                Some("sign-in"),
                None,
            ),
            (
                HookState::Error(Some("it broke".into())),
                Error,
                None,
                Some("it broke"),
            ),
        ];
        for (state, activity, waiting_for, message) in cases {
            let mut tracker = ActivityTracker::default();
            let pass = tracker.pass(&[hooked(3, state.clone(), None)], &[], 9);
            let found = &pass.states[0];
            assert_eq!(found.activity, Some(activity), "{state:?}");
            assert_eq!(found.waiting_for.as_deref(), waiting_for, "{state:?}");
            assert_eq!(found.message.as_deref(), message, "{state:?}");
            assert_eq!(found.conversation_id.as_deref(), Some("c-hook"));
            let listed = &pass.overview.sessions[0];
            assert!(listed.registered, "the hook's record registers it");
            assert_eq!(listed.pid, 5120, "the agent's own process");
            assert_eq!(listed.activity, Some(activity));
            assert_eq!(listed.status_since_ms, Some(77), "the hook's time");
            assert_eq!(listed.conversation_id.as_deref(), Some("c-hook"));
            assert_eq!(pass.moved, [(3, "c-hook".to_owned())]);
        }
    }

    #[test]
    fn the_hooks_record_wins_over_a_report_which_fills_in_only_while_there_is_none() {
        let report = reported(ReportState::Error, None, "a report");
        let mut tracker = ActivityTracker::default();
        let pass = tracker.pass(
            &[hooked(3, HookState::Working, Some(report.clone()))],
            &[],
            9,
        );
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Busy));
        assert_eq!(pass.states[0].message, None);

        let unhooked = HostedView {
            hook: None,
            ..hooked(3, HookState::Working, Some(report))
        };
        let pass = tracker.pass(&[unhooked], &[], 10);
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Error));
        assert_eq!(pass.states[0].message.as_deref(), Some("a report"));
        assert_eq!(pass.states[0].conversation_id, None);
        let listed = &pass.overview.sessions[0];
        assert!(!listed.registered);
        assert_eq!(listed.pid, 700, "the pty's process");
        assert_eq!(listed.conversation_id.as_deref(), Some("c-launched"));
        assert!(pass.moved.is_empty());
    }

    #[test]
    fn an_agent_that_reports_itself_is_what_it_reports_with_the_hooks_conversation() {
        let blocked = reported(ReportState::Blocked, Some(BlockedKind::Permission), "");
        let session = |report: Option<ReportedStatus>| HostedView {
            reports_first: true,
            ..hooked(3, HookState::Idle, report)
        };
        let mut tracker = ActivityTracker::default();
        let pass = tracker.pass(&[session(Some(blocked))], &[], 9);
        let found = &pass.states[0];
        assert_eq!(found.activity, Some(SessionActivity::Waiting));
        assert_eq!(found.waiting_for.as_deref(), Some("permission prompt"));
        assert_eq!(found.conversation_id.as_deref(), Some("c-hook"));
        assert_eq!(pass.overview.sessions[0].pid, 5120);
        assert_eq!(pass.moved, [(3, "c-hook".to_owned())]);

        // Before it has reported anything, the hook's record says.
        let pass = tracker.pass(&[session(None)], &[], 10);
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Idle));

        // A turn that failed is a rest in its reports, until the next one.
        for (state, activity) in [
            (ReportState::Idle, SessionActivity::Error),
            (ReportState::Working, SessionActivity::Busy),
        ] {
            let failed = HostedView {
                reports_first: true,
                ..hooked(
                    3,
                    HookState::Error(Some("no credit".into())),
                    Some(reported(state, None, "")),
                )
            };
            let found = &tracker.pass(&[failed], &[], 11).states[0];
            assert_eq!(found.activity, Some(activity));
            let said = found.message.as_deref();
            assert_eq!(said == Some("no credit"), state == ReportState::Idle);
        }
    }

    /// A record held by a process the agent shares between its sessions.
    fn shared(thread: &str, details_pending: bool) -> LiveRecord {
        LiveRecord {
            file: format!("{thread}.lock"),
            key: thread.into(),
            shared_process: true,
            details_pending,
            conversation_id: Some(thread.into()),
            name: None,
            version: None,
            entrypoint: None,
            status_since_ms: None,
            cwd: (!details_pending).then(|| "C:/elsewhere/thread".to_owned()),
            ..record("unused", 5300, thread, None)
        }
    }

    #[test]
    fn a_shared_process_record_is_claimed_by_its_hosted_session_and_never_joined() {
        let other = BackendId::new("other-agent");
        // The hosted session's own thread (named by its hook), one started
        // elsewhere, and one started elsewhere with no first message yet.
        let registry = vec![
            shared("c-hook", false),
            shared("t-outside", false),
            shared("t-fresh", true),
        ];
        let session = HostedView {
            reports_first: true,
            ..hooked(3, HookState::Idle, None)
        };
        let pass = ActivityTracker::default().pass(
            &[session],
            &[(other.clone(), Knowable::Known(registry))],
            9,
        );
        let sessions = &pass.overview.sessions;
        assert_eq!(sessions.len(), 3, "{sessions:?}");

        // The hosted one keeps its own pid and the hook's status: the shared
        // process says nothing of it.
        let hosted = &sessions[0];
        assert_eq!(hosted.host_session_id, Some(3));
        assert_eq!(hosted.pid, 5120);
        assert_eq!(hosted.key.as_deref(), Some("5120"));
        assert_eq!(hosted.shared_process, None);
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Idle));

        let outside: Vec<_> = sessions[1..].iter().collect();
        let keys: Vec<_> = outside.iter().map(|s| s.key.as_deref()).collect();
        assert_eq!(
            keys,
            [Some("t-fresh"), Some("t-outside")],
            "by key at one pid"
        );
        for session in &outside {
            assert_eq!(session.host_session_id, None);
            assert_eq!(session.backend, other);
            assert_eq!(session.pid, 5300);
            assert_eq!(session.shared_process, Some(true));
            assert_eq!(session.activity, None);
        }
        assert_eq!(outside[0].details_pending, Some(true));
        assert_eq!(outside[0].cwd, None);
        assert_eq!(outside[1].details_pending, None);
        assert_eq!(outside[1].cwd.as_deref(), Some("C:/elsewhere/thread"));
    }

    #[test]
    fn a_hosted_session_that_reports_itself_claims_its_own_record_and_reads_as_its_reports() {
        let other = BackendId::new("other-agent");
        // Presence records of the agent's own processes: the hosted session's
        // (at its pty's pid, before any prompt, in a conversation of its own
        // id) and one started elsewhere.
        let presence = |pid: u32, id: &str| LiveRecord {
            file: format!("{id}.lock"),
            key: id.into(),
            cwd: None,
            name: None,
            version: None,
            entrypoint: None,
            status_since_ms: None,
            started_at_ms: Some(2),
            ..record("unused", pid, id, None)
        };
        let registry = vec![presence(700, "p-hosted"), presence(901, "p-outside")];
        let blocked = reported(ReportState::Blocked, Some(BlockedKind::Permission), "");
        let session = HostedView {
            reports_first: true,
            hook: None,
            conversation_id: None,
            ..hooked(3, HookState::Idle, Some(blocked))
        };
        let mut tracker = ActivityTracker::default();
        let pass = tracker.pass(
            std::slice::from_ref(&session),
            &[(other.clone(), Knowable::Known(registry.clone()))],
            9,
        );
        let sessions = &pass.overview.sessions;
        assert_eq!(sessions.len(), 2, "{sessions:?}");
        assert_eq!(sessions[0].host_session_id, Some(3));
        assert_eq!(sessions[0].pid, 700);
        assert_eq!(sessions[0].cwd.as_deref(), Some("C:/work/3"));
        assert_eq!(sessions[1].host_session_id, None);
        assert_eq!(sessions[1].key.as_deref(), Some("p-outside"));
        // Its status is its report's, and its record names no conversation
        // for it: the hook alone does.
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Waiting));
        assert_eq!(pass.states[0].conversation_id, None);
        assert!(pass.moved.is_empty());

        // Once its hook names the conversation, that is the session's, and
        // the record stays claimed by the pin.
        let session = HostedView {
            hook: Some(HookStatus {
                state: HookState::Working,
                conversation_id: Some("c-first".into()),
                conversation_file: None,
                agent_pid: Some(700),
                mode: None,
                at_ms: 80,
            }),
            ..session
        };
        let pass = tracker.pass(&[session], &[(other, Knowable::Known(registry))], 10);
        assert_eq!(pass.overview.sessions.len(), 2);
        assert_eq!(pass.states[0].conversation_id.as_deref(), Some("c-first"));
        assert_eq!(pass.moved, [(3, "c-first".to_owned())]);
    }

    #[test]
    fn a_resumed_agy_whose_presence_file_predates_its_launch_is_listed_once() {
        use crate::agent::antigravity::registry::{PRESENCE_DIR, registry};
        use crate::platform::file_holders::{FileHolders, Holder};

        /// agy at pid 4410 holds every presence lock.
        struct Agy;
        impl FileHolders for Agy {
            fn holders(&self, _: &std::path::Path) -> Knowable<Vec<Holder>> {
                Knowable::Known(vec![Holder {
                    pid: 4410,
                    started: Some("133700000000000000".into()),
                }])
            }
        }

        // The conversation's presence file was made by its first run, long
        // before this launch resumed it in the same file.
        let dirs = crate::testkit::TestDirs::new();
        let state = dirs.folder("agy state");
        std::fs::create_dir_all(state.join(PRESENCE_DIR)).unwrap();
        std::fs::write(state.join(PRESENCE_DIR).join("c-resumed.lock"), "").unwrap();
        let records = match registry(&state, &Agy) {
            Knowable::Known(records) => records,
            Knowable::Unknown => panic!("the fake holders answer"),
        };
        let agy = BackendId::new("antigravity");
        // Launched an hour after the file, through a shim: its pty's pid is
        // not agy's, so the conversation is what joins it.
        let session = HostedView {
            backend: agy.clone(),
            reports_first: true,
            started_at_ms: Some(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64
                    + 3_600_000,
            ),
            hook: Some(HookStatus {
                state: HookState::Idle,
                conversation_id: Some("c-resumed".into()),
                conversation_file: None,
                agent_pid: Some(4410),
                mode: None,
                at_ms: 5,
            }),
            ..hosted(4, 812, "c-resumed")
        };
        let pass =
            ActivityTracker::default().pass(&[session], &[(agy, Knowable::Known(records))], 9);
        let sessions = &pass.overview.sessions;
        assert_eq!(sessions.len(), 1, "{sessions:#?}");
        assert_eq!(sessions[0].host_session_id, Some(4));
        assert_eq!(sessions[0].pid, 4410);
    }

    #[test]
    fn a_hooks_record_in_the_conversation_the_session_is_known_in_has_not_moved() {
        let mut session = hooked(3, HookState::Idle, None);
        session.conversation_id = Some("c-hook".into());
        let pass = ActivityTracker::default().pass(&[session], &[], 9);
        assert!(pass.moved.is_empty());
    }

    #[test]
    fn a_hosted_session_joins_its_record_by_conversation_and_the_rest_are_listed_unmarked() {
        let mut tracker = ActivityTracker::default();
        // Through a batch-file shim the pty's pid is the shell's, not the
        // agent's: the conversation id finds it.
        let registry = vec![
            record("4068.json", 4068, "c-1", Some(SessionActivity::Busy)),
            record("900.json", 900, "c-outside", Some(SessionActivity::Idle)),
        ];
        let pass = tracker.pass(
            &[hosted(7, 23496, "c-1")],
            &[(claude(), Knowable::Known(registry))],
            99,
        );
        assert_eq!(
            pass.states,
            [SessionActivityState {
                id: 7,
                activity: Some(SessionActivity::Busy),
                waiting_for: None,
                message: None,
                progress: None,
                doing: None,
                conversation_id: Some("c-1".into()),
                prompt: None,
            }]
        );
        let overview = pass.overview;
        assert_eq!(overview.read_at_ms, 99);
        assert_eq!(overview.sessions.len(), 2);
        assert_eq!(overview.sessions[0].host_session_id, Some(7));
        assert_eq!(overview.sessions[0].pid, 4068);
        assert_eq!(overview.sessions[0].cwd.as_deref(), Some("C:/work/7"));
        assert_eq!(overview.sessions[0].name.as_deref(), Some("tab 7"));
        assert_eq!(overview.sessions[1].host_session_id, None);
        assert_eq!(overview.sessions[1].name.as_deref(), Some("outside 900"));
        assert!(pass.moved.is_empty());
    }

    #[test]
    fn a_cleared_conversation_stays_joined_through_the_pinned_process_and_is_reported_moved() {
        let mut tracker = ActivityTracker::default();
        let session = hosted(7, 4068, "c-1");
        tracker.pass(
            std::slice::from_ref(&session),
            &[(
                claude(),
                Knowable::Known(vec![record("4068.json", 4068, "c-1", None)]),
            )],
            1,
        );
        // `/clear`: the same process, a new conversation id, and a pty pid
        // that matches nothing now.
        let after = HostedView {
            pty_pid: 1,
            ..session
        };
        let pass = tracker.pass(
            &[after],
            &[(
                claude(),
                Knowable::Known(vec![record(
                    "4068.json",
                    4068,
                    "c-2",
                    Some(SessionActivity::Idle),
                )]),
            )],
            2,
        );
        assert_eq!(pass.states[0].conversation_id.as_deref(), Some("c-2"));
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Idle));
        assert_eq!(pass.moved, [(7, "c-2".to_owned())]);
    }

    #[test]
    fn a_pid_reused_by_another_process_is_not_the_pinned_one() {
        let mut tracker = ActivityTracker::default();
        let session = hosted(7, 4068, "c-1");
        tracker.pass(
            std::slice::from_ref(&session),
            &[(
                claude(),
                Knowable::Known(vec![record("4068.json", 4068, "c-1", None)]),
            )],
            1,
        );
        let mut reused = record("4068.json", 4068, "c-other", Some(SessionActivity::Busy));
        reused.proc_start = Some("a later process".into());
        let pass = tracker.pass(&[session], &[(claude(), Knowable::Known(vec![reused]))], 2);
        assert_eq!(pass.states[0].activity, None);
        assert!(!pass.overview.sessions[0].registered);
        // Unclaimed, it is listed as a session the host does not run.
        assert_eq!(pass.overview.sessions[1].host_session_id, None);
    }

    #[test]
    fn a_session_follows_its_own_record_though_a_crashed_run_left_one_moments_before_it_started() {
        // The leftover is as young as the clock's slack allows, and its pid
        // is alive again as another program.
        const LAUNCHED: u64 = 1_800_000_000_000;
        let mut session = hosted(7, 900, "c-1");
        session.started_at_ms = Some(LAUNCHED);
        let mut leftover = record("4068.json", 4068, "c-1", Some(SessionActivity::Busy));
        leftover.started_at_ms = Some(LAUNCHED - 1_000);
        let mut own = record("900.json", 900, "c-1", Some(SessionActivity::Idle));
        own.started_at_ms = Some(LAUNCHED + 400);

        let mut tracker = ActivityTracker::default();
        let mut activity = |records: Vec<LiveRecord>| {
            let read = [(claude(), Knowable::Known(records))];
            tracker
                .pass(std::slice::from_ref(&session), &read, 1)
                .states[0]
                .activity
        };
        // Before the resumed agent has written its record, only the leftover
        // names the conversation.
        assert_eq!(
            activity(vec![leftover.clone()]),
            Some(SessionActivity::Busy)
        );
        // Its own is followed once it is there, and after the leftover goes.
        assert_eq!(
            activity(vec![leftover, own.clone()]),
            Some(SessionActivity::Idle)
        );
        assert_eq!(activity(vec![own]), Some(SessionActivity::Idle));
    }

    #[test]
    fn a_resumed_conversation_is_not_held_to_the_record_a_crashed_run_left() {
        // The crashed run's record has the conversation's id, and its pid is
        // alive again as another program, so it is read as live.
        let mut session = hosted(7, 900, "c-1");
        session.started_at_ms = Some(1_800_000_000_000);
        let mut leftover = record("4068.json", 4068, "c-1", Some(SessionActivity::Busy));
        leftover.started_at_ms = Some(1_800_000_000_000 - 60_000);
        let mut resumed = record("5120.json", 5120, "c-1", Some(SessionActivity::Idle));
        resumed.started_at_ms = Some(1_800_000_000_000 + 400);

        let mut tracker = ActivityTracker::default();
        // Before the resumed agent registers, the session has no record.
        let pass = tracker.pass(
            std::slice::from_ref(&session),
            &[(claude(), Knowable::Known(vec![leftover.clone()]))],
            1,
        );
        assert_eq!(pass.states[0].activity, None);
        assert!(!pass.overview.sessions[0].registered);
        // Once it has, the session follows it, not the leftover.
        let pass = tracker.pass(
            &[session],
            &[(claude(), Knowable::Known(vec![leftover, resumed]))],
            2,
        );
        assert_eq!(pass.states[0].activity, Some(SessionActivity::Idle));
        assert_eq!(pass.overview.sessions[0].pid, 5120);
    }

    #[test]
    fn with_no_record_or_records_that_could_not_be_read_a_hosted_session_is_listed_with_no_activity()
     {
        let mut tracker = ActivityTracker::default();
        for registry in [Knowable::Known(vec![]), Knowable::Unknown] {
            let pass = tracker.pass(&[hosted(3, 55, "c-3")], &[(claude(), registry)], 1);
            assert_eq!(pass.states[0].activity, None);
            assert_eq!(pass.states[0].conversation_id, None);
            let listed = &pass.overview.sessions[0];
            assert_eq!(listed.host_session_id, Some(3));
            assert_eq!(listed.pid, 55);
            assert!(!listed.registered);
            assert_eq!(listed.status_since_ms, None);
            assert_eq!(listed.conversation_id.as_deref(), Some("c-3"));
        }
    }

    #[test]
    fn the_overview_lists_hosted_first_then_by_start_time() {
        let mut tracker = ActivityTracker::default();
        let registry = vec![
            record("30.json", 30, "c-30", None),
            record("10.json", 10, "c-10", None),
            record("20.json", 20, "c-hosted", None),
        ];
        let pass = tracker.pass(
            &[hosted(1, 20, "c-hosted")],
            &[(claude(), Knowable::Known(registry))],
            1,
        );
        let pids: Vec<u32> = pass.overview.sessions.iter().map(|s| s.pid).collect();
        assert_eq!(pids, [20, 10, 30]);
    }

    #[test]
    fn a_thread_a_hosted_session_was_in_is_never_listed_as_outside_after_it_ends() {
        let agent = BackendId::new("other-agent");
        let held = |threads: &[&str]| {
            vec![(
                agent.clone(),
                Knowable::Known(threads.iter().map(|thread| shared(thread, false)).collect()),
            )]
        };
        let outside = |pass: &ActivityPass| -> Vec<String> {
            pass.overview
                .sessions
                .iter()
                .filter(|session| session.host_session_id.is_none())
                .filter_map(|session| session.key.clone())
                .collect()
        };
        let session = HostedView {
            reports_first: true,
            ..hooked(3, HookState::Idle, None)
        };
        let mut tracker = ActivityTracker::default();
        tracker.pass(&[session], &held(&["c-hook"]), 1_000);

        // Ended, its thread still held for a while: not started elsewhere.
        for at in [2_000, 30_000, 60_000] {
            let pass = tracker.pass(&[], &held(&["c-hook", "t-outside"]), at);
            assert_eq!(outside(&pass), ["t-outside"], "at {at}");
        }
        // Unknown for a pass says nothing of whether it was let go.
        tracker.pass(&[], &[(agent.clone(), Knowable::Unknown)], 61_000);
        let pass = tracker.pass(&[], &held(&["c-hook"]), 62_000);
        assert!(outside(&pass).is_empty());

        // Let go, it is forgotten: held again later, it is a session somebody
        // resumed elsewhere.
        tracker.pass(&[], &held(&[]), 70_000);
        let pass = tracker.pass(&[], &held(&["c-hook"]), 80_000);
        assert_eq!(outside(&pass), ["c-hook"]);
    }

    #[test]
    fn a_hosted_sessions_thread_never_read_is_remembered_until_long_after_it_ended() {
        let agent = BackendId::new("other-agent");
        let session = HostedView {
            reports_first: true,
            ..hooked(3, HookState::Idle, None)
        };
        let mut tracker = ActivityTracker::default();
        // Its agent's records lag: none of its thread while it ran.
        tracker.pass(
            &[session],
            &[(agent.clone(), Knowable::Known(Vec::new()))],
            1_000,
        );
        let late = vec![(
            agent.clone(),
            Knowable::Known(vec![shared("c-hook", false)]),
        )];
        let pass = tracker.pass(&[], &[(agent.clone(), Knowable::Known(Vec::new()))], 2_000);
        assert!(pass.overview.sessions.is_empty());
        let pass = tracker.pass(&[], &late, 5_000);
        assert!(
            pass.overview.sessions.is_empty(),
            "read late, still its own"
        );

        let mut forgetful = ActivityTracker::default();
        forgetful.pass(
            &[HostedView {
                reports_first: true,
                ..hooked(3, HookState::Idle, None)
            }],
            &[],
            1_000,
        );
        forgetful.pass(&[], &[], 1_000 + FORGET_UNSEEN_MS + 1);
        let pass = forgetful.pass(&[], &late, 1_000 + FORGET_UNSEEN_MS + 2);
        assert_eq!(pass.overview.sessions.len(), 1);
    }
}
