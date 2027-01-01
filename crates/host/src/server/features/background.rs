//! What a session's agent has running in the background (`session:tasks`), by
//! its own records, for the user's own clients. No agent tool reads it, and
//! none of it is logged.
//!
//! **It is told only while a client follows it**, though the same look tells
//! which idle session has work behind it ([`super::behind`]). Where the session's
//! conversation is followed too, as a client that shows one does, that
//! look at the record answers, once the whole of it was read. Whoever asks, the
//! record is read once ([`crate::conversation`]).
//!
//! **Nothing is listed that is not known to run.** What an agent runs ends
//! with the agent, and a record outlives it: a start from before the
//! session's program started was left by one that is gone, and a session that
//! has ended runs nothing.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use floti_protocol::channels::sessions::{BackgroundTasks, SessionTasks};
use tokio::sync::Notify;

use super::conversations::{Records, source};
use crate::agent::live::Background;
use crate::conversation::{Found, Tail};
use crate::server::hosted::{ConversationSource, Hosted};
use crate::server::topics::{Followed, Topics};

pub(super) struct Tasks {
    pub hosted: Arc<Hosted>,
    pub conversations: Arc<Topics<Records>>,
}

/// One session's tasks, as they were at the last look.
pub(super) struct Running {
    session: u64,
    /// Reads the record while nobody follows the conversation.
    tail: Option<Tail>,
    told: BackgroundTasks,
}

impl Running {
    pub(super) fn new(session: u64) -> Self {
        Self {
            session,
            tail: None,
            told: BackgroundTasks::default(),
        }
    }

    /// The next look searches the agent's folders for the record.
    pub(super) fn look_again(&mut self) {
        if let Some(tail) = &mut self.tail {
            tail.look_again();
        }
    }

    /// What runs at `now` in the session `source` tells of. `followed` answers
    /// from the followed conversation, where it is.
    pub(super) fn look(
        &mut self,
        source: ConversationSource,
        followed: impl FnOnce(&str) -> Option<Option<Vec<Background>>>,
        now: u64,
    ) -> BackgroundTasks {
        let Some(since) = source.runs_since else {
            self.tail = None;
            return nothing();
        };
        let (Some(backend), conversation) = (source.backend, source.conversation) else {
            self.tail = None;
            return BackgroundTasks { tasks: None };
        };
        let Some(conversation) = conversation else {
            self.tail = None;
            return nothing();
        };
        let recorded = if let Some(recorded) = followed(&conversation) {
            self.tail = None;
            recorded
        } else {
            let tail = match &mut self.tail {
                Some(tail) if tail.conversation_id() == conversation => tail,
                tail => tail.insert(source.readings.look_in(&backend, conversation)),
            };
            match tail.read() {
                Ok(Found::NoRecord) => Some(Vec::new()),
                // Not told where another follower began to read it anew.
                Ok(_) => tail.background().flatten(),
                Err(_) => None,
            }
        };
        BackgroundTasks {
            tasks: recorded.map(|recorded| {
                recorded
                    .into_iter()
                    .filter(|each| each.task.started_at_ms >= since)
                    .filter(|each| each.ends_by_ms.is_none_or(|ends_by| now < ends_by))
                    .map(|each| each.task)
                    .collect()
            }),
        }
    }
}

fn nothing() -> BackgroundTasks {
    BackgroundTasks {
        tasks: Some(Vec::new()),
    }
}

impl Followed for Tasks {
    type Channel = SessionTasks;
    type Topic = Running;

    fn open(&self, session: u64, _wake: &Arc<Notify>) -> Result<Running, String> {
        self.hosted.conversation_of(session)?;
        Ok(Running::new(session))
    }

    fn look(&self, topic: &mut Running) -> Result<Vec<BackgroundTasks>, String> {
        let session = topic.session;
        let source = source(&self.hosted, session)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| now.as_millis() as u64);
        let followed = |conversation: &str| {
            self.conversations
                .peek(session, |topic| topic.background(conversation))
        };
        let running = topic.look(source, followed, now);
        if running == topic.told {
            return Ok(Vec::new());
        }
        topic.told.clone_from(&running);
        Ok(vec![running])
    }

    fn snapshot(&self, topic: &Running) -> BackgroundTasks {
        topic.told.clone()
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::{BackgroundTask, BackgroundTaskKind};

    use super::*;
    use crate::agent::AgentBackend;
    use crate::testkit::{FakeAgent, TestDirs};

    fn backend() -> Arc<dyn AgentBackend> {
        Arc::new(FakeAgent::new("agent", &TestDirs::new()).backend([""]))
    }

    fn source(runs_since: Option<u64>) -> ConversationSource {
        ConversationSource {
            backend: Some(backend()),
            conversation: Some("one".into()),
            runs_since,
            launched: Default::default(),
            readings: Arc::default(),
        }
    }

    fn started(id: &str, at: u64, ends_by_ms: Option<u64>) -> Background {
        Background {
            task: BackgroundTask {
                id: id.into(),
                kind: BackgroundTaskKind::Command,
                name: id.into(),
                name_is_command_line: false,
                started_at_ms: at,
                output: None,
            },
            ends_by_ms,
        }
    }

    fn ids(running: &BackgroundTasks) -> Option<Vec<&str>> {
        let tasks = running.tasks.as_ref()?;
        Some(tasks.iter().map(|task| task.id.as_str()).collect())
    }

    #[test]
    fn what_an_earlier_process_left_and_what_is_past_its_timeout_do_not_run() {
        let recorded = || {
            Some(Some(vec![
                started("left behind", 99, None),
                started("runs", 100, None),
                started("watches", 150, Some(200)),
            ]))
        };
        let mut topic = Running::new(1);
        let at = |topic: &mut Running, since, now| topic.look(source(since), |_| recorded(), now);
        assert_eq!(
            ids(&at(&mut topic, Some(100), 199)),
            Some(vec!["runs", "watches"])
        );
        assert_eq!(ids(&at(&mut topic, Some(100), 200)), Some(vec!["runs"]));
        assert_eq!(ids(&at(&mut topic, None, 199)), Some(vec![]), "it ended");
    }

    #[test]
    fn what_cannot_be_told_is_not_none() {
        let mut topic = Running::new(1);
        let unsaid = topic.look(source(Some(1)), |_| Some(None), 2);
        assert_eq!(unsaid.tasks, None);
        let unread = ConversationSource {
            backend: None,
            ..source(Some(1))
        };
        assert_eq!(topic.look(unread, |_| None, 2).tasks, None);
        let fresh = ConversationSource {
            conversation: None,
            ..source(Some(1))
        };
        assert_eq!(topic.look(fresh, |_| None, 2).tasks, Some(vec![]));
    }
}
