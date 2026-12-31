//! A session that is not ready for a message as it starts
//! ([`AgentBackend::readiness`]): one whose rules reach its agent only once
//! something of Floti's runs in it. Until then the queue holds every message
//! for it ([`super::queue::Hold::NotStarted`]), its first among them, and one
//! that says it cannot be, or does not get there within [`READY_WITHIN`], is
//! ended: without Floti's rules it must not run. Its terminal ends on the
//! reason, and a child's parent hears it as a launch that failed.
//!
//! **Its readiness is a file of its launch folder**, so it is looked at every
//! [`LOOK_EVERY`], and only while a session is on its way.
//!
//! [`AgentBackend::readiness`]: crate::agent::AgentBackend::readiness

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use super::{StoppedBy, off_runtime, queue, rows};
use crate::agent::Readiness;
use crate::server::hosted::Hosted;
use crate::server::records;
use crate::session::{Session, SessionId};

/// How long after it is first seen a session has to be ready.
pub(crate) const READY_WITHIN: Duration = Duration::from_secs(30);

const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The sessions seen, each with when it is due to be ready, or none for one
/// that is or was.
type Seen = HashMap<SessionId, Option<Instant>>;

/// Follows every session that starts until it is ready, and those that were on
/// their way when the host started. Each has `grace` for it. Ends with the
/// host.
pub(crate) async fn watch_starts(hosted: Weak<Hosted>, grace: Duration) {
    let Some(mut starts) = hosted.upgrade().map(|hosted| hosted.children.news.starts()) else {
        return;
    };
    starts.mark_changed();
    let mut seen = Seen::new();
    loop {
        if !moved(&mut starts, seen.values().any(Option::is_some)).await {
            return;
        }
        let Some(hosted) = hosted.upgrade() else {
            return;
        };
        let look = off_runtime(move || {
            hosted.look_at_starts(&mut seen, grace);
            Ok(seen)
        });
        match look.await {
            Ok(looked) => seen = looked,
            Err(err) => {
                log_line!("floti host: {err}");
                return;
            }
        }
    }
}

/// Waits for the next look: at a start, or soon where one is on its way. False
/// once the host has gone.
async fn moved(starts: &mut watch::Receiver<u64>, on_its_way: bool) -> bool {
    if !on_its_way {
        return starts.changed().await.is_ok();
    }
    match tokio::time::timeout(LOOK_EVERY, starts.changed()).await {
        Ok(changed) => changed.is_ok(),
        Err(_) => true,
    }
}

impl Hosted {
    /// Puts `text` first in the queue of session `id`, which has just started:
    /// it is the user's, or their agent's for them, and goes once the session
    /// is ready.
    pub(in crate::server::hosted) fn queue_first(
        &self,
        id: SessionId,
        text: &str,
    ) -> crate::Result<()> {
        queue::push_from_client(&self.ledger.store(), id, text, &[], None)?;
        self.children.news.message_settled();
        self.children.news.queue_moment();
        Ok(())
    }

    /// A session has started.
    pub(in crate::server::hosted) fn has_started(&self) {
        self.children.news.started();
    }

    fn look_at_starts(&self, seen: &mut Seen, grace: Duration) {
        let running = self.sessions.list();
        seen.retain(|id, _| running.iter().any(|session| session.id() == *id));
        let now = Instant::now();
        for session in running {
            let id = session.id();
            let due = *seen.entry(id).or_insert(Some(now + grace));
            let Some(due) = due else { continue };
            match self.readiness_of(&session) {
                Readiness::Ready => {
                    seen.insert(id, None);
                    self.children.news.queue_moment();
                }
                Readiness::Waiting(_) if now < due => {}
                Readiness::Waiting(why) | Readiness::Failed(why) => {
                    seen.insert(id, None);
                    self.end_unready(&session, &why);
                }
            }
        }
    }

    fn readiness_of(&self, session: &Session) -> Readiness {
        let Some(folder) = session.launch_folder() else {
            return Readiness::Ready;
        };
        let backend = records::read_record(&self.ledger.store(), session.id())
            .ok()
            .and_then(|record| self.find_backend(&record.backend).map(Arc::clone));
        backend.map_or(Readiness::Ready, |backend| backend.readiness(folder))
    }

    /// Ends `session`, which was never ready, for `why`.
    fn end_unready(&self, session: &Arc<Session>, why: &str) {
        let id = session.id();
        log_line!("floti host: session {id} was ended, as it was not ready: {why}");
        let link = rows::link_of(&self.ledger.store(), id);
        match link {
            Ok(Some(link)) => self.launch_failed(&link, why),
            Ok(None) => {}
            Err(err) => log_line!("floti host: {err}"),
        }
        self.note_stopped(id, StoppedBy::Floti, false);
        session.close_saying(format!("Floti ended this session. {why}"));
    }
}
