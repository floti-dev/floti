//! `push:register` and `push:unregister`, the phones that are told of their
//! sessions while they are not connected, and `client:used`, the device the
//! user is at.
//!
//! The work is [`Push`]'s. This gives it the settings' relay, which session is
//! which, how much of it is told and who is looking at it, and turns an
//! activity pass into what its rules read.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use floti_protocol::channel::Router;
use floti_protocol::channels::push::{ClientUsed, PushRegister, PushUnregister};
use floti_protocol::channels::sessions::{SessionActivity, SessionActivityState, SessionsOverview};
use floti_protocol::noise::PublicKey;

use super::blocking::{BlockingRoutes, Ordered};
use super::sessions::Focus;
use super::{Caller, Feature, FeatureContext};
use crate::conversation::Tail;
use crate::keys::load_or_create_key_pair;
use crate::push::rules::{Doing, Phones, Who};
use crate::push::{Now, PUSH_PHONES_FILE, Push, Sessions, last_name};
use crate::server::HOST_KEY_FILE;
use crate::server::hosted::{ConversationSource, Hosted, session_id};

pub(super) struct PushChannels {
    push: Push,
    hosted: Arc<Hosted>,
    /// The registrations and the devices used, in the order they were routed.
    changes: Arc<Ordered>,
}

impl PushChannels {
    /// Follows the settings' relay. Settings that cannot be read name none
    /// until they are written.
    pub fn new(
        context: &FeatureContext,
        data: &Path,
        focus: Arc<Mutex<Focus>>,
    ) -> crate::Result<Self> {
        let push = Push::new(
            load_or_create_key_pair(&data.join(HOST_KEY_FILE))?,
            data.join(PUSH_PHONES_FILE),
            Box::new(HostSessions {
                hosted: Arc::downgrade(&context.hosted),
                focus,
            }),
        );
        let settings = &context.workspace.settings;
        let now = settings.read().ok();
        if let Some(now) = &now {
            push.follow(&now.push_relay, now.notify_from_computer);
        }
        let following = push.clone();
        let hosted = Arc::downgrade(&context.hosted);
        let default = Mutex::new(now.map(|now| now.notify_default));
        settings.on_change(move |settings| {
            following.follow(&settings.push_relay, settings.notify_from_computer);
            let mut default = default.lock().unwrap_or_else(PoisonError::into_inner);
            if default.replace(settings.notify_default) != Some(settings.notify_default) {
                following.levels_changed();
                if let Some(hosted) = hosted.upgrade() {
                    hosted.notify_moved();
                }
            }
        });
        Ok(Self {
            push,
            hosted: Arc::clone(&context.hosted),
            changes: Arc::default(),
        })
    }

    pub fn push(&self) -> &Push {
        &self.push
    }

    /// Forgets the device it is called with, after everything asked for before.
    pub fn forgets(&self) -> impl Fn(PublicKey) + Send + Sync + 'static {
        let (push, changes) = (self.push.clone(), Arc::clone(&self.changes));
        move |device| {
            let push = push.clone();
            changes.spawn(move || {
                if let Err(err) = push.unregister(&device) {
                    log_line!(
                        "floti host: a removed phone is still in the list of phones to tell: {err}"
                    );
                }
            });
        }
    }
}

impl Feature for PushChannels {
    fn requests<'a>(&'a self, Caller { client, .. }: Caller, router: &mut Router<'a>) {
        // As it is routed: the connection may have ended by the time it runs.
        let device = move || {
            let device = self.hosted.device_of(client);
            device.ok_or_else(|| "This connection has no device to send messages to.".to_owned())
        };
        router
            .handle_ordered::<PushRegister, _>(&self.changes, move |registration| {
                let (push, device) = (self.push.clone(), device());
                move || push.register(device?, registration)
            })
            .handle_ordered::<PushUnregister, _>(&self.changes, move |()| {
                let (push, device) = (self.push.clone(), device());
                move || push.unregister(&device?)
            })
            .handle_ordered::<ClientUsed, _>(&self.changes, move |()| {
                let (push, device) = (self.push.clone(), device());
                move || push.used(device?)
            });
    }
}

/// The host's sessions, held weakly: the reader of their activity holds this.
struct HostSessions {
    hosted: Weak<Hosted>,
    focus: Arc<Mutex<Focus>>,
}

impl Sessions for HostSessions {
    fn watching(&self, session: u64) -> Phones {
        let clients = {
            let focus = self.focus.lock().unwrap_or_else(PoisonError::into_inner);
            focus.watching(session)
        };
        let Some(hosted) = self.hosted.upgrade() else {
            return Phones::new();
        };
        let devices = clients.into_iter();
        devices
            .filter_map(|client| hosted.device_of(client))
            .collect()
    }

    /// A command an agent runs is no session to a person. The name is the one
    /// a session's page has: what the user calls it, else the title its agent
    /// gave it where no other session named it, else its own.
    fn who(&self, session: u64) -> Option<Who> {
        let hosted = self.hosted.upgrade()?;
        let record = hosted.record(session_id(session)?).ok()?;
        // Only a command's says no level.
        let level = record.notify?.level;
        let own = record.parent_id.is_none();
        let given = |name: &Option<String>| name.clone().filter(|name| !name.trim().is_empty());
        let name = given(&record.label)
            .or_else(|| given(&record.title).filter(|_| own))
            .unwrap_or(record.name);
        let read = (hosted.backends().iter())
            .find(|backend| *backend.id() == record.backend)
            .is_some_and(|backend| backend.live_conversations().is_some());
        Some(Who {
            name,
            agent: record.backend,
            folder: last_name(&record.cwd).to_owned(),
            level,
            read,
        })
    }

    fn conversation(&self, session: u64) -> Option<Tail> {
        let source = self.hosted.upgrade()?.conversation_of(session).ok()?;
        let ConversationSource {
            backend,
            conversation,
            readings,
            ..
        } = source;
        Some(readings.look_in(&backend?, conversation?))
    }

    fn resumed(&self, session: u64) -> bool {
        let Some(hosted) = self.hosted.upgrade() else {
            return false;
        };
        let source = hosted.conversation_of(session).ok();
        source
            .and_then(|source| source.conversation)
            .is_some_and(|conversation| matches!(hosted.running_with(&conversation), Ok(Some(_))))
    }
}

/// Each session of an activity pass as the rules read it. An idle one in `over`
/// has something it started still running.
pub(super) fn sessions_now(
    states: &[SessionActivityState],
    overview: &SessionsOverview,
    over: &HashSet<u64>,
) -> Vec<Now> {
    let now = |state: &SessionActivityState| Now {
        id: state.id,
        doing: state.activity.as_ref().map(|activity| match activity {
            SessionActivity::Busy => Doing::Working,
            SessionActivity::Shell => Doing::Behind,
            SessionActivity::Waiting => Doing::Waiting,
            SessionActivity::Idle if over.contains(&state.id) => Doing::Behind,
            SessionActivity::Idle => Doing::Idle,
            SessionActivity::Error => Doing::Failing,
        }),
        since: (overview.sessions.iter())
            .find(|listed| listed.host_session_id == Some(state.id))
            .and_then(|listed| listed.status_since_ms),
        prompt: state.prompt.clone(),
        waiting_for: state.waiting_for.clone(),
    };
    states.iter().map(now).collect()
}
