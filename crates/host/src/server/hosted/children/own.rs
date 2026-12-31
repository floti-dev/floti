//! Sessions an agent starts, or brings back from History, for its user:
//! `agents_start` with `standalone` and `sessions_resume`.
//!
//! **They are the user's.** Such a session has no parent and no child name, is
//! told nothing of who started it but the line its task is typed under
//! ([`peer_message`]), is launched as one with a person at it, opens on the
//! device the caller is on and runs on when the caller ends. No floti-agents
//! tool finds it: they look among the caller's children, and it is none.
//!
//! **No start gets past its caller's permission mode** ([`capped_mode`]), and
//! none gets past the limits by being the user's: its row's `started_by` counts
//! it among the caller's starts and the host's agent sessions.
//!
//! **The user is told.** What an agent did is shown in their window
//! ([`Hosted::tell_user`]), with what undoes it or leads to it. With no window
//! open it is done all the same, and the host holds what to tell for the next
//! window that opens.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use floti_protocol::BackendId;
use floti_protocol::channel::to_payload;
use floti_protocol::channels::common::{LaunchedAs, NotifyLevel, PermissionMode};
use floti_protocol::channels::local_models::LocalModelOptions;
use floti_protocol::channels::plugins::PluginInfo;
use floti_protocol::channels::sessions::Profile;
use serde::Serialize;

use super::{
    CHILD_SIZE, ModelWish, Refusal, StartChild, StartLimit, Starter, asked_agent, available_on,
    backend_id_text, choice, depth_refusal, judge_start, rows, settings, starts_made, strictness,
};
use crate::agent::availability::Looking;
use crate::agent::launch_folder::read_status;
use crate::agent::live::peer_message;
use crate::agent::{AgentBackend, ToolRule};
use crate::restart::{self, By};
use crate::server::features::{DesktopCaller, DesktopRelay};
use crate::server::hosted::{
    Hosted, Plan, Reopening, Starting, composition_of, folder_name, lock, non_empty, session_id,
};
use crate::server::records;
use crate::session::{SessionId, SessionOrigin, TermSize};
use crate::workspace::worktrees::Made;

/// The call a window takes what an agent did for its user by.
const AGENT_DID: &str = "agent_did";

/// How far up a chain of parents the caller's device is looked for.
const LINEAGE_MOST: usize = 32;

/// What a start for the user answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnStarted {
    /// Its session number.
    pub session: u64,
    pub name: String,
    pub backend: String,
    pub folder: String,
    pub branch: Option<String>,
    /// The name of the worktree made for it, when one was.
    pub worktree: Option<String>,
}

/// What a resume for the user answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnResumed {
    /// The number of the session that holds the conversation.
    pub session: u64,
    pub folder: String,
    /// It ran already, so nothing was started.
    pub already_running: bool,
}

/// What an agent did for its user, as their window is told it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "did", rename_all = "camelCase")]
pub(crate) enum AgentDid {
    /// It started session `session`.
    Started { session: u64 },
    /// It resumed a past session, as session `session`.
    Resumed { session: u64 },
    /// It gave the past session of `conversation` the name `name`, over the
    /// one the user had given it, `before`.
    Renamed {
        conversation: String,
        name: String,
        before: Option<String>,
    },
    /// It gave running session `session` the name `name`, over the one the
    /// user had given it, `before`.
    RenamedRunning {
        session: u64,
        name: String,
        before: Option<String>,
    },
    /// It ended session `session`, called `name`, whose `agent` was in
    /// `conversation`, which can be resumed.
    Ended {
        session: u64,
        name: String,
        conversation: Option<String>,
        agent: Option<String>,
    },
    /// It stopped the turn of session `session`, called `name`.
    TurnStopped { session: u64, name: String },
    /// It ended the session called `name`, which its agent ran in the
    /// background.
    BackgroundEnded { name: String },
    /// It chose what phones are told of session `session`, called `name`:
    /// `level`, over `before`, each none for the default.
    NotifySet {
        session: u64,
        name: String,
        level: Option<NotifyLevel>,
        before: Option<NotifyLevel>,
    },
    /// It added the plugin called `name`, in `path`.
    PluginAdded { path: String, name: String },
    /// It removed `plugin`, as it stood, with its tools switched on or off
    /// (`tools`), which one that did not load does not say itself.
    PluginRemoved {
        plugin: Box<PluginInfo>,
        tools: bool,
    },
    /// It made `profile`, or changed it from what it was, `before`.
    ProfileSaved {
        profile: Box<Profile>,
        before: Option<Box<Profile>>,
    },
    /// It deleted `profile`.
    ProfileDeleted { profile: Box<Profile> },
    /// It made the workspace at `path`.
    WorkspaceMade { path: String },
    /// It deleted the artifact `artifact`, called `title`.
    ArtifactDeleted { artifact: String, title: String },
    /// It changed Pi's own configuration, `what` of it saying how, undone by
    /// `piSetup:undo` with `undo` where it can be.
    PiChanged { what: String, undo: Option<u64> },
    /// It changed something of the local models, `what` saying it, with what
    /// undoes it.
    LocalModelsChanged {
        what: String,
        undo: Option<LocalModelsUndo>,
    },
    /// It restarted Floti: the host before this one, and the desktop app where
    /// it was open.
    Restarted,
}

/// What the window asks of the host to undo a change of the local models.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub(crate) enum LocalModelsUndo {
    /// Set model `id`'s options back to `options`.
    Options {
        id: String,
        options: Option<LocalModelOptions>,
    },
    AddFolder {
        path: String,
    },
    RemoveFolder {
        path: String,
    },
    AddServer {
        address: String,
    },
    RemoveServer {
        address: String,
    },
    StopDownload,
}

/// The mode a session an agent starts for its user runs in: `wanted` (its
/// agent's or profile's, or the one a resumed conversation ran in), never more
/// than `caller`, the mode the caller was launched in. With nothing wanted it
/// is the caller's. A caller launched in none runs in what the user's own
/// settings give, which the start then gets too: it may name any mode but
/// bypass permissions, and that is given by none but a caller launched in it
/// that asks for it. Where the backend cannot hold the start to the caller's
/// mode (`holds`), it is held to the widest it can under that.
pub(super) fn capped_mode(
    wanted: Option<PermissionMode>,
    caller: Option<PermissionMode>,
    holds: impl Fn(PermissionMode) -> bool,
) -> Option<PermissionMode> {
    const WIDEST_FIRST: [PermissionMode; 5] = [
        PermissionMode::Auto,
        PermissionMode::AcceptEdits,
        PermissionMode::Manual,
        PermissionMode::DontAsk,
        PermissionMode::Plan,
    ];
    let Some(ceiling) = caller else {
        return wanted.filter(|mode| *mode != PermissionMode::BypassPermissions);
    };
    match wanted {
        Some(mode) if strictness(mode) <= strictness(ceiling) => Some(mode),
        None if ceiling == PermissionMode::BypassPermissions => None,
        _ if holds(ceiling) => Some(ceiling),
        _ => WIDEST_FIRST
            .into_iter()
            .find(|mode| strictness(*mode) < strictness(ceiling) && holds(*mode))
            .or(Some(ceiling)),
    }
}

/// Whether `backend` can hold a launch to `mode`.
fn holds(backend: &dyn AgentBackend, mode: PermissionMode) -> bool {
    backend
        .permissions()
        .is_some_and(|permissions| permissions.can_enforce(&ToolRule::PermissionMode(mode)))
}

impl Hosted {
    /// Starts a session of the user's own on `request`, for the agent of
    /// session `me`: as the launcher would with that folder, agent, profile,
    /// model and effort, with the task as its opening prompt under the line
    /// naming `me`.
    ///
    /// # Errors
    ///
    /// A sentence naming what was refused. Nothing has started then.
    pub(crate) fn start_for_user(
        &self,
        me: SessionId,
        request: StartChild,
    ) -> Result<OwnStarted, String> {
        // One start at a time: the limits are counted and then spent.
        let _starting = lock(&self.children.starting);
        let facts = self.may_start_for_user(me)?;
        let agent = asked_agent(&request)?
            .map(|asked| self.definition_for(Some(asked)))
            .transpose()?;
        let wants_worktree =
            request.worktree.is_some() || agent.as_ref().is_some_and(|agent| agent.worktree);
        let (folder, repository) = self.start_folder(
            me,
            &PathBuf::from(&facts.cwd),
            request.folder.as_deref(),
            wants_worktree,
        )?;
        let profile = self.start_profile(request.profile.as_deref(), agent.as_ref(), &folder)?;
        let backend = match &agent {
            Some(agent) => self.backend_for(
                agent,
                request.backend.as_deref(),
                capped_mode(agent.permission, facts.permission_mode, |_| true),
                Starter::Child,
                ModelWish {
                    asked: request.model.as_deref(),
                    profile: profile.as_ref(),
                },
            )?,
            None => {
                let asked = request
                    .backend
                    .as_deref()
                    .map(str::trim)
                    .map(BackendId::new);
                let backend = self.backend(asked.as_ref(), profile.as_ref())?;
                let settings = self.settings_now();
                let looking = Looking::new(&settings.backend_paths);
                let model = request.model.as_deref().or_else(|| {
                    let models = &profile.as_ref()?.models;
                    super::super::choices::entry(models, backend.id()).map(String::as_str)
                });
                let state = available_on(looking.of(backend.as_ref()), backend.as_ref(), model);
                choice::named(backend.as_ref(), &state)?;
                backend
            }
        };
        if backend.input().is_none() {
            return Err(format!(
                "{} takes no task: it is not an agent. Nothing was started.",
                backend.name()
            ));
        }
        let mode = capped_mode(
            agent
                .as_ref()
                .and_then(|agent| agent.permission)
                .or_else(|| profile.as_ref().and_then(|profile| profile.permission_mode)),
            facts.permission_mode,
            |mode| holds(backend.as_ref(), mode),
        );
        let (mut composition, families_off, agent_file) = match &agent {
            Some(agent) => {
                let as_agent = self
                    .as_agent(agent, backend.as_ref(), profile.as_ref(), mode)
                    .map_err(|reason| format!("{reason}, so no agent was started."))?;
                (as_agent.composition, as_agent.families_off, as_agent.file)
            }
            None => {
                let mut composition = composition_of(profile.as_ref(), backend.id());
                composition.permission_mode = mode;
                (composition, Vec::new(), None)
            }
        };
        self.choose_model(&mut composition, &request, backend.as_ref())?;
        self.within_limits(me, &facts)?;

        // Everything is judged: only now is anything written.
        let name = non_empty(request.name.clone()).unwrap_or_else(|| folder_name(&folder));
        let made = match (&repository, wants_worktree) {
            (Some(repository), true) => Some(
                repository
                    .make(&folder, request.worktree.as_deref().unwrap_or(&name))
                    .map_err(|problem| format!("{problem} No agent was started."))?,
            ),
            _ => None,
        };
        let caller = rows::name_shown(&self.ledger.store(), me)
            .map_err(|err| err.to_string())?
            .unwrap_or_else(|| format!("session {}", me.0));
        let backend_id = backend.id().clone();
        let launched = self.run(
            Plan {
                backend,
                folder: made
                    .as_ref()
                    .map_or_else(|| folder.clone(), |made| made.folder.clone()),
                name,
                prompt: Some(peer_message(&caller, me, &request.task)),
                composition,
                model_asked: request.model.is_some(),
                resume: None,
                families_off,
                origin: SessionOrigin {
                    project_path: self.known_project(&folder.display().to_string()),
                    profile_id: profile.as_ref().and_then(|p| i64::try_from(p.id).ok()),
                    permission_mode: mode.map(records::permission_mode_name),
                    agent: agent.as_ref().map(|agent| agent.name.clone()),
                    launched: Some(LaunchedAs {
                        agent_file,
                        worktree: made.is_some(),
                        ..LaunchedAs::default()
                    }),
                    started_by: Some(me),
                    ..SessionOrigin::default()
                },
            },
            TermSize::new(CHILD_SIZE.0, CHILD_SIZE.1),
            None,
        );
        // A worktree made for a session that never started holds no work.
        if launched.is_err()
            && let Some(Err(err)) = made.as_ref().map(Made::discard)
        {
            log_line!("floti host: {err}");
        }
        let session = launched?.session;
        Ok(OwnStarted {
            session: session.id,
            name: session.name,
            backend: backend_id_text(&backend_id),
            folder: session.cwd,
            branch: session.branch,
            worktree: made.map(|made| made.name),
        })
    }

    /// Resumes the past session of `conversation` for the user, as their own
    /// Resume in History does, for the agent of session `me`. One that runs
    /// is not started a second time: the answer names it.
    ///
    /// # Errors
    ///
    /// A sentence naming what was refused. Nothing has started then.
    pub(crate) fn resume_for_user(
        &self,
        me: SessionId,
        conversation: &str,
    ) -> Result<OwnResumed, String> {
        let _starting = lock(&self.children.starting);
        let _reopening = lock(&self.reopening);
        let history = self.resumable(conversation)?;
        if let Some(running) = self.running_with(&history.session_id)? {
            return Ok(OwnResumed {
                session: running.id,
                folder: running.cwd,
                already_running: true,
            });
        }
        let facts = self.may_start_for_user(me)?;
        let agent = non_empty(history.agent.clone())
            .map(|name| self.person_agent(&name, Starting::AgentResume))
            .transpose()?;
        let backend = self.named_backend(&history.backend)?;
        let mode = capped_mode(history.permission_mode, facts.permission_mode, |mode| {
            holds(backend.as_ref(), mode)
        });
        self.within_limits(me, &facts)?;
        let launched = self.reopen_conversation(
            Reopening {
                history: &history,
                agent,
                mode,
                starting: Starting::AgentResume,
                started_by: Some(me),
            },
            TermSize::new(CHILD_SIZE.0, CHILD_SIZE.1),
            None,
        )?;
        Ok(OwnResumed {
            session: launched.session.id,
            folder: launched.session.cwd,
            already_running: false,
        })
    }

    /// What is known of session `me`, whose agent may start sessions.
    pub(super) fn may_start_for_user(&self, me: SessionId) -> Result<rows::ParentFacts, String> {
        if self.sessions.get(me).is_none() {
            return Err("Your session has ended, so it starts nothing more.".to_owned());
        }
        rows::parent_facts(&self.ledger.store(), me).map_err(|err| err.to_string())
    }

    /// The mode session `id` is in now, as its agent last said through the
    /// hook, or `None` where it has said none. Blocking: it reads the
    /// session's launch folder.
    pub(crate) fn mode_now(&self, id: SessionId) -> Option<PermissionMode> {
        let session = self.sessions.get(id)?;
        read_status(session.launch_folder()?)?.mode
    }

    /// Refuses a start for the user by session `me` that a limit holds, as a
    /// child's start is: how deep it is, the host's agent sessions and the
    /// starts it has made. It is no running child, so that limit does not
    /// count it.
    fn within_limits(&self, me: SessionId, facts: &rows::ParentFacts) -> Result<(), String> {
        let judged = {
            let store = self.ledger.store();
            let settings = settings::read(store.connection()).map_err(|err| err.to_string())?;
            let existing = rows::children_of(&store, me, facts.conversation_id.as_deref())
                .map_err(|err| err.to_string())?;
            let agents: Vec<&rows::ChildRow> = existing
                .iter()
                .filter(|child| !child.is_command())
                .collect();
            let running: Vec<&rows::ChildRow> = agents
                .iter()
                .copied()
                .filter(|child| child.running && self.sessions.get(child.id).is_some())
                .collect();
            let made = starts_made(&store, me, facts, &agents)?;
            let on_host = self.agents_on_host(&store)?;
            match depth_refusal(&settings, facts) {
                Some(refusal) => Err(Refusal::new(StartLimit::Depth, refusal)),
                None => judge_start(&settings, facts, &running, &made, &on_host),
            }
        };
        judged.map_err(|refusal| self.refused(me, refusal))
    }

    /// Session `id` and each session above it, nearest first.
    fn lineage_of(&self, id: SessionId) -> Vec<SessionId> {
        let store = self.ledger.store();
        let mut lineage = vec![id];
        let mut at = id;
        while lineage.len() < LINEAGE_MOST {
            let Ok(Some(link)) = rows::link_of(&store, at) else {
                break;
            };
            if lineage.contains(&link.parent) {
                break;
            }
            lineage.push(link.parent);
            at = link.parent;
        }
        lineage
    }

    /// The device that started session `id`, or the nearest session above it
    /// that a device started: where what its agent starts for the user opens.
    pub(in crate::server::hosted) fn device_over(&self, id: SessionId) -> Option<String> {
        self.lineage_of(id)
            .into_iter()
            .find_map(|id| self.starter_of(id))
    }

    /// Tells the user's window what session `me`'s agent did for them. The
    /// caller waits for nothing: with no window open, or one that closes before
    /// it has shown it, the host holds it, as long as it runs, for the next
    /// that opens. Call it inside the host's runtime.
    pub(crate) fn tell_user(self: &Arc<Self>, me: SessionId, did: AgentDid) {
        let Some(relay) = self.desktop.get().and_then(Weak::upgrade) else {
            return;
        };
        let Ok(told) = to_payload(&did) else {
            return;
        };
        let hosted = Arc::clone(self);
        tokio::spawn(async move {
            let found = tokio::task::spawn_blocking(move || hosted.desktop_caller(me));
            if let Ok(caller) = found.await {
                DesktopRelay::tell(relay, &caller, AGENT_DID, told).await;
            }
        });
    }

    /// Tells the user's window which session's agent restarted Floti, where one
    /// did: said once, by the host that started for it. Blocking: it reads
    /// `data` and the store. Call it inside the host's runtime.
    pub(crate) fn tell_who_restarted(self: &Arc<Self>, data: &Path) {
        let session = match restart::take_by(data) {
            Some(By::Session(session)) => Some(SessionId(session)),
            Some(By::Token(token)) => records::session_of_token(&self.ledger.store(), &token)
                .ok()
                .flatten(),
            None => None,
        };
        if let Some(session) = session {
            self.tell_user(session, AgentDid::Restarted);
        }
    }

    /// Session `me` as the relay to the user's window knows it.
    fn desktop_caller(&self, me: SessionId) -> DesktopCaller {
        DesktopCaller {
            lineage: self
                .lineage_of(me)
                .into_iter()
                .filter_map(|id| u64::try_from(id.0).ok())
                .collect(),
            starter: self.device_over(me),
        }
    }

    /// Gives the host the way to the user's window. Only the first given is
    /// kept.
    pub(crate) fn use_desktop(&self, relay: Weak<DesktopRelay>) {
        let _ = self.desktop.set(relay);
    }

    /// What session `session` is called on screen, which is what an agent is
    /// told too.
    pub(crate) fn name_shown(&self, session: u64) -> Option<String> {
        rows::name_shown(&self.ledger.store(), session_id(session)?)
            .ok()
            .flatten()
    }

    /// The number of the running session conversation `conversation` is in,
    /// if it is in one.
    pub(crate) fn runs_now(&self, conversation: &str) -> Result<Option<u64>, String> {
        Ok(self.running_with(conversation)?.map(|record| record.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan as Planning};

    const EVERY: [PermissionMode; 6] = [
        Planning,
        DontAsk,
        Manual,
        AcceptEdits,
        Auto,
        BypassPermissions,
    ];

    #[test]
    fn no_start_for_the_user_runs_in_more_than_its_callers_mode() {
        for caller in EVERY {
            for wanted in EVERY {
                let mode = capped_mode(Some(wanted), Some(caller), |_| true).expect("a mode");
                assert!(
                    strictness(mode) <= strictness(caller),
                    "{wanted:?} {caller:?}"
                );
                assert!(
                    strictness(mode) <= strictness(wanted),
                    "{wanted:?} {caller:?}"
                );
            }
        }
        // Nothing wanted is the caller's own, and bypass only when asked for.
        for caller in [Planning, DontAsk, Manual, AcceptEdits, Auto] {
            assert_eq!(capped_mode(None, Some(caller), |_| true), Some(caller));
        }
        assert_eq!(capped_mode(None, Some(BypassPermissions), |_| true), None);
    }

    #[test]
    fn a_caller_in_no_mode_gives_any_but_bypass() {
        assert_eq!(capped_mode(None, None, |_| true), None);
        assert_eq!(capped_mode(Some(Auto), None, |_| true), Some(Auto));
        assert_eq!(capped_mode(Some(BypassPermissions), None, |_| true), None);
    }

    #[test]
    fn a_backend_without_the_callers_mode_gets_the_widest_it_has_under_it() {
        let has = |modes: &'static [PermissionMode]| move |mode| modes.contains(&mode);
        assert_eq!(
            capped_mode(
                None,
                Some(Auto),
                has(&[Planning, AcceptEdits, BypassPermissions])
            ),
            Some(AcceptEdits)
        );
        // One with none under it is refused by the launch, never widened.
        assert_eq!(
            capped_mode(Some(BypassPermissions), Some(DontAsk), has(&[Manual])),
            Some(DontAsk)
        );
    }

    #[test]
    fn a_window_is_told_what_was_done_and_by_what_to_undo_it() {
        let told = |did: AgentDid| serde_json::to_value(did).expect("told");
        assert_eq!(
            told(AgentDid::Started { session: 7 }),
            serde_json::json!({ "did": "started", "session": 7 })
        );
        assert_eq!(
            told(AgentDid::Restarted),
            serde_json::json!({ "did": "restarted" })
        );
        assert_eq!(
            told(AgentDid::Renamed {
                conversation: "c".to_owned(),
                name: "Billing".to_owned(),
                before: None,
            }),
            serde_json::json!({
                "did": "renamed", "conversation": "c", "name": "Billing", "before": null
            })
        );
    }
}
