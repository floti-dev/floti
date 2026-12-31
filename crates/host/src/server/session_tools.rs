//! floti-sessions: what the other sessions on this machine are doing, the
//! caller's own title, messages to the other sessions the host runs, the
//! past sessions and the projects,
//! served to the host's sessions on the agent tools listener at
//! `/mcp/sessions`, under today's name and with today's tools and
//! instructions (`session_tools.json`).
//!
//! **Awareness, the caller's own title, and peer messages.** Two sessions in
//! one working tree is the failure this exists to prevent, and it is
//! prevented by looking. Three things need no asking: the caller's own title
//! (`session_title`, and `floti session title` from its shell), on its own
//! row, resolved from its token, so it reaches no other session; and a
//! message to another live session the host runs (`sessions_send`, and
//! `floti session send`), which waits in that session's queue and is typed
//! as its next turn under a line naming the sender, by the same delivery and
//! gates as a parent's message to its child (`hosted/children/peer.rs`).
//! A third shares a server of the caller's own family, or an artifact, on the
//! user's tailnet, while the user has sharing on, or for anybody when a public
//! link is asked for (`share_link`, `share_stop`).
//! A sender takes back only its own message while it waits.
//!
//! **Any session is stopped, renamed and has its notification level chosen**
//! ([`changing`]), as the user does it, and the user's window shows each with
//! what undoes it.
//!
//! **The past sessions** ([`past`]) are found by title, folder, date and what
//! was said in them, resumed as the user's own and renamed, as the user does
//! in History.
//!
//! **Any session's conversation is read** ([`reading`]), whoever started it
//! and whether it runs or not.
//!
//! **No answer carries a session's argv or a child's command line**, which
//! can hold a token. The mechanism is [`crate::session::describe`]'s input
//! types, which have no field for them; this module builds those inputs field
//! by field and is the only way a tool reaches them.
//!
//! **Nothing here reads anything a second time.** Every fact comes from what
//! the host already keeps: the activity pass's machine-wide listing, re-read
//! now for each call; the store's session rows and profiles; and one
//! processes-and-ports pass, taken for a `session_detail` about a hosted
//! session and for nothing else. A tool family with a reader of its own would
//! be a second answer to "what is running", free to disagree with the sessions
//! pane.
//!
//! **"This session" is which bearer token arrived** ([`Caller`]), resolved by
//! the listener. No tool takes the caller's id, so there is nothing to spoof:
//! a caller naming another session in an argument the schema does not declare
//! is answered for itself, because the answer never reads the argument. What
//! a pid does select is `session_detail`'s subject, and what a session number
//! selects is `sessions_send`'s recipient or `session_stop`'s session: facts about the machine rather than
//! claims about who is asking. The sender a recipient is told of is the
//! token's session.

mod changing;
mod making;
mod past;
mod reading;

pub(crate) use past::past_named;
use reading::{Kept, ReadOf, Recorded};
#[cfg(test)]
mod tests;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, Weak};
use std::time::Duration;

use floti_protocol::channels::common::{NotifyLevel, SessionNotifyLevel, SessionRecord};
use floti_protocol::channels::sessions::Profile;
use floti_protocol::channels::sessions::{
    ArchiveSessionState, BackgroundSessionRequest, ConversationBlock, LiveSession,
    RenameSessionRequest, SessionResources, SessionsOverview, SetNotifyRequest,
};
use floti_protocol::channels::shares::{SharePhase, ShareSource, SharesState};
use floti_protocol::channels::workspace::{CachedProject, CreateWorkspaceOutcome};
use serde::Deserialize;
use serde_json::Value;

use super::artifact_tools::session_may_write;
use super::desktop_tools::path_from;
use super::features::{
    ActivityHandle, HistoryHandle, LinkWish, ProfilesHandle, ProjectsHandle, ResourcesHandle,
    SessionChanges, ShareLink, ShareOf, Shares, WorkspacesHandle,
};
use super::hosted::{
    AgentDid, Hosted, OwnResumed, PeerSent, PeerState, ProfileWish, SendPeer, TakeBack, WaitCut,
    history_title, judged, session_id,
};
use super::records;
use crate::agent::AgentBackend;
use crate::agent::transcript::parse_instant;
use crate::agent_tools::{
    CallToolResult, Caller, ContentBlock, JsonObject, Tool, ToolFamily, ToolFuture,
};
use crate::conversation;
use crate::history::archive;
use crate::history::index::{PastQuery, PastSession};
use crate::push::Unsent;
use crate::session::SessionId;
use crate::session::describe::{
    HostedSessionFacts, SessionDetailInput, SessionHandles, describe_handle_gone,
    describe_session_detail, describe_session_gone, describe_session_listing, describe_shared_pid,
    held_by,
};

/// The session tools as the desktop serves them today: name, route,
/// instructions and each tool's name, description and input schema, from
/// `session_tools.json`, the one table the desktop's own listener reads too,
/// so a session is told the same thing by either and the user's
/// `mcp__floti-sessions__*` permission rules apply unchanged.
#[derive(Debug, Deserialize)]
struct Table {
    name: String,
    path: String,
    instructions: String,
    tools: Vec<Spec>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    name: String,
    description: String,
    input_schema: JsonObject,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("session_tools.json"))
        .expect("session_tools.json is the session tools' table")
});

const SESSIONS_LIST: &str = "sessions_list";
const SESSION_DETAIL: &str = "session_detail";
const SESSION_TITLE: &str = "session_title";
const SESSIONS_SEND: &str = "sessions_send";
const NOTIFY_USER: &str = "notify_user";
const SHARE_LINK: &str = "share_link";
const SHARE_STOP: &str = "share_stop";
const SESSION_READ: &str = "session_read";
const SESSIONS_HISTORY: &str = "sessions_history";
const SESSIONS_RESUME: &str = "sessions_resume";
const SESSIONS_RENAME: &str = "sessions_rename";
const SESSION_STOP: &str = "session_stop";
const SESSION_LEVEL: &str = "session_level";
const PROJECTS_LIST: &str = "projects_list";
const PROFILES: &str = "profiles";
const WORKSPACE_CREATE: &str = "workspace_create";

/// The most characters `notify_user` takes: what a phone's notification shows
/// whole at the usual text size.
const NOTIFY_MAX: usize = 300;

/// The family's name, as `session_tools.json` gives it.
pub(crate) const SESSIONS_FAMILY: &str = "floti-sessions";

/// The command that runs `session_title` from a session's shell.
pub(crate) const TITLE_COMMAND: &str = "floti session title";

/// The command that runs `sessions_send` from a session's shell.
pub(crate) const SEND_COMMAND: &str = "floti session send";

/// The command that runs `notify_user` from a session's shell.
pub(crate) const NOTIFY_COMMAND: &str = "floti session notify";

/// The commands that run `share_link` and `share_stop` from a session's
/// shell: two, so that each has an allow rule of its own.
pub(crate) const SHARE_COMMAND: &str = "floti session share";
pub(crate) const UNSHARE_COMMAND: &str = "floti session unshare";

/// The command that runs `session_read` from a session's shell.
pub(crate) const READ_COMMAND: &str = "floti session read";

/// The commands that run `sessions_history`, `sessions_resume`,
/// `sessions_rename` and `projects_list` from a session's shell.
pub(crate) const HISTORY_COMMAND: &str = "floti session history";
pub(crate) const RESUME_COMMAND: &str = "floti session resume";
pub(crate) const RENAME_COMMAND: &str = "floti session rename";
pub(crate) const PROJECTS_COMMAND: &str = "floti session projects";

/// The commands that run `session_stop` and `session_level` from a session's
/// shell.
pub(crate) const STOP_COMMAND: &str = "floti session stop";
pub(crate) const LEVEL_COMMAND: &str = "floti session level";

/// The commands that run `profiles` and `workspace_create` from a session's
/// shell.
pub(crate) const PROFILES_COMMAND: &str = "floti session profiles";
pub(crate) const WORKSPACE_COMMAND: &str = "floti session workspace";

/// How long a send with `wait` holds for its text to be delivered, where the
/// caller's agent waits in the background: the call is answered as a stream
/// that says it is still there each minute.
const HELD_PATIENCE: Duration = Duration::from_secs(15 * 60);

/// How long a send with `wait` waits where the caller's agent would be held
/// up by it, or would give up on a tool call that takes longer.
const SHORT_PATIENCE: Duration = Duration::from_secs(30);

/// The answer while the host is still assembling what the tools read. A
/// sentence rather than a failure that sticks: the session's tools work once
/// the listing is ready.
const STILL_STARTING: &str =
    "Floti cannot answer that right now - it is still starting up. Try again in a moment.";

/// The answer to `session_detail` with no pid from a token with no live
/// session behind it.
const NO_LIVE_SESSION: &str = "Floti has no live session for this token, which should not happen while your session is running. Call sessions_list to see what it does have.";

/// The answer for a session whose program keeps no conversation Floti reads.
const NOT_READ: &str = "That session's program keeps no conversation Floti can read.";

/// The answer for the notification level of a session that runs a command.
const NOT_TOLD: &str = "That session runs a command, which nobody is told of.";

/// What one processes-and-ports pass answers, as a future the world can box.
pub(crate) type PassFuture<'a> = Pin<Box<dyn Future<Output = Vec<SessionResources>> + Send + 'a>>;

/// What a peer send answers, as a future the world can box.
pub(crate) type SendFuture<'a> =
    Pin<Box<dyn Future<Output = Result<PeerSent, String>> + Send + 'a>>;

/// What became of a port that was asked for, as a future the world can box.
pub(crate) type ShareFuture<'a> = Pin<Box<dyn Future<Output = ShareLink> + Send + 'a>>;

/// What the tools read, from what the host already knows.
pub(crate) trait SessionsWorld: Send + Sync + 'static {
    /// The machine-wide listing, read now. `None` while the host cannot
    /// read it, such as while it is stopping. Blocking: it reads each
    /// backend's records and the store.
    fn overview(&self) -> Option<SessionsOverview>;

    /// The host's own facts for one of its sessions, built field by field
    /// with no argv. Blocking: it reads the store.
    fn facts_for(&self, host_session_id: u64) -> Option<HostedSessionFacts>;

    /// One processes-and-ports pass, taken for this call and no longer.
    fn measure(&self) -> PassFuture<'_>;

    /// Sets the title of the host's session `host_session_id` and answers it
    /// as kept, or a sentence saying why it was refused. Blocking: it writes
    /// the store.
    fn set_title(&self, host_session_id: u64, title: &str) -> Result<String, String>;

    /// Sends `request` from the host's session `sender` to another of its
    /// sessions, and answers what became of it or a sentence saying why it
    /// was refused.
    fn send(&self, sender: u64, request: SendPeer) -> SendFuture<'_>;

    /// Takes back message `message`, which the host's session `sender` sent
    /// `session`, if it still waits: that session's name, and what came of it.
    /// Blocking.
    fn cancel(&self, sender: u64, session: u64, message: i64)
    -> Result<(String, TakeBack), String>;

    /// The past sessions `query` asks for and how many there are in all.
    /// Blocking: it reads the store.
    fn past(&self, query: &PastQuery) -> Result<(Vec<PastSession>, u32), String>;

    /// The conversation of every past session; `children` with those an agent
    /// started for itself. Blocking.
    fn past_conversations(&self, children: bool) -> Result<Vec<String>, String>;

    /// The conversation `of` names, with what `keep` makes of each block.
    /// Blocking: it reads the agent's record.
    fn conversation(
        &self,
        of: &ReadOf,
        keep: &dyn Fn(&ConversationBlock) -> String,
    ) -> Result<Recorded, String>;

    /// The number of the session `conversation` is in now. Blocking.
    fn runs_as(&self, conversation: &str) -> Result<Option<u64>, String>;

    /// Resumes the past session of `conversation` as the user's own, for the
    /// agent of the host's session `me`. Blocking.
    fn resume(&self, me: u64, conversation: &str) -> Result<OwnResumed, String>;

    /// Names the past session of `conversation`, for the agent of the host's
    /// session `me`, and answers the name kept. Blocking.
    fn rename_past(&self, me: u64, conversation: &str, name: &str) -> Result<String, String>;

    /// Names the host's session `session`, for the agent of its session `me`,
    /// and answers the name kept. Blocking.
    fn rename_running(&self, me: u64, session: u64, name: &str) -> Result<String, String>;

    /// Ends the host's session `session`, for the agent of its session `me`:
    /// its name, and whether it was running. Blocking.
    fn end(&self, me: u64, session: u64) -> Result<(String, bool), String>;

    /// Stops the turn the host's session `session` is in, for the agent of its
    /// session `me`: its name, and whether there was one to stop. Blocking.
    fn stop_turn(&self, me: u64, session: u64) -> Result<(String, bool), String>;

    /// Ends the session called `name` that its agent runs in the background,
    /// for the agent of the host's session `me`. Blocking.
    fn stop_background(
        &self,
        me: u64,
        name: &str,
        request: &BackgroundSessionRequest,
    ) -> Result<(), String>;

    /// The name of the host's session `session` and what phones are told of
    /// it. Blocking.
    fn level(&self, session: u64) -> Result<(String, SessionNotifyLevel), String>;

    /// Chooses what phones are told of the host's session `session`, none for
    /// the default, for the agent of its session `me`. Blocking.
    fn set_level(
        &self,
        me: u64,
        session: u64,
        level: Option<NotifyLevel>,
    ) -> Result<(String, SessionNotifyLevel), String>;

    /// The projects and workspaces, once new ones have been looked for with
    /// `rescan`. Blocking: a scan reads every project on the disk.
    fn projects(&self, rescan: bool) -> Result<Vec<CachedProject>, String>;

    /// The saved profiles. Blocking.
    fn profiles(&self) -> Result<Vec<Profile>, String>;

    /// Saves the profile `wish` asks for, for the agent of the host's session
    /// `me`, and answers it and whether it is new. Blocking.
    fn save_profile(&self, me: u64, wish: &ProfileWish) -> Result<(Profile, bool), String>;

    /// Deletes the profile called `name`, for the agent of the host's session
    /// `me`, and answers its name. Blocking.
    fn delete_profile(&self, me: u64, name: &str) -> Result<String, String>;

    /// Makes the workspace `folder` from `template`, or Starter, for the agent
    /// of the host's session `me`. Blocking.
    fn make_workspace(
        &self,
        me: u64,
        folder: &str,
        template: Option<String>,
    ) -> Result<CreateWorkspaceOutcome, String>;

    /// What the host shares now. Blocking.
    fn shared(&self) -> SharesState;

    /// The sessions of the host's session `sender`'s family. Blocking.
    fn family(&self, sender: u64) -> Vec<u64>;

    /// Sends `text` from the host's session `sender` to its user's phones,
    /// who `asked` for it or not, or says why it was not sent. Blocking: it
    /// reads the store.
    fn notify(&self, sender: u64, text: String, asked: bool) -> Result<(), Unsent>;

    /// Shares `of`, for whom `wish` says, or stops sharing it: an artifact, or
    /// what listens on a port in the host's session `sender` or another of its
    /// family (the session that started it all, and every one under it).
    fn share(&self, sender: u64, of: ShareOf, wish: LinkWish) -> ShareFuture<'_>;

    /// Whether a call by the host's session `sender` may hold, from its
    /// shell (`shell`) or its agent's own tool call: its agent waits in the
    /// background.
    fn holds(&self, sender: u64, shell: bool) -> bool;
}

/// The family: its switch, the `sessionMcp` setting as last written, and
/// the world, once the host has built what it reads.
pub(crate) struct SessionTools {
    on: AtomicBool,
    world: OnceLock<Arc<dyn SessionsWorld>>,
}

impl SessionTools {
    /// Off, with no world: the host switches it as its settings say once it
    /// has read them.
    pub fn new() -> Self {
        Self {
            on: AtomicBool::new(false),
            world: OnceLock::new(),
        }
    }

    /// Switches it on or off; a request reads it, so it takes effect at once.
    pub fn switch(&self, on: bool) {
        self.on.store(on, Ordering::SeqCst);
    }

    /// What it reads from now on. Only the first world given is kept.
    pub fn answer_from(&self, world: Arc<dyn SessionsWorld>) {
        let _ = self.world.set(world);
    }

    fn world(&self) -> Option<Arc<dyn SessionsWorld>> {
        self.world.get().cloned()
    }
}

impl ToolFamily for SessionTools {
    fn name(&self) -> &str {
        &TABLE.name
    }

    fn route(&self) -> &str {
        &TABLE.path
    }

    fn instructions(&self) -> &str {
        &TABLE.instructions
    }

    fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    fn tools(&self) -> Vec<Tool> {
        TABLE
            .tools
            .iter()
            .map(|spec| {
                Tool::new(
                    spec.name.clone(),
                    spec.description.clone(),
                    spec.input_schema.clone(),
                )
            })
            .collect()
    }

    /// `session_title` changes nothing but the caller's own row,
    /// `sessions_send` types only into a session that can take a turn, under
    /// a line naming the sender, and `notify_user` reaches nobody but the
    /// user, as much as they want to hear. `share_link` shares only a server of
    /// the caller's own family or an artifact, which every session has alike,
    /// and only while the user has sharing on, and
    /// `share_stop` ends that. `session_read` changes nothing. What
    /// `sessions_history` and `projects_list`
    /// answer the user's own window lists, and `sessions_resume` and
    /// `sessions_rename` do what the user asked for, held to the caller's
    /// permission mode and shown to them. `session_stop` and `session_level` do
    /// what the user's own clicks do, and are shown to them. `profiles` saves
    /// none with a wider mode than the caller's and shows each change with its
    /// Undo, and `workspace_create` makes only a new folder where the caller
    /// may write.
    /// So each is allowed at launch, each as a rule of
    /// its own, beside the tools that only look. A user's deny
    /// rule for any of them still wins.
    fn allowed_tools(&self) -> Vec<String> {
        let mut allowed = crate::agent_tools::read_only_tools(&self.tools());
        allowed.push(SESSION_TITLE.to_owned());
        allowed.push(SESSIONS_SEND.to_owned());
        allowed.push(NOTIFY_USER.to_owned());
        allowed.push(SHARE_LINK.to_owned());
        allowed.push(SHARE_STOP.to_owned());
        allowed.push(SESSION_READ.to_owned());
        allowed.push(SESSIONS_HISTORY.to_owned());
        allowed.push(SESSIONS_RESUME.to_owned());
        allowed.push(SESSIONS_RENAME.to_owned());
        allowed.push(SESSION_STOP.to_owned());
        allowed.push(SESSION_LEVEL.to_owned());
        allowed.push(PROJECTS_LIST.to_owned());
        allowed.push(PROFILES.to_owned());
        allowed.push(WORKSPACE_CREATE.to_owned());
        allowed
    }

    fn allowed_commands(&self) -> Vec<String> {
        [
            TITLE_COMMAND,
            SEND_COMMAND,
            NOTIFY_COMMAND,
            SHARE_COMMAND,
            UNSHARE_COMMAND,
            READ_COMMAND,
            HISTORY_COMMAND,
            RESUME_COMMAND,
            RENAME_COMMAND,
            STOP_COMMAND,
            LEVEL_COMMAND,
            PROJECTS_COMMAND,
            PROFILES_COMMAND,
            WORKSPACE_COMMAND,
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// A send that waits holds where the caller's agent waits in the
    /// background.
    fn holds(&self, caller: Caller, name: &str, arguments: &JsonObject) -> bool {
        name == SESSIONS_SEND
            && matches!(arguments.get("wait"), Some(Value::Bool(true)))
            && self
                .world()
                .zip(caller_row(caller))
                .is_some_and(|(world, me)| world.holds(me, caller.shell))
    }

    fn call<'a>(&'a self, caller: Caller, name: &'a str, arguments: JsonObject) -> ToolFuture<'a> {
        Box::pin(async move {
            let Some(world) = self.world() else {
                return problem(STILL_STARTING);
            };
            let me = caller_row(caller);
            match name {
                SESSIONS_LIST => list(world, me).await,
                SESSION_DETAIL => detail(world, me, &arguments).await,
                SESSION_TITLE => title(world, me, &arguments).await,
                SESSIONS_SEND => send(world, me, caller.shell, &arguments).await,
                NOTIFY_USER => notify(world, me, &arguments).await,
                SHARE_LINK => share(world, me, &arguments, true).await,
                SHARE_STOP => share(world, me, &arguments, false).await,
                SESSION_READ => reading::read(world, &arguments).await,
                SESSIONS_HISTORY => past::history(world, &arguments).await,
                SESSIONS_RESUME => past::resume(world, me, &arguments).await,
                SESSIONS_RENAME => past::rename(world, me, &arguments).await,
                SESSION_STOP => changing::stop(world, me, &arguments).await,
                SESSION_LEVEL => changing::level(world, me, &arguments).await,
                PROJECTS_LIST => past::projects(world, &arguments).await,
                PROFILES => making::profiles(world, me, &arguments).await,
                WORKSPACE_CREATE => making::workspace(world, me, &arguments).await,
                other => problem(&format!("{} has no tool named {other}.", TABLE.name)),
            }
        })
    }
}

/// How the tools name sessions while this host runs.
static HANDLES: LazyLock<SessionHandles> = LazyLock::new(SessionHandles::new);

/// The handle `sessions_history` gives the past session of `conversation`.
#[cfg(test)]
pub(crate) fn handle_of(conversation: &str) -> String {
    HANDLES.of_past(conversation)
}

/// `sessions_list`: the listing as of now, the caller marked by its token.
async fn list(world: Arc<dyn SessionsWorld>, me: Option<u64>) -> CallToolResult {
    match overview(&world).await {
        Some(overview) => text(describe_session_listing(&overview, me, &HANDLES)),
        None => problem(STILL_STARTING),
    }
}

/// Which session `session_detail` is asked about.
#[derive(Debug, Clone)]
enum Asked {
    /// The caller's own.
    Mine,
    /// The session sessions_list printed with this handle.
    Handle(String),
    /// The session whose own process this is.
    Pid(u32),
}

/// `session_detail`: the session asked for by its handle or its own pid, or
/// the caller's own with neither.
async fn detail(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let asked = match (arguments.get("session"), arguments.get("pid")) {
        (Some(Value::String(handle)), _) if !handle.trim().is_empty() => {
            Asked::Handle(handle.trim().to_ascii_lowercase())
        }
        (_, Some(Value::Number(number))) => {
            match number.as_u64().and_then(|pid| u32::try_from(pid).ok()) {
                Some(pid) => Asked::Pid(pid),
                None => return problem("A pid is a whole number, as sessions_list prints it."),
            }
        }
        // Anything else names no session: the caller's own.
        _ => Asked::Mine,
    };
    let handles: &SessionHandles = &HANDLES;
    let find = |overview: &SessionsOverview| -> Option<LiveSession> {
        overview
            .sessions
            .iter()
            .find(|session| match &asked {
                Asked::Handle(handle) => handles.of(session) == *handle,
                // A process an agent shares between sessions is none of
                // theirs.
                Asked::Pid(pid) => session.pid == *pid && session.shared_process != Some(true),
                Asked::Mine => me.is_some() && session.host_session_id == me,
            })
            .cloned()
    };

    let Some(mut overview) = overview(&world).await else {
        return problem(STILL_STARTING);
    };
    let mut target = find(&overview);

    // The machine is asked only about a session the host runs, and the
    // listing is read again after the pass: a session the host did not start
    // has no tree it could report, and a pass takes long enough for the
    // target to end inside it, so the answer is about the session as it is
    // once the pass is in.
    let mut measured = Vec::new();
    if target
        .as_ref()
        .is_some_and(|session| session.host_session_id.is_some())
    {
        measured = world.measure().await;
        let Some(after) = self::overview(&world).await else {
            return problem(STILL_STARTING);
        };
        overview = after;
        target = find(&overview);
    }

    let Some(target) = target else {
        return match asked {
            Asked::Handle(handle) => problem(&describe_handle_gone(&handle)),
            Asked::Pid(pid) => {
                let sharing: Vec<&LiveSession> = overview
                    .sessions
                    .iter()
                    .filter(|session| session.pid == pid)
                    .collect();
                match sharing.first() {
                    Some(first) => problem(&describe_shared_pid(
                        pid,
                        first.backend.as_str(),
                        sharing.len(),
                    )),
                    None => problem(&describe_session_gone(pid)),
                }
            }
            Asked::Mine => problem(NO_LIVE_SESSION),
        };
    };

    let hosted = match target.host_session_id {
        Some(id) => {
            let world = Arc::clone(&world);
            tokio::task::spawn_blocking(move || world.facts_for(id))
                .await
                .ok()
                .flatten()
        }
        None => None,
    };
    // No tree for a session the host did not start: it has no pid for one
    // that it did not read out of somebody else's record. `held_by` is where
    // the command lines are dropped, and the only way a pass reaches the
    // shaping.
    let holding = target
        .host_session_id
        .and_then(|id| measured.iter().find(|entry| entry.id == id))
        .map(held_by);
    text(describe_session_detail(SessionDetailInput {
        session: &target,
        hosted: hosted.as_ref(),
        holding: holding.as_ref(),
        read_at_ms: overview.read_at_ms,
        is_caller: me.is_some() && target.host_session_id == me,
        handles,
    }))
}

/// `session_title`: the caller's own session titled, which session that is
/// coming from its token alone.
async fn title(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let Some(Value::String(asked)) = arguments.get("title") else {
        return problem(
            "Give the title as text in title: what this session is doing, such as \"Agents page: edit and delete agents\".",
        );
    };
    let asked = asked.clone();
    match tokio::task::spawn_blocking(move || world.set_title(me, &asked)).await {
        Ok(Ok(title)) => text(format!("Titled this session: {title}")),
        Ok(Err(refused)) => problem(&refused),
        Err(_) => problem(STILL_STARTING),
    }
}

/// The caller's own row, from its token.
fn caller_row(caller: Caller) -> Option<u64> {
    caller
        .session
        .and_then(|session| u64::try_from(session.0).ok())
}

/// `notify_user`: the caller's text, to its user's phones. Which session it is
/// from comes from its token alone.
async fn notify(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let given = arguments.get("text").and_then(Value::as_str);
    let Some(given) = given.map(str::trim).filter(|text| !text.is_empty()) else {
        return problem("Give the notification in text: what the user is to know.");
    };
    let length = given.chars().count();
    if length > NOTIFY_MAX {
        return problem(&format!(
            "That text is {length} characters; a notification is at most {NOTIFY_MAX}. Keep it to what the user needs to know."
        ));
    }
    let given = given.to_owned();
    let asked = arguments.get("asked").and_then(Value::as_bool) == Some(true);
    match tokio::task::spawn_blocking(move || world.notify(me, given, asked)).await {
        Ok(Ok(())) => text("Sent to the user's phone.".to_owned()),
        Ok(Err(why)) => problem(&describe_unsent(why)),
        Err(_) => problem(STILL_STARTING),
    }
}

/// Why a notification was not sent, and what its agent can do about it.
fn describe_unsent(why: Unsent) -> String {
    match why {
        Unsent::NoSession => NO_LIVE_SESSION.to_owned(),
        Unsent::Off => "Not sent: notifications are off for this session. If the user asked you for this one, tell them so here, or turn them on with session_level when they say to.".to_owned(),
        Unsent::NoPhone => "Not sent: no phone is set up for notifications on this computer. If the user asked you for this one, tell them so here.".to_owned(),
        Unsent::AtComputer => "Not sent: the user is at a computer, and what you say here reaches them there. If they told you to notify them of this, send it again with asked (`--asked` in the shell).".to_owned(),
        Unsent::TooMany(wait) => {
            let seconds = wait.div_ceil(1_000);
            let wait = if seconds < 120 {
                format!("{seconds} seconds")
            } else {
                format!("{} minutes", seconds.div_ceil(60))
            };
            format!("Not sent: this session has sent too many notifications. Try again in {wait}, and put what there is to say in one.")
        }
    }
}

/// `share_link` and `share_stop`: has the host share an artifact, or the
/// server a session of the caller's family runs on a port, or stop, and says
/// what became of it.
async fn share(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
    on: bool,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    if on && arguments.values().all(Value::is_null) {
        return match tokio::task::spawn_blocking(move || (world.shared(), world.family(me))).await {
            Ok((shared, family)) => text(describe_shared(&shared, &family)),
            Err(_) => problem(STILL_STARTING),
        };
    }
    let of = match shared_of(arguments) {
        Ok(of) => of,
        Err(why) => return problem(why),
    };
    let public = match arguments.get("public") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(public)) => *public,
        Some(_) => return problem("Give public as true or false."),
    };
    let wish = match (on, public) {
        (false, _) => LinkWish::Stop,
        (true, false) => LinkWish::Tailnet,
        (true, true) => LinkWish::Public,
    };
    let became = world.share(me, of.clone(), wish).await;
    let said = match (&of, wish) {
        (ShareOf::Artifact(id), LinkWish::Stop) => describe_artifact_stop(became, id),
        (ShareOf::Artifact(id), _) => describe_artifact(became, id, public),
        (ShareOf::Port(port), LinkWish::Tailnet) => describe_link(became, *port),
        (ShareOf::Port(port), LinkWish::Public) => describe_public_link(became, *port),
        (ShareOf::Port(port), LinkWish::Stop) => describe_stop(became, *port),
    };
    match said {
        Ok(said) => text(said),
        Err(said) => problem(&said),
    }
}

/// What is shared of the sessions in `family`, and the artifacts, which every
/// session has alike: one line a link.
fn describe_shared(shared: &SharesState, family: &[u64]) -> String {
    if !shared.on {
        return SHARING_OFF.to_owned();
    }
    let phase = |phase: SharePhase, address: Option<&str>| match (phase, address) {
        (SharePhase::Shared, Some(address)) => address.to_owned(),
        _ => "not up yet".to_owned(),
    };
    let mut lines = Vec::new();
    for share in &shared.shares {
        let ShareSource::SessionPort { session, port } = share.source;
        if !family.contains(&session) {
            continue;
        }
        if share.address.is_some() {
            lines.push(format!(
                "port {port}, on the tailnet: {}",
                phase(share.phase, share.address.as_deref())
            ));
        }
        if let Some(public) = share.public.as_ref().filter(|link| link.address.is_some()) {
            lines.push(format!(
                "port {port}, for anyone with the link: {}",
                phase(public.phase, public.address.as_deref())
            ));
        }
    }
    for share in &shared.artifacts {
        for (whom, link) in [
            ("on the tailnet", &share.tailnet),
            ("for anyone with the link", &share.public),
        ] {
            if let Some(link) = link
                .as_ref()
                .filter(|link| link.phase != SharePhase::Private)
            {
                lines.push(format!(
                    "artifact {}, {whom}: {}",
                    share.artifact,
                    phase(link.phase, link.address.as_deref())
                ));
            }
        }
    }
    if lines.is_empty() {
        "Nothing of yours is shared.".to_owned()
    } else {
        lines.join("\n")
    }
}

/// What `arguments` name to share, a port or an artifact, or what to give.
fn shared_of(arguments: &JsonObject) -> Result<ShareOf, &'static str> {
    let given = |name| arguments.get(name).filter(|value| !value.is_null());
    match (given("port"), given("artifact")) {
        (None, Some(Value::String(id))) if !id.trim().is_empty() => {
            Ok(ShareOf::Artifact(id.trim().to_owned()))
        }
        (_, Some(_)) => {
            Err("Give either port, or artifact: the id artifact_publish or artifact_find gave.")
        }
        (port, None) => port
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0)
            .map(ShareOf::Port)
            .ok_or("Give the port in port: the one your server listens on, 1 to 65535. Or an artifact's id in artifact."),
    }
}

/// The link to an artifact an agent asked for, or why there is none and what
/// it can change.
fn describe_artifact(became: ShareLink, id: &str, public: bool) -> Result<String, String> {
    match became {
        ShareLink::Known(SharePhase::Shared, Some(address)) if public => Ok(format!(
            "{address} opens the newest version of {id} for anyone on the internet who has the link, until share_stop. Say in your answer that anyone with the link can open it, and that it can take up to a minute to open the first time."
        )),
        ShareLink::Known(SharePhase::Shared, Some(address)) => Ok(format!(
            "{address} opens the newest version of {id} on any device on the user's tailnet, until share_stop. The first visit can take half a minute."
        )),
        ShareLink::Known(..) => Err(format!(
            "The link to {id} is not up yet. Floti goes on trying; ask again in a minute."
        )),
        ShareLink::CalledOff => Err(format!(
            "{id} is not public. Its link did not come up in time, so it was called off: nothing is made public later. Ask again to try once more."
        )),
        ShareLink::Unknown | ShareLink::Stopped | ShareLink::NotShared => Err(format!(
            "{id} is not shared: it was stopped or deleted meanwhile."
        )),
        ShareLink::Refused(why) => Err(why),
        ShareLink::Off => Err(SHARING_OFF.to_owned()),
        ShareLink::Problem(why) => Err(format!("Floti cannot share anything now. {why}")),
    }
}

/// What a stop of an artifact's links came to.
fn describe_artifact_stop(became: ShareLink, id: &str) -> Result<String, String> {
    match became {
        ShareLink::Stopped => Ok(format!(
            "{id} is not shared any more. Its old links never open again."
        )),
        ShareLink::NotShared => Ok(format!("{id} was not shared.")),
        ShareLink::Refused(why) => Err(why),
        _ => Err(format!("{id} may still be shared. Try again.")),
    }
}

/// The answer while the user has sharing off.
const SHARING_OFF: &str = "Sharing is off. When the user wants this link, turn it on with desktop_set {\"sharePages\": true}, or they do, in Settings > Computers & phones > Web sharing.";

/// The link an agent asked for, or why there is none and what it can change.
fn describe_link(became: ShareLink, port: u16) -> Result<String, String> {
    match became {
        ShareLink::Known(SharePhase::Shared, Some(address)) => Ok(format!(
            "{address} opens port {port} on any device on the user's tailnet, until its server ends or share_stop. The first visit can take half a minute."
        )),
        ShareLink::Known(SharePhase::Refused, _) => Err(format!(
            "Port {port} is not shared: its server refuses requests under this computer's tailnet name. Allow that name in the server's configuration (its allowed hosts) and restart it. Vite needs nothing changed when it runs in a session started after the user turned sharing on."
        )),
        ShareLink::Known(SharePhase::Debugger, _) => Err(format!(
            "Port {port} is a debugger's, which is never shared: whoever opens it can run code on this computer."
        )),
        ShareLink::Known(SharePhase::Failed, _) => Err(format!(
            "Port {port} could not be shared. Floti tries again within a minute; ask again then."
        )),
        ShareLink::Known(..) => Err(format!(
            "Port {port} has not answered yet. Ask again once its server is up."
        )),
        ShareLink::Unknown | ShareLink::Stopped | ShareLink::NotShared => Err(format!(
            "Port {port} is not shared: its server ended meanwhile, or it is already shared outside Floti."
        )),
        ShareLink::Refused(why) => Err(why),
        ShareLink::Off => Err(SHARING_OFF.to_owned()),
        ShareLink::Problem(why) => Err(format!("Floti cannot share anything now. {why}")),
        ShareLink::CalledOff => Err(format!(
            "Port {port} is not public. Its link did not come up in time, so it was called off: nothing is made public later. Ask again to try once more."
        )),
    }
}

/// The public link an agent asked for, or why there is none and what it can
/// change.
fn describe_public_link(became: ShareLink, port: u16) -> Result<String, String> {
    match became {
        ShareLink::Known(SharePhase::Shared, Some(address)) => Ok(format!(
            "{address} opens port {port} for anyone on the internet who has the link, until its server ends or share_stop. Say in your answer that anyone with the link can open it, and that it can take up to a minute to open the first time."
        )),
        ShareLink::Known(SharePhase::Failed, _) => Err(format!(
            "Port {port} could not be made public. Ask again to try once more."
        )),
        ShareLink::Known(SharePhase::Refused, _) => Err(format!(
            "Port {port} is not public: its server refuses requests under this computer's name. Allow that name in the server's configuration (its allowed hosts), restart it and ask again. Vite needs nothing changed when it runs in a session started after the user turned sharing on."
        )),
        ShareLink::Unknown => Err(format!(
            "Port {port} is not public: its server ended meanwhile."
        )),
        became => describe_link(became, port),
    }
}

/// What a stop came to: with nothing shared there is nothing to stop.
fn describe_stop(became: ShareLink, port: u16) -> Result<String, String> {
    match became {
        ShareLink::Refused(why) => Err(why),
        ShareLink::Known(SharePhase::Shared, _) => {
            Err(format!("Port {port} is still shared. Try again."))
        }
        ShareLink::Off => Err(could_not_be_stopped(port, "Sharing is off.")),
        ShareLink::Problem(why) => Err(could_not_be_stopped(port, &why)),
        ShareLink::Unknown
        | ShareLink::Stopped
        | ShareLink::NotShared
        | ShareLink::CalledOff
        | ShareLink::Known(..) => Ok(format!("Port {port} is not shared.")),
    }
}

/// The answer to a stop while nothing can be shared, which is not kept.
fn could_not_be_stopped(port: u16, why: &str) -> String {
    format!(
        "Port {port} could not be stopped. {why} Nothing is shared now, but a web page on it is again once sharing works."
    )
}

/// `sessions_send`: the caller's text, under the line naming it, for the
/// session whose number it gives; which session sends it comes from its token
/// alone.
async fn send(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    shell: bool,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let Some(session) = arguments.get("session").and_then(Value::as_u64) else {
        return problem(
            "Give the recipient's session number in session, as sessions_list shows it after \"session number\".",
        );
    };
    if let Some(message) = arguments.get("cancel").filter(|given| !given.is_null()) {
        return take_back(world, me, session, message, arguments).await;
    }
    let Some(Value::String(text_asked)) = arguments.get("text") else {
        return problem("Give the text to send in text: it is the session's next turn.");
    };
    let wait = matches!(arguments.get("wait"), Some(Value::Bool(true)));
    let patience = wait.then(|| {
        if world.holds(me, shell) {
            HELD_PATIENCE
        } else {
            SHORT_PATIENCE
        }
    });
    let now = match arguments.get("now") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(now)) => *now,
        Some(_) => return problem("now is true or false. Nothing was sent."),
    };
    let request = SendPeer {
        session,
        text: text_asked.clone(),
        now,
        patience,
    };
    match world.send(me, request).await {
        Ok(sent) => text(describe_sent(&sent)),
        Err(refused) => problem(&refused),
    }
}

/// `sessions_send` with `cancel`: the caller's own message to `session`, taken
/// back while it waits.
async fn take_back(
    world: Arc<dyn SessionsWorld>,
    me: u64,
    session: u64,
    message: &Value,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(message) = message.as_i64() else {
        return problem("cancel is the number of a message, as the send that queued it answered.");
    };
    if arguments.get("text").is_some_and(|text| !text.is_null()) {
        return problem("Give either text to send or cancel, not both. Nothing was done.");
    }
    if arguments
        .get("now")
        .is_some_and(|now| !matches!(now, Value::Null | Value::Bool(false)))
    {
        return problem("now goes with a text, not with cancel. Nothing was done.");
    }
    match tokio::task::spawn_blocking(move || world.cancel(me, session, message)).await {
        Ok(Ok((name, became))) => {
            match became.said(message, &format!("{name} (session {session})")) {
                Ok(said) => text(said),
                Err(why) => problem(&why),
            }
        }
        Ok(Err(why)) => problem(&why),
        Err(_) => problem(STILL_STARTING),
    }
}

/// What a peer send did, as the sender reads it: delivered, or queued and
/// why, and why a wait ended before it was delivered.
pub(crate) fn describe_sent(sent: &PeerSent) -> String {
    let recipient = format!("{} (session {})", sent.name, sent.session);
    match sent.state {
        PeerState::Delivered { during_turn: true } => format!(
            "Delivered to {recipient}: given to it during its turn in progress, under a line naming you as the sender."
        ),
        PeerState::Delivered { during_turn: false } => format!(
            "Delivered to {recipient}: typed into its terminal as its next turn, under a line naming you as the sender."
        ),
        PeerState::Queued {
            id,
            ahead,
            why,
            cut,
        } => {
            let behind = match ahead {
                0 => String::new(),
                1 => " behind 1 message sent to it before".to_owned(),
                more => format!(" behind {more} messages sent to it before"),
            };
            let then = match cut {
                None => "It is typed in once that session can take a turn, never over a person's typing or into a dialog. Pass wait true to hold until it is delivered.".to_owned(),
                Some(WaitCut::PersonTyped) => "Your wait ended because a person typed to you. It is still typed in once that session can take a turn.".to_owned(),
                Some(WaitCut::Patience(waited)) => format!(
                    "It was not delivered within {}. It is still typed in once that session can take a turn.",
                    spoken(waited)
                ),
            };
            format!(
                "Queued for {recipient}{behind}, as message {id}: {}. {then}",
                why.said(&sent.name)
            )
        }
    }
}

/// `waited`, as a sentence says it: minutes from a minute, else seconds.
fn spoken(waited: Duration) -> String {
    let seconds = waited.as_secs();
    match seconds {
        60 => "a minute".to_owned(),
        s if s > 60 => format!("{} minutes", s / 60),
        1 => "a second".to_owned(),
        s => format!("{s} seconds"),
    }
}

/// The listing, read now, off the runtime's workers.
async fn overview(world: &Arc<dyn SessionsWorld>) -> Option<SessionsOverview> {
    let world = Arc::clone(world);
    tokio::task::spawn_blocking(move || world.overview())
        .await
        .ok()
        .flatten()
}

fn text(body: String) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(body)])
}

fn problem(body: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(body.to_owned())])
}

/// The world the host answers from: its sessions, the activity pass and the
/// processes-and-ports pass. It holds the sessions weakly, so it keeps
/// nothing of the host's alive.
pub(crate) struct HostWorld {
    pub hosted: Weak<Hosted>,
    pub activity: ActivityHandle,
    pub resources: ResourcesHandle,
    pub shares: Shares,
    pub past: HistoryHandle,
    pub projects: ProjectsHandle,
    pub profiles: ProfilesHandle,
    pub workspaces: WorkspacesHandle,
    pub changes: SessionChanges,
}

impl HostWorld {
    /// The host, and the caller `me` as its row.
    fn caller(&self, me: u64) -> Result<(Arc<Hosted>, SessionId), String> {
        let hosted = self
            .hosted
            .upgrade()
            .ok_or_else(|| STILL_STARTING.to_owned())?;
        let me = session_id(me).ok_or_else(|| NO_LIVE_SESSION.to_owned())?;
        Ok((hosted, me))
    }

    /// The host, the caller `me` as its row, and session `session` as the host
    /// has it and as it is called on screen.
    fn caller_and(
        &self,
        me: u64,
        session: u64,
    ) -> Result<(Arc<Hosted>, SessionId, SessionRecord, String), String> {
        let (hosted, me) = self.caller(me)?;
        let record = session_id(session)
            .and_then(|id| hosted.record(id).ok())
            .ok_or_else(|| format!("This host has no session {session}."))?;
        let name = hosted
            .name_shown(session)
            .unwrap_or_else(|| record.name.clone());
        Ok((hosted, me, record, name))
    }
}

impl SessionsWorld for HostWorld {
    fn overview(&self) -> Option<SessionsOverview> {
        let mut overview = self.activity.read_now()?;
        let hosted = self.hosted.upgrade()?;
        for session in &mut overview.sessions {
            if let Some(id) = session.host_session_id {
                session.name = hosted.name_shown(id);
            }
        }
        Some(overview)
    }

    fn facts_for(&self, host_session_id: u64) -> Option<HostedSessionFacts> {
        let hosted = self.hosted.upgrade()?;
        let record = hosted.record(session_id(host_session_id)?).ok()?;
        // The profile may have been deleted since: a session is a record of
        // what happened and outlives the profile it came from.
        let profile = record.profile_id.and_then(|id| {
            records::read_profile(&hosted.ledger().store(), id)
                .ok()
                .flatten()
        });
        // Field by field, and argv is not one: see `HostedSessionFacts` for
        // why it would hand over another session's token.
        Some(HostedSessionFacts {
            host_session_id: record.id,
            branch: record.branch,
            profile: profile.as_ref().map(|profile| profile.name.clone()),
            overlays: profile.map(|profile| profile.overlays).unwrap_or_default(),
            started_at_ms: parse_instant(&record.started_at),
        })
    }

    fn measure(&self) -> PassFuture<'_> {
        Box::pin(self.resources.one_pass())
    }

    fn set_title(&self, host_session_id: u64, title: &str) -> Result<String, String> {
        let hosted = self
            .hosted
            .upgrade()
            .ok_or_else(|| STILL_STARTING.to_owned())?;
        let id = session_id(host_session_id).ok_or_else(|| NO_LIVE_SESSION.to_owned())?;
        let title = hosted.set_title(id, title)?;
        drop(hosted);
        // Read the activity now, so the clients hear of the title at once
        // rather than at the next pass.
        let _ = self.activity.read_now();
        Ok(title)
    }

    fn send(&self, sender: u64, request: SendPeer) -> SendFuture<'_> {
        Box::pin(async move {
            let hosted = self
                .hosted
                .upgrade()
                .ok_or_else(|| STILL_STARTING.to_owned())?;
            let id = session_id(sender).ok_or_else(|| NO_LIVE_SESSION.to_owned())?;
            hosted.send_to_peer(id, request).await
        })
    }

    fn cancel(
        &self,
        sender: u64,
        session: u64,
        message: i64,
    ) -> Result<(String, TakeBack), String> {
        let (hosted, sender) = self.caller(sender)?;
        hosted.cancel_to_peer(sender, session, message)
    }

    fn past(&self, query: &PastQuery) -> Result<(Vec<PastSession>, u32), String> {
        self.past.past(query)
    }

    fn past_conversations(&self, children: bool) -> Result<Vec<String>, String> {
        self.past.past_conversations(children)
    }

    fn conversation(
        &self,
        of: &ReadOf,
        keep: &dyn Fn(&ConversationBlock) -> String,
    ) -> Result<Recorded, String> {
        let hosted = self
            .hosted
            .upgrade()
            .ok_or_else(|| STILL_STARTING.to_owned())?;
        let backend_of = |id| {
            let mut backends = hosted.backends().iter();
            backends.find(|backend| backend.id() == id).cloned()
        };
        let (name, id, backend, conversation) = match of {
            ReadOf::Session(session) => {
                let source = hosted.conversation_of(*session)?;
                let record = session_id(*session)
                    .and_then(|id| hosted.record(id).ok())
                    .ok_or(NOT_READ)?;
                let name = hosted.name_shown(*session).unwrap_or(record.name);
                (name, record.backend, source.backend, source.conversation)
            }
            ReadOf::Past(conversation) => {
                let history = records::read_history_session(&hosted.ledger().store(), conversation)
                    .map_err(|err| err.to_string())?
                    .ok_or("That session is no longer in History.")?;
                let id = history.backend.clone();
                let backend = backend_of(&id);
                (
                    history_title(history),
                    id,
                    backend,
                    Some(conversation.clone()),
                )
            }
            ReadOf::Elsewhere(listed) => {
                let name = listed
                    .name
                    .clone()
                    .unwrap_or_else(|| "(unnamed)".to_owned());
                let id = listed.backend.clone();
                let backend = backend_of(&id);
                (name, id, backend, listed.conversation_id.clone())
            }
        };
        let backend = backend
            .filter(|backend: &Arc<dyn AgentBackend>| backend.live_conversations().is_some());
        let recorded = |kept, parts| Recorded {
            name,
            backend: id.as_str().to_owned(),
            kept,
            parts,
        };
        let Some(conversation) = conversation else {
            return match (of, &backend) {
                (ReadOf::Session(_), None) => Err(NOT_READ.to_owned()),
                _ => Ok(recorded(Kept::Nowhere, Vec::new())),
            };
        };
        if let Some(backend) = &backend
            && let Some(whole) = conversation::whole(backend, &conversation, keep)
                .map_err(|err| format!("The conversation could not be read: {err}"))?
        {
            return Ok(recorded(Kept::File(whole.file), whole.blocks));
        }
        let archived =
            archive::read_conversation(hosted.ledger().store().connection(), &conversation)
                .map_err(|err| err.to_string())?;
        match archived {
            Some(archived) if archived.state == ArchiveSessionState::Archived => {
                let parts = archived.messages.into_iter().map(|message| {
                    let block = reading::archived(message);
                    let kept = keep(&block);
                    (block.id, kept)
                });
                Ok(recorded(Kept::Archive, parts.collect()))
            }
            Some(_) => Err("Its agent no longer has this conversation, and Floti's archive let it go to stay within the size the user set.".to_owned()),
            None if backend.is_none() => Err(NOT_READ.to_owned()),
            None if matches!(of, ReadOf::Past(_)) => Err("Its agent no longer has this conversation, and Floti's archive never held it.".to_owned()),
            None => Ok(recorded(Kept::Nowhere, Vec::new())),
        }
    }

    fn runs_as(&self, conversation: &str) -> Result<Option<u64>, String> {
        self.hosted
            .upgrade()
            .ok_or_else(|| STILL_STARTING.to_owned())?
            .runs_now(conversation)
    }

    fn resume(&self, me: u64, conversation: &str) -> Result<OwnResumed, String> {
        let (hosted, me) = self.caller(me)?;
        let resumed = hosted.resume_for_user(me, conversation)?;
        if !resumed.already_running {
            let session = resumed.session;
            hosted.tell_user(me, AgentDid::Resumed { session });
        }
        Ok(resumed)
    }

    fn rename_past(&self, me: u64, conversation: &str, name: &str) -> Result<String, String> {
        let (hosted, me) = self.caller(me)?;
        let (before, kept) = self.past.rename(conversation, name)?;
        hosted.tell_user(
            me,
            AgentDid::Renamed {
                conversation: conversation.to_owned(),
                name: kept.clone(),
                before,
            },
        );
        Ok(kept)
    }

    fn rename_running(&self, me: u64, session: u64, name: &str) -> Result<String, String> {
        let (hosted, me, record, _) = self.caller_and(me, session)?;
        let kept = self
            .changes
            .rename(RenameSessionRequest {
                id: session,
                label: Some(name.to_owned()),
            })?
            .label
            .unwrap_or_default();
        hosted.tell_user(
            me,
            AgentDid::RenamedRunning {
                session,
                name: kept.clone(),
                before: record.label,
            },
        );
        Ok(kept)
    }

    fn end(&self, me: u64, session: u64) -> Result<(String, bool), String> {
        let (hosted, me, record, name) = self.caller_and(me, session)?;
        if hosted.running(session).is_err() {
            return Ok((name, false));
        }
        let conversation = hosted
            .conversation_of(session)
            .ok()
            .and_then(|source| source.conversation);
        self.changes.end(me, session)?;
        hosted.tell_user(
            me,
            AgentDid::Ended {
                session,
                name: name.clone(),
                conversation,
                agent: record.agent,
            },
        );
        Ok((name, true))
    }

    fn stop_turn(&self, me: u64, session: u64) -> Result<(String, bool), String> {
        let (hosted, me, _, name) = self.caller_and(me, session)?;
        let stopped = hosted.interrupt_from_client(session, false)?;
        if stopped {
            let name = name.clone();
            hosted.tell_user(me, AgentDid::TurnStopped { session, name });
        }
        Ok((name, stopped))
    }

    fn stop_background(
        &self,
        me: u64,
        name: &str,
        request: &BackgroundSessionRequest,
    ) -> Result<(), String> {
        let (hosted, me) = self.caller(me)?;
        self.changes.stop_background(request)?;
        let name = name.to_owned();
        hosted.tell_user(me, AgentDid::BackgroundEnded { name });
        Ok(())
    }

    fn level(&self, session: u64) -> Result<(String, SessionNotifyLevel), String> {
        let (_, _, record, name) = self.caller_and(session, session)?;
        let level = record.notify.ok_or(NOT_TOLD)?;
        Ok((name, level))
    }

    fn set_level(
        &self,
        me: u64,
        session: u64,
        level: Option<NotifyLevel>,
    ) -> Result<(String, SessionNotifyLevel), String> {
        let (hosted, me, record, name) = self.caller_and(me, session)?;
        let now = self
            .changes
            .set_notify(SetNotifyRequest { session, level })?
            .notify
            .ok_or(NOT_TOLD)?;
        let before = changing::chosen(record.notify);
        if before != level {
            let name = name.clone();
            hosted.tell_user(
                me,
                AgentDid::NotifySet {
                    session,
                    name,
                    level,
                    before,
                },
            );
        }
        Ok((name, now))
    }

    fn projects(&self, rescan: bool) -> Result<Vec<CachedProject>, String> {
        self.projects.list(rescan)
    }

    fn profiles(&self) -> Result<Vec<Profile>, String> {
        self.profiles.list()
    }

    fn save_profile(&self, me: u64, wish: &ProfileWish) -> Result<(Profile, bool), String> {
        let (hosted, me) = self.caller(me)?;
        let writer = hosted.writer_of(me)?;
        let own = hosted.folder_of(me)?;
        let (profile, before) = self.profiles.save(&wish.name, |stored| {
            judged(wish, stored, writer, |path| path_from(path, &own))
        })?;
        let made = before.is_none();
        let did = AgentDid::ProfileSaved {
            profile: Box::new(profile.clone()),
            before: before.map(Box::new),
        };
        hosted.tell_user(me, did);
        Ok((profile, made))
    }

    fn delete_profile(&self, me: u64, name: &str) -> Result<String, String> {
        let (hosted, me) = self.caller(me)?;
        let profile = Box::new(self.profiles.delete(name)?);
        let name = profile.name.clone();
        hosted.tell_user(me, AgentDid::ProfileDeleted { profile });
        Ok(name)
    }

    fn make_workspace(
        &self,
        me: u64,
        folder: &str,
        template: Option<String>,
    ) -> Result<CreateWorkspaceOutcome, String> {
        let (hosted, id) = self.caller(me)?;
        let folder = path_from(folder, &hosted.folder_of(id)?);
        let made = self.workspaces.make(&folder, template, |path| {
            session_may_write(&hosted, me, path)
        })?;
        if let Some(path) = &made.path {
            // The user's own lists it at once, and so does this.
            if let Err(err) = self.projects.list(true) {
                log_line!("floti host: a new workspace is listed at the next scan: {err}");
            }
            hosted.tell_user(id, AgentDid::WorkspaceMade { path: path.clone() });
        }
        Ok(made)
    }

    fn shared(&self) -> SharesState {
        self.shares.state()
    }

    fn family(&self, sender: u64) -> Vec<u64> {
        self.hosted
            .upgrade()
            .map(|hosted| hosted.family_of(sender))
            .unwrap_or_default()
    }

    fn notify(&self, sender: u64, text: String, asked: bool) -> Result<(), Unsent> {
        self.activity.push().write(sender, text, asked)
    }

    fn share(&self, sender: u64, of: ShareOf, wish: LinkWish) -> ShareFuture<'_> {
        let family = self
            .hosted
            .upgrade()
            .map(|hosted| hosted.family_of(sender))
            .unwrap_or_default();
        Box::pin(async move { self.shares.link(family, of, wish).await })
    }

    fn holds(&self, sender: u64, shell: bool) -> bool {
        self.hosted
            .upgrade()
            .zip(session_id(sender))
            .is_some_and(|(hosted, id)| hosted.waits_in_background(id, shell))
    }
}
