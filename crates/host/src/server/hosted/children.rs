//! Children: the sessions an agent starts, lists and stops through the
//! floti-agents tools, and what binds their lifetimes to their parents'.
//!
//! **Everything here works with no client attached.** A child is started by
//! the host for a session that asked, not by a client; nothing is attached to
//! it, it opens no panel, and a client quitting reaches it only through its
//! parent.
//!
//! **A start is judged before anything runs.** In this order: the agent, the
//! backend the agent allows and the host has, the folder (tracked, on the
//! path it leads to), the profile, the permission mode (the agent's, else
//! auto, held to the parent's only where the parent was launched in plan or
//! dont-ask, and bypass-permissions only under a parent launched in it), the
//! backend's ability to enforce every rule, then the limits
//! read afresh from the settings. Only a start that passes all of it spawns a
//! process, and only then is a worktree made, so a refused start writes
//! nothing. Starts are taken one at a time, so two calls cannot both pass a
//! limit that only one fits under, or choose the same worktree name.
//!
//! **A command child is a child that is no agent** ([`commands`]): a plain
//! command the caller runs on the user's shell with `agents_run`. It is
//! named, waited on, stopped and ended with its parent as an agent child is,
//! and counts toward none of the agent limits.
//!
//! **A resume is a start of an ended child.** It names one of the caller's
//! children, resolved among the caller's own rows (ended ones included), and
//! reopens it in its recorded folder through its backend's resume with the
//! task as its next turn. It is refused while the child runs, when anything
//! but the task is asked for, and when its folder, backend or conversation
//! cannot be reopened; then it is judged against the same limits and counts as
//! one more start and one more running child.
//!
//! **A child's row carries its links** (parent row, parent conversation,
//! name, agent, outlive, can_start), written when the session is. Counts and
//! names come from those rows, so they hold across a host restart, and a
//! parent that is resumed in its conversation finds its outliving children
//! again. A child a crash took is reopened with the same links, under the
//! session its parent runs as by then ([`Hosted::link_again`]).
//!
//! **A peer's message rides the same queue** ([`peer`]): any session sends
//! another live session the host runs a text, typed under a line naming the
//! sender, by the same delivery and gates as a parent's message to its
//! child. It reaches no child of the sender's and no parent of it: those have
//! `agents_send` and `agents_report`.
//!
//! **A client answers a session's permission prompt** ([`prompts`]) with the
//! agent's own key, under the same lock as what is typed into it.
//!
//! **Lifetimes follow the parent.** When a session ends, however it ends, the
//! children it did not start to outlive it end, and theirs with them
//! ([`end_children_at_exit`]); a host that starts after parents ended while
//! it was away ends the children they left ([`Hosted::end_orphans`]).

mod choice;
mod client;
pub(in crate::server::hosted) mod commands;
mod compose;
mod folders;
mod inbox;
mod news;
mod notices;
mod own;
mod own_profiles;
mod peer;
mod pictures;
mod prompts;
mod queue;
mod read;
mod ready;
mod rows;
mod send;
mod startup;
mod wait;

pub(crate) use choice::Starter;
pub(crate) use client::ConversationSource;
pub(crate) use commands::RunCommand;
pub(super) use compose::agent_composition;
use inbox::StoppedBy;
#[cfg(test)]
pub(crate) use inbox::{EventKind, Facts, News};
use notices::StartLimit;
pub(crate) use own::{AgentDid, LocalModelsUndo, OwnResumed};
pub(crate) use own_profiles::{ProfileWish, judged};
pub(crate) use peer::{PeerSent, PeerState, SendPeer, WaitCut};
#[cfg(test)]
pub(crate) use queue::Hold;
pub(crate) use queue::TakeBack;
pub(crate) use read::{ChildRead, ReadChild};
pub(crate) use ready::{READY_WITHIN, watch_starts};
pub(crate) use rows::NAME_SHOWN;
pub(super) use send::stop_and_wait;
pub(crate) use send::{ChildSent, SendChild, deliver_at_each_moment};
pub(crate) use startup::after_each_launch;
pub(crate) use wait::{Holding, WaitEnd, WaitFor, WaitRequest, Waited};

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::Duration;

use floti_protocol::BackendId;
use floti_protocol::channels::common::{LaunchedAs, PermissionMode};
use floti_protocol::channels::local_models::LOCAL_MODEL_PREFIX;
use floti_protocol::channels::sessions::{EffortLevel, Profile};
use tokio::sync::broadcast::{self, error::RecvError};

use super::{Hosted, Plan, lock, signals_of};
use crate::agent::availability::{Availability, BackendAvailability, Looking, presence};
use crate::agent::guidance::ChildInstructions;
use crate::agent::{
    AgentBackend, AgentToolServer, Composition, is_local_model_of, local_model_refused,
};
use crate::agent_cli::{SESSIONS_URL_VAR, TOKEN_VAR, URL_VAR};
use crate::agent_definitions::{
    AgentDefinition, BadDefinition, DEFAULT_AGENT_NAME, DefinitionLookup, DefinitionSource,
    NoDefinitions, default_definition, is_default_name,
};
use crate::desktop_cli::DESKTOP_URL_VAR;
use crate::platform::login_env::LoginEnv;
use crate::server::desktop_tools::DESKTOP_FAMILY;
use crate::server::floti_agents::FAMILY;
use crate::server::records::{self, ExitNotice};
use crate::server::session_tools::SESSIONS_FAMILY;
use crate::session::{ParentLink, SessionId, SessionOrigin, TermSize};
use crate::workspace::files::paths::resolves_inside;
use crate::workspace::settings;
use crate::workspace::worktrees::{self, Repository};

/// How long ending a child waits for it to be reported ended.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// The size a child's terminal starts at: no client is attached to it, and the
/// first terminal to report a size resizes it (`Session::resize`).
const CHILD_SIZE: (u16, u16) = (120, 32);

/// What the host keeps to start children: where agents come from, where the
/// `floti` executable is, and the one lock that takes starts one at a time.
pub(super) struct Children {
    agents: RwLock<Arc<dyn DefinitionSource>>,
    /// The folder holding the `floti` executable, put first on a session's
    /// PATH so that `floti agent` is found there.
    floti_dir: RwLock<Option<PathBuf>>,
    /// The PATH the host's sessions inherit.
    inherited_path: Option<OsString>,
    /// The user's login shell's variables, whose PATH a session's is built
    /// on in place of `inherited_path` once they are named.
    login_env: OnceLock<LoginEnv>,
    starting: Mutex<()>,
    /// One lock for each child being typed into, held for a whole turn.
    typing: Mutex<HashMap<SessionId, Arc<tokio::sync::Mutex<()>>>>,
    /// What the children are doing, as news for their parents, and what a
    /// wait sleeps on.
    news: news::Desk,
    /// The permission prompts the sessions have open.
    prompts: Mutex<prompts::Prompts>,
    /// The pictures clients have sent for messages to come.
    pictures: pictures::Pictures,
}

impl Children {
    /// Children running when the host started are taken from the keeper
    /// with `adopted`: their first pass is where they were, not news.
    pub(super) fn adopt(&self, adopted: impl IntoIterator<Item = SessionId>) {
        self.news.adopt(adopted);
    }

    /// The host has started: the notices of parents that are no longer
    /// running go.
    pub(super) fn clear_unowned_notices(&self, store: &crate::store::Store) {
        if let Err(err) = notices::remove_unowned(store) {
            log_line!("floti host: {err}");
        }
    }

    pub(super) fn new(inherited_env: &[(OsString, OsString)]) -> Self {
        Self {
            news: news::Desk::new(),
            prompts: Mutex::new(prompts::Prompts::since(crate::session::epoch_ms())),
            agents: RwLock::new(Arc::new(NoDefinitions)),
            floti_dir: RwLock::new(
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(PathBuf::from)),
            ),
            inherited_path: inherited_env
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
                .map(|(_, value)| value.clone()),
            login_env: OnceLock::new(),
            starting: Mutex::new(()),
            typing: Mutex::new(HashMap::new()),
            pictures: pictures::Pictures::default(),
        }
    }

    /// The host has started: what the last one was typing when it ended is not
    /// typed again. Call it before anything is delivered.
    pub(super) fn break_off_begun(&self, store: &crate::store::Store) -> crate::Result<()> {
        queue::break_off_begun(store).map(drop)
    }

    /// The host has started, and `lost` are the sessions the last one left:
    /// the parents of the commands among them are told.
    pub(super) fn commands_lost(&self, store: &crate::store::Store, lost: &[records::LostRow]) {
        news::commands_lost(store, lost);
    }

    /// Session `session`, whose launch folder is `launch`, was taken back from
    /// the keeper: the pictures the last host had not sent it go.
    pub(super) fn remove_unsent_pictures(
        &self,
        store: &crate::store::Store,
        session: SessionId,
        launch: &Path,
    ) {
        match queue::pictures_of(store, session) {
            Ok(sent) => pictures::remove_all_but(launch, &sent),
            Err(err) => log_line!("floti host: {err}"),
        }
    }

    /// The lock that takes sends to session `id` one turn at a time. A lock
    /// nobody holds is forgotten the next time one is asked for.
    fn typing_lock(&self, id: SessionId) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = lock(&self.typing);
        locks.retain(|held, turn| *held == id || Arc::strong_count(turn) > 1);
        Arc::clone(locks.entry(id).or_default())
    }

    /// `path` (the PATH the session would have) with the folder of the `floti`
    /// executable first.
    fn path_with_floti(&self, path: Option<&OsString>) -> Option<OsString> {
        let dir = self
            .floti_dir
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()?;
        let rest = path.map(std::env::split_paths).into_iter().flatten();
        std::env::join_paths(std::iter::once(dir).chain(rest)).ok()
    }

    fn agents(&self) -> Arc<dyn DefinitionSource> {
        Arc::clone(
            &self
                .agents
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

/// What `agents_start` asks for.
#[derive(Debug, Clone, Default)]
pub(crate) struct StartChild {
    pub task: String,
    pub agent: Option<String>,
    /// What `agent` was called before agents were called agents, which a
    /// session launched before the rename may still send. It is read as
    /// `agent`; the two naming different agents is refused.
    pub role: Option<String>,
    pub backend: Option<String>,
    pub folder: Option<String>,
    pub profile: Option<String>,
    pub name: Option<String>,
    /// The one-word name of the worktree to make for it. An agent that asks for
    /// a worktree makes one named after the child when this is `None`.
    pub worktree: Option<String>,
    pub outlive: bool,
    pub can_start: Option<bool>,
    /// The name of one of the caller's ended children to reopen. `task` is
    /// then its next turn, and nothing else about it can be asked for but the
    /// model and effort.
    pub resume: Option<String>,
    /// The model it runs, in place of its agent's or profile's.
    pub model: Option<String>,
    /// The effort level it runs with, in place of its agent's or profile's.
    pub effort: Option<String>,
}

/// What `agents_start` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChildStarted {
    pub name: String,
    pub backend: String,
    pub folder: String,
    pub branch: Option<String>,
    /// The name of the worktree made for it, when one was.
    pub worktree: Option<String>,
    /// The name it runs Remote Control under, when it does.
    pub remote_control: Option<String>,
    /// Its parent runs Remote Control and its backend has none: the name of
    /// that backend, for the answer to say the child runs without.
    pub no_remote_control: Option<String>,
}

/// What closing a session ends beyond itself, and what it leaves running.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Closing {
    /// The rows of the running agent-started sessions that end with it, each
    /// with the name its parent calls it.
    pub ending: Vec<(u64, String)>,
    /// The rows of the running ones started to outlive their parent, named
    /// the same way.
    pub outliving: Vec<(u64, String)>,
}

/// One running child, as `agents_list` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChildEntry {
    pub name: String,
    /// The agent it was started as; none for a command child.
    pub agent: Option<String>,
    /// The command line a command child runs, where any other child names
    /// its agent.
    pub command: Option<String>,
    pub backend: String,
    pub state: String,
    pub since: String,
    pub folder: String,
    pub branch: Option<String>,
    pub outlive: bool,
    pub can_start: bool,
    /// Whether it works in a worktree Floti made for it.
    pub worktree: bool,
}

/// One agent, as `agents_available` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentEntry {
    pub name: String,
    pub description: String,
    pub worktree: bool,
    pub can_start: bool,
    /// The backends it can run on that can run here now, in the order a
    /// start that names none takes them: the Ready ones in the agent's
    /// order, then the Unknown ones. A missing or signed-out one is never
    /// here.
    pub backends: Vec<String>,
    /// Every backend that can run it, in the agent's order, with whether it
    /// can run here now.
    pub states: Vec<BackendState>,
    /// The lines its file has that Floti no longer uses.
    pub unused_lines: Vec<String>,
}

/// A backend that can run an agent, and whether it can run here now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BackendState {
    pub backend: String,
    pub state: Availability,
    /// Why it cannot run here now, naming its CLI, when it cannot.
    pub reason: Option<String>,
}

/// What `agents_available` answers: the agents there are now, then the files that
/// are not agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentsAvailable {
    pub agents: Vec<AgentEntry>,
    /// The models of this computer, where one of the programs that run them is
    /// here.
    pub local_models: Option<LocalModelsAvailable>,
    pub bad: Vec<BadDefinition>,
}

/// The local models a child can be started on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalModelsAvailable {
    /// The programs that run them.
    pub backends: Vec<String>,
    /// Each as a start names it, and what it is called.
    pub models: Vec<(String, String)>,
}

/// What is left of the limits a session starts children under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LimitsLeft {
    pub children_per_parent: u32,
    pub children_left: u32,
    pub starts_per_parent: u32,
    pub starts_left: u32,
    pub sessions_per_host: u32,
    pub host_left: u32,
    /// The most command children a parent runs at once, counted apart from
    /// every agent limit.
    pub commands_per_parent: u32,
    /// How many more command children the parent runs.
    pub commands_left: u32,
    pub depth: u32,
    /// Why the session cannot start children at all, when it cannot.
    pub cannot_start: Option<String>,
}

/// What `agents_list` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChildrenListed {
    pub children: Vec<ChildEntry>,
    pub limits: LimitsLeft,
}

/// What `agents_stop` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChildStopped {
    pub name: String,
    /// The names of the agents below it that ended with it.
    pub also: Vec<String>,
    /// Whether it was kept, as one its parent expects to resume. It leaves
    /// every client's window either way.
    pub kept: bool,
}

impl Hosted {
    /// Where agents come from now.
    pub(crate) fn agent_source(&self) -> Arc<dyn DefinitionSource> {
        self.children.agents()
    }

    /// The installed backends `agent` can run on for a start no parent's
    /// mode holds back, in the agent's order: what a client lists. An agent
    /// file with a command line runs as a plain session, on the plain backend.
    pub(crate) fn agent_runs_on(&self, agent: &AgentDefinition) -> Vec<String> {
        if agent.command_line().is_some() {
            return vec![commands::PLAIN_BACKEND.to_owned()];
        }
        let mode = child_mode(agent.permission, None, None);
        agent
            .backends_on(&self.backends)
            .into_iter()
            .filter(|backend| agent.refusal_on(backend.as_ref(), mode).is_none())
            .map(|backend| backend_id_text(backend.id()))
            .collect()
    }

    /// Why none of the host's backends can run `agent` for a start no
    /// parent's mode holds back, as a sentence a client shows beside it, or
    /// `None` when one can: none it lists is installed, or none that is can
    /// enforce its rules.
    pub(crate) fn agent_cannot_run(&self, agent: &AgentDefinition) -> Option<String> {
        if !self.agent_runs_on(agent).is_empty() {
            return None;
        }
        let mode = child_mode(agent.permission, None, None);
        if let Some(first) = agent.backends_on(&self.backends).first() {
            return agent
                .refusal_on(first.as_ref(), mode)
                .map(|reason| format!("{reason}."));
        }
        let listed: Vec<String> = agent.backends.iter().map(backend_id_text).collect();
        Some(if listed.is_empty() {
            "This host has no agent backend that can run it.".to_owned()
        } else {
            format!(
                "Runs only on {}, which this host does not have.",
                listed.join(" or ")
            )
        })
    }

    /// The default agent the host makes from its backends, which a start
    /// with no agent gets while there is no file for it.
    pub(crate) fn built_in_default_agent(&self) -> AgentDefinition {
        default_definition(&self.backends)
    }

    /// Reads agents from `agents` from now on.
    pub(crate) fn use_agents(&self, agents: Arc<dyn DefinitionSource>) {
        *self
            .children
            .agents
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = agents;
    }

    /// The floti executable the sessions that start from now on run
    /// `floti hook` and `floti agent` with, or `None` when the host cannot
    /// tell where it is.
    pub(crate) fn floti_program(&self) -> Option<PathBuf> {
        self.children
            .floti_dir
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map(|dir| dir.join(format!("floti{}", std::env::consts::EXE_SUFFIX)))
    }

    /// Every session and plain terminal started from now on carries `login`'s
    /// variables (`session::env::login_launch_env`), and the PATH
    /// [`Hosted::give_agent_env`] gives a session is built on the login
    /// shell's. Only a launch waits for them.
    pub(crate) fn use_login_env(&self, login: LoginEnv) {
        self.sessions.use_login_env(login.clone());
        self.terminals.use_login_env(login.clone());
        let _ = self.children.login_env.set(login);
    }

    /// Puts `exe`'s folder on the PATH of the sessions that start from now
    /// on.
    pub(crate) fn use_floti(&self, exe: &std::path::Path) {
        if let Some(dir) = exe.parent() {
            *self
                .children
                .floti_dir
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dir.to_path_buf());
        }
    }

    /// Adds to a session's environment what its shell needs for `floti agent`,
    /// `floti session title` and `floti desktop`: its token, the address of
    /// each of those families it was given, and the PATH with the `floti`
    /// executable's folder first. Nothing for a launch given none of them.
    pub(super) fn give_agent_env(
        &self,
        env: &mut Vec<(OsString, OsString)>,
        servers: &[AgentToolServer],
    ) {
        let agents = servers.iter().find(|server| server.name == FAMILY);
        let sessions = servers.iter().find(|server| server.name == SESSIONS_FAMILY);
        let desktop = servers.iter().find(|server| server.name == DESKTOP_FAMILY);
        // One token per launch, whichever family it is read from.
        let Some(token) = agents.or(sessions).or(desktop).map(|server| &server.token) else {
            return;
        };
        let path = env
            .iter()
            .rev()
            .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
            .map(|(_, value)| value.clone())
            .or_else(|| self.login_path())
            .or_else(|| self.children.inherited_path.clone());
        set_env(env, TOKEN_VAR, OsString::from(token));
        if let Some(agents) = agents {
            set_env(env, URL_VAR, OsString::from(&agents.url));
        }
        if let Some(sessions) = sessions {
            set_env(env, SESSIONS_URL_VAR, OsString::from(&sessions.url));
        }
        if let Some(desktop) = desktop {
            set_env(env, DESKTOP_URL_VAR, OsString::from(&desktop.url));
        }
        if let Some(path) = self.children.path_with_floti(path.as_ref()) {
            set_env(env, "PATH", path);
        }
    }

    /// The login shell's PATH, once read, waiting while it is being read.
    fn login_path(&self) -> Option<OsString> {
        let login = self.children.login_env.get()?.wait()?;
        login
            .iter()
            .rev()
            .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
            .map(|(_, value)| value.clone())
    }

    /// The value of the variable `name` where the host's sessions run: as the
    /// login shell gives it, or as the host has it.
    pub(crate) fn variable(&self, name: &str) -> Option<String> {
        let login = self.children.login_env.get().and_then(LoginEnv::wait);
        let given = login.iter().flat_map(|vars| vars.iter().rev());
        given
            .filter(|(named, _)| named == name)
            .map(|(_, value)| value.clone())
            .next()
            .or_else(|| std::env::var_os(name))
            .and_then(|value| value.into_string().ok())
            .filter(|value| !value.is_empty())
    }

    /// Starts a child of `parent` on `request`, or says why it cannot: the
    /// sentence a model reads.
    ///
    /// # Errors
    ///
    /// A sentence naming what was refused. Nothing has started then.
    pub(crate) fn start_child(
        &self,
        parent: SessionId,
        request: StartChild,
    ) -> Result<ChildStarted, String> {
        // One start at a time: the limits are counted and then spent.
        let _starting = lock(&self.children.starting);
        if self.sessions.get(parent).is_none() {
            return Err("Your session has ended, so it starts no more agents.".to_owned());
        }
        let facts =
            rows::parent_facts(&self.ledger.store(), parent).map_err(|err| err.to_string())?;
        if request.resume.is_some() {
            return self.resume_child(parent, &facts, request);
        }

        let agent = self.definition_for(asked_agent(&request)?)?;
        let base = PathBuf::from(&facts.cwd);
        let wants_worktree = request.worktree.is_some() || agent.worktree;
        let (folder, repository) =
            self.start_folder(parent, &base, request.folder.as_deref(), wants_worktree)?;
        let profile = self.start_profile(request.profile.as_deref(), Some(&agent), &folder)?;
        // A backend is chosen for the mode the agent names. The auto a child
        // gets when it names none is each backend's own, so it rules none out.
        let agent_mode = child_mode(agent.permission, facts.permission_mode, None);
        let backend = self.backend_for(
            &agent,
            request.backend.as_deref(),
            agent_mode,
            Starter::Child,
            ModelWish {
                asked: request.model.as_deref(),
                profile: profile.as_ref(),
            },
        )?;

        let mode = child_mode(
            agent
                .permission
                .or_else(|| profile.as_ref().and_then(|profile| profile.permission_mode)),
            facts.permission_mode,
            backend.unattended_mode(),
        );
        let mut composition =
            compose::agent_composition(&agent, backend.as_ref(), profile.as_ref(), mode)
                .map_err(|reason| format!("{reason}, so no agent was started."))?;
        self.choose_model(&mut composition, &request, backend.as_ref())?;
        composition.unattended = true;
        // What the child is told of the session that started it. An agent with
        // no MCP tools has no `agents_report` and is not told of it.
        composition.child =
            Some(self.child_instructions(parent, Some(&agent.name), backend.as_ref()));

        let can_start = request.can_start.unwrap_or(agent.can_start);
        let (name, limits_error) = {
            let store = self.ledger.store();
            let settings = settings::read(store.connection()).map_err(|err| err.to_string())?;
            let existing = rows::children_of(&store, parent, facts.conversation_id.as_deref())
                .map_err(|err| err.to_string())?;
            let on_host = self.agents_on_host(&store)?;
            // Command children are no agents: they fill no agent limit.
            let agents: Vec<&rows::ChildRow> = existing
                .iter()
                .filter(|child| !child.is_command())
                .collect();
            let running: Vec<&rows::ChildRow> = agents
                .iter()
                .copied()
                .filter(|child| child.running && self.sessions.get(child.id).is_some())
                .collect();
            let starts = starts_made(&store, parent, &facts, &agents)?;
            let limits_error = judge(&settings, &facts, &running, &starts, &on_host).err();
            let wanted = request.name.as_deref().unwrap_or(&agent.name);
            (
                unique_child_name(wanted, existing.iter().map(|child| child.name.as_str())),
                limits_error,
            )
        };
        if let Some(refusal) = limits_error {
            return Err(self.refused(parent, refusal));
        }

        // Everything is judged: only now is anything written.
        let made = match (&repository, wants_worktree) {
            (Some(repository), true) => Some(
                repository
                    .make(&folder, request.worktree.as_deref().unwrap_or(&name))
                    .map_err(|problem| format!("{problem} No agent was started."))?,
            ),
            _ => None,
        };
        let project_path = self.known_project(&folder.display().to_string());
        let run_folder = made
            .as_ref()
            .map_or_else(|| folder.clone(), |made| made.folder.clone());
        let outlive = request.outlive;
        let backend_id = backend.id().clone();
        let tells_its_start = backend.status_origin().tells_its_start();
        let remote_control = compose::inherited_remote_control(
            facts.remote_control_name.as_deref(),
            &name,
            backend.as_ref(),
        );
        let no_remote_control = remote_control
            .backend_has_none
            .then(|| backend.name().to_owned());
        let launched = self.run(
            Plan {
                backend,
                folder: run_folder,
                name: name.clone(),
                prompt: Some(request.task),
                composition,
                model_asked: request.model.is_some(),
                resume: None,
                families_off: Vec::new(),
                origin: SessionOrigin {
                    project_path,
                    profile_id: profile.as_ref().and_then(|p| i64::try_from(p.id).ok()),
                    permission_mode: mode.map(records::permission_mode_name),
                    branch: None,
                    remote_control_name: remote_control.name.clone(),
                    agent: Some(agent.name.clone()),
                    launched: Some(LaunchedAs {
                        agent_file: self.agent_file(&agent),
                        ..LaunchedAs::default()
                    }),
                    goes_on: None,
                    started_by: None,
                    parent: Some(ParentLink {
                        session: parent,
                        conversation_id: facts.conversation_id.clone(),
                        name: name.clone(),
                        command: None,
                        outlive,
                        can_start,
                        worktree: made.is_some(),
                    }),
                },
            },
            TermSize::new(CHILD_SIZE.0, CHILD_SIZE.1),
            None,
        );
        let launched = match launched {
            Ok(launched) => launched,
            Err(reason) => {
                // A worktree made for a child that never started holds no work.
                if let Some(Err(err)) = made.as_ref().map(worktrees::Made::discard) {
                    log_line!("floti host: {err}");
                }
                self.launch_failed(
                    &rows::Link {
                        name: name.clone(),
                        parent,
                        conversation: facts.conversation_id.clone(),
                    },
                    &reason,
                );
                return Err(reason);
            }
        };

        self.end_with_gone_parent(parent, outlive, launched.session.id)?;
        self.child_launched(launched.session.id, tells_its_start);
        // A start of that name that failed before is behind it.
        self.launch_notices_of_started(parent, &name);
        Ok(ChildStarted {
            name,
            backend: backend_id_text(&backend_id),
            folder: launched.session.cwd,
            branch: launched.session.branch,
            worktree: made.map(|made| made.name),
            remote_control: remote_control.name,
            no_remote_control,
        })
    }

    /// The folder a start by `parent` runs in and the repository it is in:
    /// one the host tracks, `asked` or else `base`, and one no other session
    /// has as its worktree. One that `wants_worktree` has to be in a
    /// repository.
    fn start_folder(
        &self,
        parent: SessionId,
        base: &Path,
        asked: Option<&str>,
        wants_worktree: bool,
    ) -> Result<(PathBuf, Option<Repository>), String> {
        let folder = folders::child_folder(&self.ledger.shared_store(), base, asked)?;
        // A worktree is asked for by name or by the agent. Anywhere in a
        // repository a start must also leave alone a worktree another session
        // works in.
        let repository = if wants_worktree {
            Some(
                Repository::of(&folder)
                    .map_err(|problem| format!("{problem} No agent was started."))?,
            )
        } else {
            Repository::of(&folder).ok()
        };
        if let Some(repository) = &repository {
            self.refuse_shared_worktree(repository, &folder, parent)?;
        }
        Ok((folder, repository))
    }

    /// The profile a start in `folder` runs under: the one `named`, else its
    /// agent's, else the one whose folder holds `folder`.
    fn start_profile(
        &self,
        named: Option<&str>,
        agent: Option<&AgentDefinition>,
        folder: &Path,
    ) -> Result<Option<Profile>, String> {
        match (named, agent.filter(|agent| agent.profile.is_some())) {
            (Some(named), _) => {
                let profiles =
                    rows::profiles(&self.ledger.store()).map_err(|err| err.to_string())?;
                folders::profile_named(&profiles, named).map(Some)
            }
            (None, Some(agent)) => self
                .agents_profile(agent)
                .map_err(|problem| format!("{problem} No agent was started.")),
            (None, None) => folders::profile_holding(&self.ledger.store(), folder)
                .map_err(|err| err.to_string()),
        }
    }

    /// Puts the model and effort `request` names over `composition`'s, for a
    /// start on `backend`. An effort the agent or profile chose goes when the
    /// model named has no such level.
    ///
    /// # Errors
    ///
    /// A sentence when the model is another backend's, or the model has no
    /// such level.
    fn choose_model(
        &self,
        composition: &mut Composition,
        request: &StartChild,
        backend: &dyn AgentBackend,
    ) -> Result<(), String> {
        let listed = |choices: &[String]| {
            if choices.is_empty() {
                String::new()
            } else {
                format!(" It takes: {}.", choices.join(", "))
            }
        };
        let model = request.model.as_deref().map(str::trim);
        if let Some(model) = model.filter(|model| !model.is_empty()) {
            if super::belongs_elsewhere(model, backend, &self.backends) {
                return Err(format!(
                    "{} has no model {model}.{} No agent was started.",
                    backend.name(),
                    listed(&backend.models())
                ));
            }
            if let Some(refusal) = local_model_refused(backend, Some(model)) {
                return Err(format!("{refusal} No agent was started."));
            }
            composition.model = Some(model.to_owned());
        }
        if request.model.is_none() && request.effort.is_none() {
            return Ok(());
        }
        let takes = match composition.model.as_deref() {
            Some(model) => backend.efforts_of(model),
            None => backend.efforts_for_start(),
        };
        let Some(asked) = request.effort.as_deref() else {
            composition.effort = composition
                .effort
                .take()
                .filter(|effort| takes.contains(effort));
            return Ok(());
        };
        match EffortLevel::parse(asked).filter(|effort| takes.contains(effort)) {
            Some(effort) => {
                composition.effort = Some(effort);
                Ok(())
            }
            None => {
                let words: Vec<String> = takes.iter().map(ToString::to_string).collect();
                Err(format!(
                    "{} has no effort level {asked}{}.{} No agent was started.",
                    backend.name(),
                    composition
                        .model
                        .as_deref()
                        .map(|model| format!(" with {model}"))
                        .unwrap_or_default(),
                    listed(&words)
                ))
            }
        }
    }

    /// A limit refused a start of `parent`: the notice it leaves stands for
    /// the person. Answers the sentence the refusal is told in.
    fn refused(&self, parent: SessionId, refusal: Refusal) -> String {
        self.limit_refused(
            parent,
            notices::Limit {
                limit: refusal.limit,
                text: &refusal.text,
                allow_more: refusal.allow_more,
            },
        )
    }

    /// The parent may have ended while a child started, after the exit notice
    /// that would have ended the child had already been handled: the child
    /// that was not to outlive it ends now.
    fn end_with_gone_parent(
        &self,
        parent: SessionId,
        outlive: bool,
        child: u64,
    ) -> Result<(), String> {
        if outlive || self.parent_runs(parent) {
            return Ok(());
        }
        if let Some(session) = super::session_id(child).and_then(|id| self.sessions.get(id)) {
            self.note_stopped(session.id(), StoppedBy::Floti, false);
            if let Err(err) = session.end_now() {
                log_line!("floti host: {err}");
            }
        }
        Err(
            "Your session ended while the agent was starting, so the agent ended with it."
                .to_owned(),
        )
    }

    /// Reopens `parent`'s ended child named by `request.resume` in the folder
    /// it worked in, through its backend's own resume of its conversation,
    /// with the task as its next turn and its agent's instructions composed
    /// again. It is judged as a start is, against the same limits, and is one
    /// more start and one more running child. It keeps its name, parent link,
    /// outlive and can_start; only its model and effort can be asked for.
    ///
    /// # Errors
    ///
    /// A sentence naming what was refused. Nothing has started then.
    fn resume_child(
        &self,
        parent: SessionId,
        facts: &rows::ParentFacts,
        request: StartChild,
    ) -> Result<ChildStarted, String> {
        // Held until the child runs, as every reopening of a conversation is,
        // so a person's resume or restore of the same conversation and this
        // one never both start it.
        let _reopening = lock(&self.reopening);
        let wanted = request.resume.as_deref().unwrap_or_default().trim();
        let also: Vec<&str> = [
            ("agent", &request.agent),
            ("role", &request.role),
            ("backend", &request.backend),
            ("folder", &request.folder),
            ("profile", &request.profile),
            ("worktree", &request.worktree),
            ("name", &request.name),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.is_some().then_some(key))
        .collect();
        if !also.is_empty() {
            return Err(format!(
                "A resumed child keeps its own agent, backend, folder, profile, worktree and name, so resume takes only the task, model and effort, and you also gave {}. No agent was started.",
                also.join(", ")
            ));
        }

        let (settings, existing, on_host) = {
            let store = self.ledger.store();
            (
                settings::read(store.connection()).map_err(|err| err.to_string())?,
                rows::children_of(&store, parent, facts.conversation_id.as_deref())
                    .map_err(|err| err.to_string())?,
                self.agents_on_host(&store)?,
            )
        };
        let agents: Vec<&rows::ChildRow> = existing
            .iter()
            .filter(|child| !child.is_command())
            .collect();
        let running: Vec<&rows::ChildRow> = agents
            .iter()
            .copied()
            .filter(|child| child.running && self.sessions.get(child.id).is_some())
            .collect();
        // The newest row of that name is the child: a resume adds a row under
        // the same name.
        let Some(child) = existing
            .iter()
            .rev()
            .find(|child| child.name.eq_ignore_ascii_case(wanted))
        else {
            return Err(not_found(wanted, &running));
        };
        let name = &child.name;
        if child.is_command() {
            return Err(format!(
                "{name} is a command child, and a command is not resumed. Run it again with agents_run. No agent was started."
            ));
        }
        if running.iter().any(|runs| runs.id == child.id) {
            return Err(format!(
                "{name} is still running, so it cannot be resumed. Wait for news from it, or stop it first. No agent was started."
            ));
        }
        let Some(conversation_id) = child.conversation_id.clone() else {
            return Err(format!(
                "Floti never learned which conversation {name} had, so it cannot be resumed. No agent was started."
            ));
        };
        // A person may have reopened its conversation outside this family
        // (restored from the restore page, or resumed from History), as a
        // session with no parent link that children_of never finds.
        if let Some(runs) = self.running_with(&conversation_id)? {
            return Err(format!(
                "{name} is already running as \"{}\" (session {}), so it was not resumed. No agent was started.",
                self.name_shown(runs.id).unwrap_or_default(),
                runs.id
            ));
        }
        let backend_id = BackendId::new(&child.backend);
        let Some(backend) = self.find_backend(&backend_id).map(Arc::clone) else {
            return Err(format!(
                "{name} ran on `{}`, which this Floti host does not have, so it cannot be resumed. No agent was started.",
                child.backend
            ));
        };
        if backend.resumer().is_none() {
            return Err(format!(
                "{} cannot reopen a conversation, so {name} cannot be resumed. No agent was started.",
                backend.name()
            ));
        }
        let recorded = PathBuf::from(&child.cwd);
        if !recorded.is_dir() {
            return Err(format!(
                "{} is no longer on disk, so {name} cannot be resumed. No agent was started.",
                recorded.display()
            ));
        }
        let folder = folders::child_folder(&self.ledger.shared_store(), &recorded, None)
            .map_err(|problem| format!("{problem} {name} was not resumed."))?;
        if let Ok(repository) = Repository::of(&folder) {
            self.refuse_shared_worktree(&repository, &folder, parent)
                .map_err(|problem| format!("{name} was not resumed: {problem}"))?;
        }

        let profile = child
            .profile_id
            .and_then(|id| u64::try_from(id).ok())
            .and_then(|id| {
                records::read_profile(&self.ledger.store(), id)
                    .ok()
                    .flatten()
            });
        let mode = child_mode(
            child.permission_mode,
            facts.permission_mode,
            backend.unattended_mode(),
        );
        let mut composition = super::composition_of(profile.as_ref(), backend.id());
        composition.permission_mode = mode;
        let mut agent_file = None;
        if let Some(agent) = child.agent.as_deref() {
            let (reopened, warning) =
                self.reopen_as_agent(agent, backend.as_ref(), profile.as_ref(), mode)?;
            if let Some(reopened) = reopened {
                composition = reopened.composition;
                agent_file = reopened.file;
            }
            if let Some(warning) = warning {
                log_line!("floti host: {name}: {warning}");
            }
        }
        self.choose_model(&mut composition, &request, backend.as_ref())?;
        composition.unattended = true;
        // A reopened child is told again of the session that started it.
        composition.child =
            Some(self.child_instructions(parent, child.agent.as_deref(), backend.as_ref()));
        let starts = starts_made(&self.ledger.store(), parent, facts, &agents)?;
        judge(&settings, facts, &running, &starts, &on_host)
            .map_err(|refusal| self.refused(parent, refusal))?;

        // Everything is judged: only now does anything run.
        let remote_control = compose::inherited_remote_control(
            facts.remote_control_name.as_deref(),
            name,
            backend.as_ref(),
        );
        let no_remote_control = remote_control
            .backend_has_none
            .then(|| backend.name().to_owned());
        let tells_its_start = backend.status_origin().tells_its_start();
        let link = ParentLink {
            session: parent,
            conversation_id: facts.conversation_id.clone(),
            name: name.clone(),
            command: None,
            outlive: rows::outlive_as_started(&self.ledger.store(), child.id)
                .map_err(|err| err.to_string())?,
            can_start: child.can_start,
            worktree: child.worktree,
        };
        let launched = self.run(
            Plan {
                backend,
                folder: folder.clone(),
                name: name.clone(),
                prompt: Some(request.task),
                composition,
                model_asked: request.model.is_some(),
                resume: Some(conversation_id),
                families_off: Vec::new(),
                origin: SessionOrigin {
                    project_path: self.known_project(&folder.display().to_string()),
                    profile_id: profile.as_ref().and_then(|p| i64::try_from(p.id).ok()),
                    permission_mode: mode.map(records::permission_mode_name),
                    branch: None,
                    goes_on: Some(child.id),
                    started_by: None,
                    remote_control_name: remote_control.name.clone(),
                    // The default keeps its own name, whatever an earlier
                    // host called it.
                    agent: child.agent.as_deref().map(|agent| {
                        if is_default_name(agent) {
                            DEFAULT_AGENT_NAME.to_owned()
                        } else {
                            agent.to_owned()
                        }
                    }),
                    launched: Some(LaunchedAs {
                        agent_file,
                        ..LaunchedAs::default()
                    }),
                    parent: Some(link.clone()),
                },
            },
            TermSize::new(CHILD_SIZE.0, CHILD_SIZE.1),
            None,
        );
        let launched = match launched {
            Ok(launched) => launched,
            Err(reason) => {
                // The parent is told in the answer, and again as news: a
                // wait it is in hears that the agent never ran.
                self.launch_failed(
                    &rows::Link {
                        name: name.clone(),
                        parent,
                        conversation: facts.conversation_id.clone(),
                    },
                    &reason,
                );
                return Err(reason);
            }
        };
        self.child_reopened(&link, launched.session.id, tells_its_start)?;
        Ok(ChildStarted {
            name: name.clone(),
            backend: backend_id_text(&backend_id),
            folder: launched.session.cwd,
            branch: launched.session.branch,
            worktree: child
                .worktree
                .then(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
                .flatten(),
            remote_control: remote_control.name,
            no_remote_control,
        })
    }

    /// What a child of `parent` on `backend`, started as `agent`, is told of
    /// the session that started it. An agent with no MCP tools has no
    /// `agents_report` and is not told of it.
    pub(super) fn child_instructions(
        &self,
        parent: SessionId,
        agent: Option<&str>,
        backend: &dyn AgentBackend,
    ) -> ChildInstructions {
        ChildInstructions {
            parent: rows::name_shown(&self.ledger.store(), parent)
                .ok()
                .flatten()
                .unwrap_or_default(),
            agent: agent.and_then(named_agent),
            reports: backend.tool_support().mcp_tools,
        }
    }

    /// The child `link` binds runs again as session `child`, resumed by its
    /// parent or restored: what follows the launch of either.
    ///
    /// # Errors
    ///
    /// A sentence when its parent ended meanwhile, and it with it.
    pub(super) fn child_reopened(
        &self,
        link: &ParentLink,
        child: u64,
        tells_its_start: bool,
    ) -> Result<(), String> {
        self.end_with_gone_parent(link.session, link.outlive, child)?;
        self.child_launched(child, tells_its_start);
        // It is its running row: the stopped rows of its name are no longer
        // kept.
        let named = rows::children_of(
            &self.ledger.store(),
            link.session,
            link.conversation_id.as_deref(),
        );
        match named {
            Ok(children) => {
                let earlier: Vec<SessionId> = children
                    .iter()
                    .filter(|row| row.name.eq_ignore_ascii_case(&link.name))
                    .map(|row| row.id)
                    .collect();
                self.unkeep(&earlier);
            }
            Err(err) => log_line!("floti host: {err}"),
        }
        // Whatever it ended, failed to start or reported with is behind it.
        self.notices_of_resumed(link.session, &link.name);
        Ok(())
    }

    /// What binds ended child `child`, whose row says `link`, to its parent
    /// now that it is reopened. Its parent is the session `link` names while
    /// that runs, else the one that runs the conversation that session was in
    /// last, else the one that runs the conversation it was in when it
    /// started the child.
    ///
    /// With none of them running the child keeps the link it had and outlives
    /// the parent it lost, so it is not ended as that one's: it runs on by
    /// itself until the parent is back ([`Self::goes_on`]), which it then
    /// outlives or not as it was started to.
    ///
    /// # Errors
    ///
    /// A sentence when the host's record cannot be read.
    pub(super) fn link_again(
        &self,
        child: SessionId,
        link: &ParentLink,
    ) -> Result<ParentLink, String> {
        let said = |err: crate::Error| err.to_string();
        let parent = if self.parent_runs(link.session) {
            Some(link.session)
        } else {
            let last =
                records::current_conversation(&self.ledger.store(), link.session).map_err(said)?;
            let mut found = None;
            for conversation in last.iter().chain(&link.conversation_id) {
                if found.is_none() {
                    found = self.running_with(conversation)?;
                }
            }
            found.and_then(|parent| super::session_id(parent.id))
        };
        let store = self.ledger.store();
        Ok(match parent {
            Some(parent) => ParentLink {
                session: parent,
                conversation_id: records::current_conversation(&store, parent).map_err(said)?,
                outlive: rows::outlive_as_started(&store, child).map_err(said)?,
                ..link.clone()
            },
            None => ParentLink {
                outlive: true,
                ..link.clone()
            },
        })
    }

    /// Refuses a start in a folder inside an agent worktree that a running
    /// session other than `caller` works in: one checkout, one agent.
    fn refuse_shared_worktree(
        &self,
        repository: &Repository,
        folder: &Path,
        caller: SessionId,
    ) -> Result<(), String> {
        let Some(root) = repository.worktree_holding(folder) else {
            return Ok(());
        };
        let running =
            rows::running_sessions(&self.ledger.store()).map_err(|err| err.to_string())?;
        let holder = running
            .into_iter()
            .filter(|session| session.id != caller && self.sessions.get(session.id).is_some())
            .find(|session| resolves_inside(&root, Path::new(&session.cwd)));
        match holder {
            Some(holder) => Err(format!(
                "{} is inside the worktree {}, where the agent {} works, so no agent starts there. Start yours in a worktree of its own: name one with worktree.",
                folder.display(),
                root.display(),
                holder.label
            )),
            None => Ok(()),
        }
    }

    /// Calls `parent`'s running child `name` by the name `to`, made one word
    /// as a start's is, from now on: in its news, to a wait and in the user's
    /// window. A name the user gave the session stays what the window shows.
    /// Answers the name it had and the one it has.
    ///
    /// # Errors
    ///
    /// A sentence when `name` is not one of `parent`'s running children, or
    /// `to` is empty or another child's.
    pub(crate) fn rename_child(
        &self,
        parent: SessionId,
        name: &str,
        to: &str,
    ) -> Result<(String, String), String> {
        if to.trim().is_empty() {
            return Err("Give the new name in name.".to_owned());
        }
        let _starting = lock(&self.children.starting);
        let to = unique_child_name(to, []);
        let facts =
            rows::parent_facts(&self.ledger.store(), parent).map_err(|err| err.to_string())?;
        let conversation = facts.conversation_id.as_deref();
        let existing = rows::children_of(&self.ledger.store(), parent, conversation)
            .map_err(|err| err.to_string())?;
        let running: Vec<&rows::ChildRow> = existing
            .iter()
            .filter(|child| child.running && self.sessions.get(child.id).is_some())
            .collect();
        let Some(child) = running
            .iter()
            .find(|child| child.name.eq_ignore_ascii_case(name.trim()))
        else {
            return Err(not_found(name, &running));
        };
        if existing.iter().any(|other| {
            other.name.eq_ignore_ascii_case(&to) && !other.name.eq_ignore_ascii_case(&child.name)
        }) {
            return Err(format!(
                "You already have an agent named {to}, so {} was not renamed.",
                child.name
            ));
        }
        let labels = self.taken_labels(Some(child.id));
        let shown = super::unique_session_name(&to, labels.iter().map(String::as_str));
        rows::rename_child(
            &self.ledger.store(),
            parent,
            conversation,
            &child.name,
            &to,
            (child.id, &shown),
        )
        .map_err(|err| err.to_string())?;
        // Listed with its row, as a title is.
        self.title_revision
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.children.news.notices_moved();
        Ok((child.name.clone(), to))
    }

    /// `parent`'s running children and what is left of its limits.
    ///
    /// # Errors
    ///
    /// A sentence when the host's record cannot be read.
    pub(crate) fn list_children(&self, parent: SessionId) -> Result<ChildrenListed, String> {
        let store = self.ledger.store();
        let facts = rows::parent_facts(&store, parent).map_err(|err| err.to_string())?;
        let settings = settings::read(store.connection()).map_err(|err| err.to_string())?;
        let existing = rows::children_of(&store, parent, facts.conversation_id.as_deref())
            .map_err(|err| err.to_string())?;
        let on_host = self.agents_on_host(&store)?;
        // Command children are listed with their command, but they are no
        // agents and fill no agent limit.
        let agents: Vec<&rows::ChildRow> = existing
            .iter()
            .filter(|child| !child.is_command())
            .collect();
        let starts = starts_made(&store, parent, &facts, &agents)?.len();
        let mut children = Vec::new();
        for child in existing.iter() {
            let Some(session) = self.sessions.get(child.id).filter(|_| child.running) else {
                continue;
            };
            let backend = self.find_backend(&BackendId::new(&child.backend));
            let (reported, _) = signals_of(&session, backend);
            let state = reported.map_or_else(|| "running".to_owned(), |status| state_word(&status));
            children.push(ChildEntry {
                name: child.name.clone(),
                agent: child.agent.clone(),
                command: child.command.clone(),
                backend: child.backend.clone(),
                state,
                since: child.started_at.clone(),
                folder: child.cwd.clone(),
                branch: child.branch.clone(),
                outlive: child.outlive,
                can_start: child.can_start,
                worktree: child.worktree,
            });
        }
        let commands = children
            .iter()
            .filter(|child| child.command.is_some())
            .count();
        let running = u32::try_from(children.len() - commands).unwrap_or(u32::MAX);
        let commands = u32::try_from(commands).unwrap_or(u32::MAX);
        let made = u32::try_from(starts).unwrap_or(u32::MAX);
        let on_host = u32::try_from(on_host.len()).unwrap_or(u32::MAX);
        let starts_allowed = settings
            .agent_starts_per_parent
            .saturating_add(facts.extra_starts);
        Ok(ChildrenListed {
            children,
            limits: LimitsLeft {
                children_per_parent: settings.agent_children_per_parent,
                children_left: settings.agent_children_per_parent.saturating_sub(running),
                starts_per_parent: starts_allowed,
                starts_left: starts_allowed.saturating_sub(made),
                sessions_per_host: settings.agent_sessions_per_host,
                host_left: settings.agent_sessions_per_host.saturating_sub(on_host),
                commands_per_parent: settings.agent_commands_per_parent,
                commands_left: settings.agent_commands_per_parent.saturating_sub(commands),
                depth: settings.agent_depth,
                cannot_start: depth_refusal(&settings, &facts),
            },
        })
    }

    /// Ends `parent`'s running child called `name` and every agent below it.
    /// With `keep` the child is recorded as kept, as one its parent expects
    /// to resume; kept or not, it leaves every client's window at once and its
    /// parent can resume it by name. The agents below it are never kept. A name that is not
    /// one of `parent`'s running children is not found: nothing else is
    /// looked at.
    ///
    /// # Errors
    ///
    /// A sentence when `name` is not one of `parent`'s running children.
    pub(crate) fn stop_child(
        &self,
        parent: SessionId,
        name: &str,
        keep: bool,
    ) -> Result<ChildStopped, String> {
        let (target, below) = {
            let store = self.ledger.store();
            let facts = rows::parent_facts(&store, parent).map_err(|err| err.to_string())?;
            let existing = rows::children_of(&store, parent, facts.conversation_id.as_deref())
                .map_err(|err| err.to_string())?;
            let running: Vec<&rows::ChildRow> = existing
                .iter()
                .filter(|child| child.running && self.sessions.get(child.id).is_some())
                .collect();
            let Some(target) = running
                .iter()
                .find(|child| child.name.eq_ignore_ascii_case(name.trim()))
            else {
                return Err(not_found(name, &running));
            };
            let below = rows::descendants(&store, target.id).map_err(|err| err.to_string())?;
            (target.id, below)
        };
        let target_name = self.child_name(target).unwrap_or_else(|| name.to_owned());
        let mut ending: Vec<(SessionId, String)> = below
            .into_iter()
            .filter(|child| child.running)
            .map(|child| (child.id, child.name))
            .collect();
        let also: Vec<String> = ending.iter().map(|(_, name)| name.clone()).collect();
        ending.push((target, target_name.clone()));
        let sessions: Vec<_> = ending
            .iter()
            .filter_map(|(id, _)| self.sessions.get(*id))
            .collect();
        // The agent named is stopped by its parent; the ones it started end
        // because it did, which is Floti's doing.
        for session in &sessions {
            if session.id() == target {
                self.note_stopped(session.id(), StoppedBy::Parent, keep);
            } else {
                self.note_stopped(session.id(), StoppedBy::Floti, false);
            }
        }
        self.stop_before_end(&sessions);
        for session in &sessions {
            if let Err(err) = session.end_now() {
                log_line!("floti host: {err}");
            }
        }
        for session in &sessions {
            session.wait_exit(STOP_WAIT);
        }
        // A person's stop that came first decides whether it is kept.
        let kept = records::is_kept(&self.ledger.store(), target).unwrap_or(keep);
        Ok(ChildStopped {
            name: target_name,
            also,
            kept,
        })
    }

    /// What closing session `id` ends beyond itself and what keeps running,
    /// for the question that asks before it does. Nothing is ended here.
    pub(crate) fn closing(&self, id: u64) -> Closing {
        let plan = super::session_id(id)
            .map(|id| rows::close_plan(&self.ledger.store(), id))
            .transpose()
            .unwrap_or_else(|err| {
                log_line!("floti host: {err}");
                None
            })
            .unwrap_or_default();
        let row_id = |id: SessionId| u64::try_from(id.0).ok();
        Closing {
            ending: plan
                .ending
                .into_iter()
                .filter_map(|(id, name)| Some((row_id(id)?, name)))
                .collect(),
            outliving: plan
                .outliving
                .into_iter()
                .filter_map(|(id, name)| Some((row_id(id)?, name)))
                .collect(),
        }
    }

    /// Ends the children of `parent` that were not started to outlive it.
    pub(crate) fn end_children_of(&self, parent: SessionId) {
        let children = match rows::ending_with(&self.ledger.store(), parent) {
            Ok(children) => children,
            Err(err) => {
                log_line!("floti host: {err}");
                return;
            }
        };
        let sessions: Vec<_> = children
            .iter()
            .filter_map(|id| self.sessions.get(*id))
            .collect();
        for session in &sessions {
            self.note_stopped(session.id(), StoppedBy::Floti, false);
        }
        self.stop_before_end(&sessions);
        for session in &sessions {
            if let Err(err) = session.end_now() {
                log_line!("floti host: {err}");
            }
        }
    }

    /// Ends every running child whose parent is not running and which was not
    /// started to outlive it, then the children of those, until none is left:
    /// the children a parent left when it ended while no host was there to end
    /// them.
    pub(crate) fn end_orphans(&self) {
        // A chain is as deep as the depth limit allows, which is bounded.
        for _ in 0..16 {
            let orphans = match rows::orphans(&self.ledger.store()) {
                Ok(orphans) => orphans,
                Err(err) => {
                    log_line!("floti host: {err}");
                    return;
                }
            };
            let sessions: Vec<_> = orphans
                .iter()
                .filter_map(|id| self.sessions.get(*id))
                .collect();
            if sessions.is_empty() {
                return;
            }
            for session in &sessions {
                self.note_stopped(session.id(), StoppedBy::Floti, false);
            }
            self.stop_before_end(&sessions);
            for session in &sessions {
                if let Err(err) = session.end_now() {
                    log_line!("floti host: {err}");
                }
            }
            for session in &sessions {
                session.wait_exit(STOP_WAIT);
            }
        }
    }

    /// Stops keeping each of `ids` that is a kept child, and moves the
    /// clients' listing so every device's tree loses it. Answers how many
    /// were kept.
    pub(crate) fn unkeep(&self, ids: &[SessionId]) -> usize {
        let cleared = records::clear_kept(&self.ledger.store(), ids);
        match cleared {
            Ok(0) => 0,
            Ok(cleared) => {
                self.kept_moved();
                cleared
            }
            Err(err) => {
                log_line!("floti host: {err}");
                0
            }
        }
    }

    /// Session `id` is being stopped for a person: from a client on any
    /// device, or by the agent of session `agent`. Its record says who, and
    /// when it is an agent's child, its parent is told and it is kept, so the
    /// person sees it stopped under its parent.
    pub(super) fn note_asked_stop(&self, id: SessionId, agent: Option<SessionId>) {
        let by = match agent {
            None => StoppedBy::Person,
            Some(agent) => {
                let link = rows::link_of(&self.ledger.store(), id).ok().flatten();
                if link.is_some_and(|link| link.parent == agent) {
                    StoppedBy::Parent
                } else {
                    StoppedBy::Session(agent)
                }
            }
        };
        self.note_stopped(id, by, true);
    }

    /// `session` has reopened `conversation_id`, and goes on from the sessions
    /// that were in it: the children one of them started that still run are
    /// `session`'s again, and so is what a lost one had not been given or had
    /// not heard.
    pub(super) fn goes_on(&self, session: SessionId, conversation_id: &str) {
        self.readopt_children(session, conversation_id);
        let handed = queue::hand_over(&self.ledger.store(), conversation_id, session);
        match handed {
            Ok(0) => {}
            Ok(_) => {
                self.children.news.message_settled();
                self.children.news.queue_moment();
            }
            Err(err) => log_line!("floti host: {err}"),
        }
        let heard = inbox::hand_over(&self.ledger.store(), conversation_id, session);
        if let Err(err) = heard {
            log_line!("floti host: {err}");
        }
        self.children.news.bump();
    }

    fn readopt_children(&self, session: SessionId, conversation_id: &str) {
        let adopted = rows::readopt(&self.ledger.store(), session, conversation_id);
        match adopted {
            Ok(adopted) if !adopted.is_empty() => {
                self.children.news.readopted(&adopted);
                self.sessions.status_moved();
                log_line!(
                    "floti host: session {session} was given back {} agent(s) it had started",
                    adopted.len()
                );
            }
            Ok(_) => {}
            Err(err) => log_line!("floti host: {err}"),
        }
    }

    /// The profile that turns the agents family off for a launch, when its
    /// profile does: the families to leave out of its grant.
    pub(super) fn families_off_for(&self, profile_id: Option<i64>) -> Vec<&'static str> {
        let off = profile_id
            .and_then(|id| u64::try_from(id).ok())
            .and_then(|id| {
                records::read_profile(&self.ledger.store(), id)
                    .ok()
                    .flatten()
            })
            .is_some_and(|profile| profile.session_agents == Some(false));
        if off { vec![FAMILY] } else { Vec::new() }
    }

    /// Whether profile `profile_id` turns Remote Control on for the sessions
    /// launched from it.
    pub(super) fn profile_remote_control(&self, profile_id: Option<i64>) -> bool {
        profile_id
            .and_then(|id| u64::try_from(id).ok())
            .and_then(|id| {
                records::read_profile(&self.ledger.store(), id)
                    .ok()
                    .flatten()
            })
            .is_some_and(|profile| profile.remote_control == Some(true))
    }

    pub(super) fn parent_runs(&self, parent: SessionId) -> bool {
        self.sessions.get(parent).is_some()
            && rows::is_running(&self.ledger.store(), parent).unwrap_or(false)
    }

    fn child_name(&self, id: SessionId) -> Option<String> {
        self.ledger
            .store()
            .connection()
            .query_row(
                "SELECT child_name FROM sessions WHERE id = ?1",
                [id.0],
                |row| row.get(0),
            )
            .ok()
    }

    /// The agent-started sessions running on this host now.
    fn agents_on_host(&self, store: &crate::store::Store) -> Result<Vec<SessionId>, String> {
        Ok(rows::agent_sessions_running(store)
            .map_err(|err| err.to_string())?
            .into_iter()
            .filter(|id| self.sessions.get(*id).is_some())
            .collect())
    }

    /// The profile `agent` names, as the host has it now; `None` when it
    /// names none.
    ///
    /// # Errors
    ///
    /// A sentence naming the agent's file when no profile has that name.
    pub(super) fn agents_profile(
        &self,
        agent: &AgentDefinition,
    ) -> Result<Option<Profile>, String> {
        let Some(named) = agent.profile.as_deref() else {
            return Ok(None);
        };
        let profiles = rows::profiles(&self.ledger.store()).map_err(|err| err.to_string())?;
        folders::profile_named(&profiles, named)
            .map(Some)
            .map_err(|problem| {
                format!(
                    "The agent file {}.md names a profile that cannot be used: {problem}",
                    agent.name
                )
            })
    }

    /// The agent a start asks for, read now: the default agent when it names
    /// none.
    fn definition_for(&self, asked: Option<&str>) -> Result<AgentDefinition, String> {
        let agents = self.children.agents();
        let name = asked.unwrap_or(DEFAULT_AGENT_NAME);
        match agents.lookup(name) {
            DefinitionLookup::Found(agent) => Ok(*agent),
            DefinitionLookup::Bad(bad) => Err(bad.refusal()),
            DefinitionLookup::Missing if is_default_name(name) => {
                Ok(default_definition(&self.backends))
            }
            DefinitionLookup::Missing => {
                let mut names = vec![DEFAULT_AGENT_NAME.to_owned()];
                names.extend(
                    agents
                        .listing()
                        .agents
                        .into_iter()
                        .map(|agent| agent.name)
                        .filter(|known| !is_default_name(known)),
                );
                Err(format!(
                    "There is no agent named {name}. The agents are: {}.",
                    names.join(", ")
                ))
            }
        }
    }

    /// What a session started as an agent is reopened with: its agent as the
    /// agent's file reads now, and the name it is composed as. An agent whose
    /// file cannot be used refuses the reopen, naming the file, because a
    /// typo must never drop a rule; an agent that is gone reopens the session
    /// without it and says so (`None` for what it adds).
    ///
    /// # Errors
    ///
    /// A sentence naming the agent file, or the rule the backend now cannot
    /// enforce for it. Nothing has started then.
    pub(super) fn reopen_as_agent(
        &self,
        agent_name: &str,
        backend: &dyn AgentBackend,
        profile: Option<&Profile>,
        mode: Option<PermissionMode>,
    ) -> Result<(Option<super::as_agent::AsAgent>, Option<String>), String> {
        let agent = match self.children.agents().lookup(agent_name) {
            DefinitionLookup::Found(agent) => *agent,
            DefinitionLookup::Bad(bad) => return Err(bad.reopen_refusal()),
            // A child started as the default, under either of its names,
            // comes back as the default there is now.
            DefinitionLookup::Missing if is_default_name(agent_name) => {
                default_definition(&self.backends)
            }
            DefinitionLookup::Missing => {
                return Ok((
                    None,
                    Some(format!(
                        "The agent {agent_name} no longer exists, so the session was resumed without its instructions and rules."
                    )),
                ));
            }
        };
        let as_agent = self
            .as_agent(&agent, backend, profile, mode)
            .map_err(|reason| format!("{reason}, so the session was not resumed."))?;
        Ok((Some(as_agent), None))
    }

    /// Every agent there is now and every file that is not one, for
    /// `agents_available`. The default agent comes first, from `default.md` when
    /// that is an agent. Each agent lists the backends it can run on for a
    /// caller in `caller`'s mode: those whose adapter enforces its permission
    /// and tool rules (the permission the agent names, held back by the
    /// caller's mode as a start holds it back), takes an effort where the
    /// agent gives one and takes instructions where it has a body; and of
    /// those, the ones that can run here now, read fresh for this call
    /// ([`availability`](crate::agent::availability)).
    ///
    /// # Errors
    ///
    /// A sentence when the caller's record cannot be read.
    pub(crate) fn available_agents(&self, caller: SessionId) -> Result<AgentsAvailable, String> {
        let facts =
            rows::parent_facts(&self.ledger.store(), caller).map_err(|err| err.to_string())?;
        let settings = self.settings_now();
        let looking = Looking::new(&settings.backend_paths);
        let entry =
            |agent: &AgentDefinition| self.agent_entry(agent, facts.permission_mode, &looking);
        let found = self.children.agents().listing();
        let mut agents = found.agents;
        let default = match agents
            .iter()
            .position(|agent| agent.name.eq_ignore_ascii_case(DEFAULT_AGENT_NAME))
        {
            Some(at) => agents.remove(at),
            None if found
                .bad
                .iter()
                .any(|bad| bad.file.strip_suffix(".md").is_some_and(is_default_name)) =>
            {
                // A broken `default.md` leaves no default agent to list, and a
                // start without an agent is refused naming it.
                return Ok(AgentsAvailable {
                    agents: agents.iter().map(entry).collect(),
                    local_models: self.local_models_available(),
                    bad: found.bad,
                });
            }
            None => default_definition(&self.backends),
        };
        let mut entries = vec![entry(&default)];
        entries.extend(agents.iter().map(entry));
        Ok(AgentsAvailable {
            agents: entries,
            local_models: self.local_models_available(),
            bad: found.bad,
        })
    }

    /// `None` too while they were not looked for yet, which this begins.
    fn local_models_available(&self) -> Option<LocalModelsAvailable> {
        let settings = self.settings_now();
        let is_here = |backend: &&Arc<dyn AgentBackend>| {
            let chosen = settings.backend_paths.get(backend.id());
            let presence = || presence(&***backend, chosen.map(String::as_str));
            backend.local_models() && presence() != Availability::Missing
        };
        let backends: Vec<String> = self
            .backends
            .iter()
            .filter(is_here)
            .map(|backend| backend.id().to_string())
            .collect();
        if backends.is_empty() {
            return None;
        }
        let models = self.agent_tools.get()?.local_models_given(false)?;
        (!models.is_empty()).then(|| LocalModelsAvailable {
            backends,
            models: models
                .into_iter()
                .map(|model| (format!("{LOCAL_MODEL_PREFIX}{}", model.id), model.name))
                .collect(),
        })
    }

    fn agent_entry(
        &self,
        agent: &AgentDefinition,
        caller_mode: Option<PermissionMode>,
        looking: &Looking<'_>,
    ) -> AgentEntry {
        // As a start chooses its backend: for the mode the agent names.
        let mode = child_mode(agent.permission, caller_mode, None);
        // A command line takes no task, so no session can start it as a
        // child: it is a person's, from a launcher.
        let wish = ModelWish::default();
        let read = |backend: &dyn AgentBackend| wish.availability(agent, backend, looking);
        let candidates = if agent.command_line().is_some() {
            Vec::new()
        } else {
            self.candidates(agent, mode, &read)
        };
        AgentEntry {
            name: agent.name.clone(),
            description: agent.description.clone(),
            worktree: agent.worktree,
            can_start: agent.can_start,
            backends: choice::runnable(&candidates)
                .into_iter()
                .map(|each| backend_id_text(each.backend.id()))
                .collect(),
            states: candidates
                .iter()
                .filter(|each| each.refusal.is_none())
                .map(|each| BackendState {
                    backend: backend_id_text(each.backend.id()),
                    state: each.availability().state,
                    reason: each.unavailable(),
                })
                .collect(),
            unused_lines: agent.unused_lines.clone(),
        }
    }

    /// Every backend of this host that `agent` allows, in its order, with
    /// why each cannot run it in `mode`, and whether it can run here now,
    /// which `read` reads only once it is asked for.
    fn candidates<'a>(
        &'a self,
        agent: &AgentDefinition,
        mode: Option<PermissionMode>,
        read: choice::ReadAvailability<'a>,
    ) -> Vec<choice::Candidate<'a>> {
        agent
            .backends_on(&self.backends)
            .into_iter()
            .map(|backend| {
                choice::Candidate::new(backend, agent.refusal_on(backend.as_ref(), mode), read)
            })
            .collect()
    }

    /// The backend a start of `agent` for `starter` runs on.
    ///
    /// Named (`asked`): the one asked for when the agent lists it and the
    /// host has it. A child's is refused, with the reason naming its CLI,
    /// when it is missing or signed out here, and never replaced by another.
    ///
    /// Not named: the first the agent lists that can run it and is Ready
    /// here, then the first that can run it whose sign-in could not be told,
    /// which is the first `agents_available` lists
    /// ([`choice::automatic`]). Availability is read fresh for each start,
    /// and only of the backends the start comes to: a named one alone, else
    /// those it can take in order up to the first that is Ready.
    pub(super) fn backend_for(
        &self,
        agent: &AgentDefinition,
        asked: Option<&str>,
        mode: Option<PermissionMode>,
        starter: Starter,
        wish: ModelWish<'_>,
    ) -> Result<Arc<dyn AgentBackend>, String> {
        if agent.command_line().is_some() {
            return Err(format!(
                "The agent {} is a command line, which runs as a plain terminal a person starts from the launcher and takes no task.",
                agent.name
            ));
        }
        let settings = self.settings_now();
        let looking = Looking::new(&settings.backend_paths);
        let allowed = agent.backends_on(&self.backends);
        match asked {
            Some(asked) => {
                let Some(backend) = allowed
                    .iter()
                    .find(|backend| backend.id().as_str().eq_ignore_ascii_case(asked))
                else {
                    let installed: Vec<String> = allowed
                        .iter()
                        .filter(|backend| {
                            looking.of(backend.as_ref()).state != Availability::Missing
                        })
                        .map(|backend| backend_id_text(backend.id()))
                        .collect();
                    return Err(format!(
                        "The agent {} does not allow the backend {asked} on this host. The installed backends it allows: {}.",
                        agent.name,
                        or_none(&installed)
                    ));
                };
                // A person's choice runs whatever its state, so nothing is
                // read for it.
                if starter == Starter::Child {
                    let state = wish.availability(agent, backend.as_ref(), &looking);
                    choice::named(backend.as_ref(), &state)?;
                }
                Ok(Arc::clone(backend))
            }
            None => {
                let read = |backend: &dyn AgentBackend| wish.availability(agent, backend, &looking);
                let mut candidates = self.candidates(agent, mode, &read);
                for each in &mut candidates {
                    let refused = || local_model_refused(each.backend.as_ref(), wish.asked);
                    each.refusal = each
                        .refusal
                        .take()
                        .or_else(|| refused().map(|why| why.trim_end_matches('.').to_owned()));
                }
                choice::automatic(&candidates, starter).unwrap_or_else(|| {
                    let listed: Vec<String> =
                        agent.backends.iter().map(backend_id_text).collect();
                    Err(format!(
                        "None of the backends the agent {} lists is installed on this host (it lists: {}).",
                        agent.name,
                        or_none(&listed)
                    ))
                })
            }
        }
    }
}

/// The model a start is for, as far as that is known before its backend is.
#[derive(Clone, Copy, Default)]
pub(super) struct ModelWish<'a> {
    /// The one asked for, over the agent's and the profile's.
    pub asked: Option<&'a str>,
    pub profile: Option<&'a Profile>,
}

impl ModelWish<'_> {
    /// Whether `backend` can run here now for a start of `agent`: on a local
    /// model it needs nobody signed in.
    fn availability(
        self,
        agent: &AgentDefinition,
        backend: &dyn AgentBackend,
        looking: &Looking<'_>,
    ) -> BackendAvailability {
        let id = backend.id();
        let asked = self.asked.map(str::trim).filter(|model| !model.is_empty());
        let model = asked.or_else(|| agent.model_for(id)).or_else(|| {
            let models = &self.profile?.models;
            super::choices::entry(models, id).map(String::as_str)
        });
        available_on(looking.of(backend), backend, model)
    }
}

/// `found` of `backend`, for a start on `model`: one of this computer's needs
/// nobody signed in.
pub(super) fn available_on(
    mut found: BackendAvailability,
    backend: &dyn AgentBackend,
    model: Option<&str>,
) -> BackendAvailability {
    let is_local = || model.is_some_and(|model| is_local_model_of(backend, model));
    if found.state == Availability::SignedOut && is_local() {
        found.state = Availability::Ready;
    }
    found
}

/// Sets `name` to `value` in `env`, replacing a variable of that name however
/// it is cased.
fn set_env(env: &mut Vec<(OsString, OsString)>, name: &str, value: OsString) {
    env.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
    env.push((OsString::from(name), value));
}

fn backend_id_text(id: &BackendId) -> String {
    id.as_str().to_owned()
}

fn or_none(list: &[String]) -> String {
    if list.is_empty() {
        "none".to_owned()
    } else {
        list.join(", ")
    }
}

/// The word for what a program last reported about itself.
fn state_word(status: &crate::session::ReportedStatus) -> String {
    format!("{:?}", status.report.state).to_lowercase()
}

/// The agent `request` names, from `agent` or, from a session launched
/// before agents were called agents, `role`.
///
/// # Errors
///
/// A sentence naming both when they name different agents.
fn asked_agent(request: &StartChild) -> Result<Option<&str>, String> {
    match (request.agent.as_deref(), request.role.as_deref()) {
        (Some(agent), Some(role)) if !agent.trim().eq_ignore_ascii_case(role.trim()) => {
            Err(format!(
                "agent names {agent} and role names {role}: give only agent. No agent was started."
            ))
        }
        (Some(agent), _) => Ok(Some(agent)),
        (None, role) => Ok(role),
    }
}

/// What a child is told it was started as: the agent's name, or nothing for
/// the default, which is no agent anybody chose.
fn named_agent(name: &str) -> Option<String> {
    (!is_default_name(name)).then(|| name.to_owned())
}

/// The mode a child runs in: `requested` (its agent's, else its profile's),
/// else `unattended` (the backend's [`AgentBackend::unattended_mode`]: auto
/// where it has one, Don't ask where `floti hook` decides its rules), held
/// back by what the host knows of the mode `parent` was launched in.
///
/// A child has nobody at its terminal, so a prompt it raises is never
/// answered. Its parent's mode caps it only where the parent was launched to
/// be held back: a parent launched in plan or don't ask gives its children no
/// more than that (from the strictest: plan, don't ask, manual, accept edits,
/// auto, bypass permissions), and bypass permissions reaches a child only
/// when its parent was launched in it; a child asking for it under any other
/// parent gets what a child asking for nothing gets. A parent launched in no
/// mode or in manual does not hold its children to manual: a session started
/// by a person is launched with none whatever it runs in now, and the agent's
/// records do not say. The user's own deny rules still win, in the agent.
pub(super) fn child_mode(
    requested: Option<PermissionMode>,
    parent: Option<PermissionMode>,
    unattended: Option<PermissionMode>,
) -> Option<PermissionMode> {
    let wanted = requested.or(unattended);
    match parent {
        Some(ceiling @ (PermissionMode::Plan | PermissionMode::DontAsk)) => match wanted {
            Some(mode) if strictness(mode) <= strictness(ceiling) => Some(mode),
            _ => Some(ceiling),
        },
        Some(PermissionMode::BypassPermissions) => wanted,
        _ if wanted == Some(PermissionMode::BypassPermissions) => unattended,
        _ => wanted,
    }
}

fn strictness(mode: PermissionMode) -> u8 {
    match mode {
        PermissionMode::Plan => 0,
        PermissionMode::DontAsk => 1,
        PermissionMode::Manual => 2,
        PermissionMode::AcceptEdits => 3,
        PermissionMode::Auto => 4,
        PermissionMode::BypassPermissions => 5,
    }
}

/// A child's name: `wanted` made into one word, and made unique among the
/// names `taken` by a number after it (`agent`, `agent-2`).
fn unique_child_name<'a>(wanted: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: Vec<String> = taken.into_iter().map(str::to_lowercase).collect();
    let word: String = wanted
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    let base = if word.is_empty() {
        DEFAULT_AGENT_NAME.to_owned()
    } else {
        word
    };
    if !taken.contains(&base.to_lowercase()) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .unwrap_or(base)
}

/// What a name that is none of the caller's running children is answered.
fn not_found(name: &str, running: &[&rows::ChildRow]) -> String {
    let names: Vec<&str> = running.iter().map(|child| child.name.as_str()).collect();
    if names.is_empty() {
        format!("No agent of yours is named {name}: you have no running agents.")
    } else {
        format!(
            "No agent of yours is named {name}. Your running agents are: {}.",
            names.join(", ")
        )
    }
}

/// Why a session at this depth cannot start children, when it cannot.
fn depth_refusal(
    settings: &floti_protocol::channels::workspace::HostSettings,
    facts: &rows::ParentFacts,
) -> Option<String> {
    let limit = settings.agent_depth;
    if facts.depth >= limit {
        return Some(format!(
            "The depth limit of {limit} holds: you are {} (depth {}), and agents nest no deeper than {limit}. Do the work yourself.",
            facts.child_name.as_deref().map_or_else(
                || "a session".to_owned(),
                |name| format!("the agent {name}")
            ),
            facts.depth
        ));
    }
    if facts.depth >= 1 && !facts.can_start {
        return Some(format!(
            "The depth limit of {limit} holds: you are an agent that was started without can_start, so you cannot start agents of your own. Do the work yourself."
        ));
    }
    None
}

/// A start a limit refused: which limit, and the sentence that names it and
/// what holds it.
struct Refusal {
    limit: StartLimit,
    text: String,
    /// For the starts limit, how many starts allowing more adds.
    allow_more: Option<u32>,
}

impl Refusal {
    fn new(limit: StartLimit, text: String) -> Self {
        Self {
            limit,
            text,
            allow_more: None,
        }
    }
}

impl From<Refusal> for String {
    fn from(refusal: Refusal) -> Self {
        refusal.text
    }
}

/// The starts `parent` has made, each by what to call it: its agents, and the
/// sessions it started for the user by their numbers.
fn starts_made(
    store: &crate::store::Store,
    parent: SessionId,
    facts: &rows::ParentFacts,
    agents: &[&rows::ChildRow],
) -> Result<Vec<String>, String> {
    let own = rows::started_for_the_user(store, parent, facts.conversation_id.as_deref())
        .map_err(|err| err.to_string())?;
    Ok(rows::starts_of(agents)
        .into_iter()
        .map(|child| child.name.clone())
        .chain(own.iter().map(|id| format!("session {}", id.0)))
        .collect())
}

/// Whether a start of a child is within every limit; the limit and a sentence
/// naming it and what holds it when it is not.
fn judge(
    settings: &floti_protocol::channels::workspace::HostSettings,
    facts: &rows::ParentFacts,
    running: &[&rows::ChildRow],
    made: &[String],
    host_running: &[SessionId],
) -> Result<(), Refusal> {
    if let Some(refusal) = depth_refusal(settings, facts) {
        return Err(Refusal::new(StartLimit::Depth, refusal));
    }
    let per_parent = settings.agent_children_per_parent as usize;
    if running.len() >= per_parent {
        let names: Vec<&str> = running.iter().map(|child| child.name.as_str()).collect();
        return Err(Refusal::new(
            StartLimit::Children,
            format!(
                "The limit of {per_parent} running agents per parent holds: you have {} running ({}). Wait for news from them and start again.",
                running.len(),
                names.join(", ")
            ),
        ));
    }
    judge_start(settings, facts, running, made, host_running)
}

/// Whether any start, a child's or one for the user, is within the limits on
/// the host and on the starts its caller makes.
fn judge_start(
    settings: &floti_protocol::channels::workspace::HostSettings,
    facts: &rows::ParentFacts,
    running: &[&rows::ChildRow],
    made: &[String],
    host_running: &[SessionId],
) -> Result<(), Refusal> {
    let per_host = settings.agent_sessions_per_host as usize;
    if host_running.len() >= per_host {
        let mine: Vec<&str> = running.iter().map(|child| child.name.as_str()).collect();
        let yours = if mine.is_empty() {
            "none of them yours".to_owned()
        } else {
            format!("{} of them yours ({})", mine.len(), mine.join(", "))
        };
        return Err(Refusal::new(
            StartLimit::Sessions,
            format!(
                "The limit of {per_host} agent sessions running on this host holds: {} are running, {yours}. Wait for news and start again.",
                host_running.len()
            ),
        ));
    }
    // What the parent was allowed beyond the setting counts with it.
    let per_life =
        (settings.agent_starts_per_parent as usize).saturating_add(facts.extra_starts as usize);
    let starts_made = made.len();
    if starts_made >= per_life {
        return Err(Refusal {
            allow_more: Some(settings.agent_starts_per_parent),
            ..Refusal::new(
                StartLimit::Starts,
                format!(
                    "The limit of {per_life} starts per parent holds: you have made {starts_made} starts ({}). Wait for news and start again.",
                    made.join(", ")
                ),
            )
        });
    }
    Ok(())
}

/// Ends the children of each session as it ends, from the records' exit
/// notices, until the host's sessions are gone. Holds the host weakly.
pub(crate) async fn end_children_at_exit(
    mut exits: broadcast::Receiver<ExitNotice>,
    hosted: Weak<Hosted>,
) {
    loop {
        let received = exits.recv().await;
        let Some(hosted) = hosted.upgrade() else {
            return;
        };
        match received {
            Ok(notice) => {
                let _ = tokio::task::spawn_blocking(move || {
                    // Its parent hears how it ended; then it ends what it
                    // started.
                    hosted.child_ended(notice.session);
                    hosted.end_children_of(notice.session);
                })
                .await;
            }
            // Missed notices: every child whose parent is gone ends.
            Err(RecvError::Lagged(_)) => {
                let _ = tokio::task::spawn_blocking(move || hosted.end_orphans()).await;
            }
            Err(RecvError::Closed) => return,
        }
    }
}

/// Runs `work`, which reads the store and may start processes, off the
/// runtime's workers, for a call of the agents family. A panic in it is a
/// refusal, never a hung call.
///
/// A runtime that is shutting down cancels the work instead of running it.
/// The host is then going, and the call is never answered: a host that goes
/// says nothing to a call it held, as a crashed one cannot, rather than
/// telling its caller to try again. The call is dropped with the runtime.
pub(crate) async fn off_runtime<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    match settled(tokio::task::spawn_blocking(work).await) {
        Some(settled) => settled,
        None => std::future::pending().await,
    }
}

/// What work run off the runtime gives its call: its own result, a refusal
/// for a panic, or `None` for work the runtime cancelled because it is
/// shutting down. Nothing else cancels it: no one aborts that work.
fn settled<T>(
    joined: Result<Result<T, String>, tokio::task::JoinError>,
) -> Option<Result<T, String>> {
    match joined {
        Ok(done) => Some(done),
        Err(err) if err.is_cancelled() => None,
        Err(_) => Some(Err("Floti could not finish that. Try again.".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PermissionMode::*;

    #[tokio::test]
    async fn work_a_runtime_cancels_is_no_answer_and_a_panic_is_a_refusal() {
        let cancelled = tokio::spawn(std::future::pending::<Result<u8, String>>());
        cancelled.abort();
        assert_eq!(settled(cancelled.await), None);

        let panicked = tokio::task::spawn_blocking(|| -> Result<u8, String> { panic!("in work") });
        assert_eq!(
            settled(panicked.await),
            Some(Err("Floti could not finish that. Try again.".to_owned()))
        );
        let done = tokio::task::spawn_blocking(|| Ok::<u8, String>(7));
        assert_eq!(settled(done.await), Some(Ok(7)));
    }

    /// A runtime that has shut down cancels work it is handed, which is how
    /// [`off_runtime`] tells it is going.
    #[test]
    fn a_runtime_that_has_shut_down_cancels_the_work_it_is_handed() {
        let going = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .expect("a runtime");
        let handle = going.handle().clone();
        going.shutdown_timeout(std::time::Duration::from_secs(5));
        let handed = handle.spawn_blocking(|| Ok::<u8, String>(1));
        let joined = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
            .block_on(handed);
        assert_eq!(settled(joined), None);
    }

    /// Every mode, strictest first.
    const MODES: [PermissionMode; 6] =
        [Plan, DontAsk, Manual, AcceptEdits, Auto, BypassPermissions];

    #[test]
    fn a_child_whose_agent_names_no_mode_runs_in_auto_under_a_parent_launched_in_none_or_in_manual()
    {
        for parent in [None, Some(Manual), Some(AcceptEdits), Some(Auto)] {
            assert_eq!(
                child_mode(None, parent, Some(Auto)),
                Some(Auto),
                "{parent:?}"
            );
        }
        // A backend with no auto mode keeps its own default.
        assert_eq!(child_mode(None, None, None), None);
        assert_eq!(child_mode(None, Some(Manual), None), None);
    }

    #[test]
    fn a_child_runs_in_the_mode_its_agent_names_under_a_parent_that_holds_it_to_nothing() {
        for parent in [None, Some(Manual), Some(AcceptEdits), Some(Auto)] {
            for asked in [Plan, DontAsk, Manual, AcceptEdits, Auto] {
                assert_eq!(
                    child_mode(Some(asked), parent, Some(Auto)),
                    Some(asked),
                    "{asked:?} under {parent:?}"
                );
            }
        }
    }

    #[test]
    fn a_parent_launched_in_plan_or_dont_ask_gives_its_children_no_more() {
        for ceiling in [Plan, DontAsk] {
            for asked in MODES {
                let expected = if asked == Plan { Plan } else { ceiling };
                assert_eq!(
                    child_mode(Some(asked), Some(ceiling), Some(Auto)),
                    Some(expected),
                    "{asked:?} under {ceiling:?}"
                );
            }
            // The auto an agent naming nothing would get is no more either.
            assert_eq!(child_mode(None, Some(ceiling), Some(Auto)), Some(ceiling));
            assert_eq!(child_mode(None, Some(ceiling), None), Some(ceiling));
        }
    }

    #[test]
    fn bypass_permissions_reaches_a_child_only_when_its_parent_was_launched_in_it() {
        assert_eq!(
            child_mode(Some(BypassPermissions), Some(BypassPermissions), Some(Auto)),
            Some(BypassPermissions)
        );
        // Under any other parent it is what naming nothing gives.
        for parent in [None, Some(Manual), Some(AcceptEdits), Some(Auto)] {
            assert_eq!(
                child_mode(Some(BypassPermissions), parent, Some(Auto)),
                Some(Auto),
                "{parent:?}"
            );
            assert_eq!(child_mode(Some(BypassPermissions), parent, None), None);
        }
        // A parent in bypass holds back nothing a child asks for.
        for asked in MODES {
            assert_eq!(
                child_mode(Some(asked), Some(BypassPermissions), Some(Auto)),
                Some(asked)
            );
        }
        assert_eq!(
            child_mode(None, Some(BypassPermissions), Some(Auto)),
            Some(Auto)
        );
    }

    #[test]
    fn names_are_one_word_and_unique_among_the_callers_children() {
        assert_eq!(unique_child_name("agent", []), "agent");
        assert_eq!(unique_child_name("agent", ["agent"]), "agent-2");
        assert_eq!(unique_child_name("agent", ["Agent", "agent-2"]), "agent-3");
        assert_eq!(unique_child_name("code reviewer", []), "code-reviewer");
        assert_eq!(unique_child_name("   ", []), "default");
    }
}
