//! Sessions, plain terminals, profiles, history, the archive and usage:
//! `session:*`, `sessions:*`, `pterm:*`, `profile:*`, `profiles:changed`,
//! `history:*`, `archive:*` and `usage:*` in `shared/ipc.ts`.
//!
//! How the ipc.ts channels map onto the protocol:
//!
//! - A session's and a plain terminal's input and output are one byte stream
//!   each, `session:data` and `pterm:data`, opened by the client and needing
//!   the `terminal` capability. Output travels host to client and input
//!   client to host on the same stream; [`CARRIED_ON_STREAMS`] names the
//!   ipc.ts input channels that became their client-to-host direction.
//! - Fire-and-forget sends (`session:resize`, `pterm:resize`, `session:focus`,
//!   `sessions:watch`) and the answer to a confirmation (`session:confirmed`)
//!   are requests, so a client learns when one did not land.
//! - Whole-state pushes (`profiles:changed`, `history:changed`,
//!   `archive:changed`, `usage:changed`, `session:activity`,
//!   `sessions:overview`, `sessions:resources`) are events that carry state:
//!   a subscription starts with a snapshot. `session:activity`,
//!   `sessions:overview` and `sessions:resources` are a request as well as an
//!   event in ipc.ts, for a window that has just mounted; here the
//!   subscription's snapshot is that answer, so each is one event channel.
//! - `session:exit`, `session:activate`, `session:confirm` and `pterm:exit`
//!   are events without state.
//! - Where ipc.ts's main process showed an OS notification for an exit its
//!   user could not see, the host judges that per client and sends the
//!   finished row on `session:notify` to each client whose user could not
//!   see it; the client shows the notification.
//! - Where ipc.ts opened a native dialog (`profile:export`,
//!   `profile:import`), the dialog stays in the client: export returns the
//!   profile document and import takes it.
//!
//! Live-session vocabulary is backend-neutral: Claude Code's session id is a
//! `conversationId`, Floti's own row id a `hostSessionId`, and every session,
//! live session, history session and usage reading names its backend.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::backend::{BackendId, WorkspacePart};
use crate::channel::Catalogue;
use crate::channels::common::{EndedBy, NotifyLevel, PermissionMode, SessionRecord, SessionStatus};
use crate::version::ProtocolVersion;

mod commands;
mod conversation;
mod history;
mod notices;
mod pi;
mod profiles;
mod terminal;
mod usage;

#[cfg(test)]
mod tests;

pub use commands::*;
pub use conversation::*;
pub use history::*;
pub use notices::*;
pub use pi::*;
pub use profiles::*;
pub use terminal::*;
pub use usage::*;

/// ipc.ts input channels that are the client-to-host direction of a stream
/// here, as `(ipc.ts channel, stream channel)`.
pub const CARRIED_ON_STREAMS: [(&str, &str); 2] = [
    ("session:input", "session:data"),
    ("pterm:input", "pterm:data"),
];

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<SessionStart>()
        .request::<SessionLaunch>()
        .request::<SessionNotTaken>()
        .request::<SessionRestorable>()
        .request::<SessionRestore>()
        .request::<SessionClose>()
        .request::<SessionList>()
        .request::<SessionEndings>()
        .request::<SessionCrashed>()
        .request::<SessionRename>()
        .request::<SessionSetNotify>()
        .request::<SessionOpenBackground>()
        .request::<SessionStopBackground>()
        .request::<SessionRemove>()
        .request::<SessionResize>()
        .request::<SessionSize>()
        .request::<SessionLastLines>()
        .request::<SessionTakeSize>()
        .request::<SessionGiveSize>()
        .request::<SessionInterrupt>()
        .request::<SessionAnswerPrompt>()
        .request::<SessionFocus>()
        .request::<SessionsWatch>()
        .request::<SessionConfirmed>()
        .event::<SessionActivityChanged>()
        .event::<SessionsOverviewChanged>()
        .event::<SessionResourcesChanged>()
        .event::<SessionExit>()
        .event::<SessionNotify>()
        .event::<SessionActivate>()
        .event::<SessionConfirm>()
        .stream::<SessionTerminal>()
        .stream::<SessionPortForward>();
    terminal::declare(catalogue);
    commands::declare(catalogue);
    conversation::declare(catalogue);
    notices::declare(catalogue);
    profiles::declare(catalogue);
    history::declare(catalogue);
    usage::declare(catalogue);
}

// ---------------------------------------------------------------------------
// Channels
// ---------------------------------------------------------------------------

request_channel! {
    /// Spawns a hosted agent session. Fails with a sentence when the agent
    /// cannot be found or its terminal will not open.
    SessionStart = "session:start", StartSessionRequest => SessionRecord
}

request_channel! {
    /// The new-session launcher's one call: a folder, a profile, a permission
    /// mode, or a conversation to reopen.
    SessionLaunch = "session:launch", LaunchSessionRequest => LaunchedSession
}

request_channel! {
    /// The parts of a workspace a launch would not give its session (protocol
    /// 4.4): what `session:launch`'s `notTaken` names, asked before the
    /// launch so the launcher can say it. A client before 4.4 never asks.
    SessionNotTaken = "session:notTaken", NotTakenRequest => Vec<WorkspacePart>
}

request_channel! {
    /// The sessions the host's last run was hosting when it stopped without
    /// shutting down, or null when there are none or they have been answered
    /// for.
    SessionRestorable = "session:restorable", () => Option<RestoreOffer>
}

request_channel! {
    /// Reopens the sessions asked for and answers the offer; asking for none
    /// is "not now".
    SessionRestore = "session:restore", RestoreSessionsRequest => RestoreSessionsResult
}

request_channel! {
    /// Ends a session and forgets it. Asks first, on `session:confirm`, if
    /// its process is still alive and `force` is not set.
    SessionClose = "session:close", CloseSessionRequest => CloseSessionResult
}

request_channel! {
    /// The sessions the host is running now, then each stopped child a
    /// running parent kept (`kept`).
    SessionList = "session:list", () => Vec<SessionRecord>
}

request_channel! {
    /// How each session named ended, from the host's records: a client that
    /// held sessions running while it could not reach the host asks this for
    /// those `session:list` no longer names, and tells an exit or a stop from
    /// a session lost with the host that ran it. A session still running
    /// reads `running`; one the host holds no row for is left out. Status
    /// fields only. Added in 4.1.
    SessionEndings = "session:endings", SessionEndingsRequest => Vec<SessionEnding>
}

request_channel! {
    /// The sessions whose agent crashed and that were not resumed since, the
    /// last to crash first: the 20 newest of the last 7 days. A crash is a
    /// program that exited by itself with a code other than 0; a command and a
    /// plain session have no agent to crash, and a child's crash is its parent's to
    /// see to, unless it had outlived that parent. Each row names the conversation the
    /// session was in last. A client that shows crashed sessions asks on every
    /// connection, for those it was not there to hear of. Added in 4.28.
    SessionCrashed = "session:crashed", () => Vec<SessionRecord>
}

request_channel! {
    /// Renames a session. Answers with the row as the host now holds it.
    SessionRename = "session:rename", RenameSessionRequest => SessionRecord
}

request_channel! {
    /// Chooses what the user's phones are told of a session, for every device
    /// of theirs, or has it follow the host's default again. The choice stays
    /// with its conversation when that is resumed. Answers with the row as
    /// the host now holds it. Added in 4.21.
    SessionSetNotify = "session:setNotify", SetNotifyRequest => SessionRecord
}

request_channel! {
    /// Shows a session its agent runs in the background as a new
    /// session, in the folder its record names: that one runs the agent's own
    /// attach (`claude attach <job>`) and Floti draws nothing of its own.
    /// Fails with a sentence when no live record names the job or its
    /// backend has no background sessions. Added in 4.9.
    SessionOpenBackground = "session:openBackground", OpenBackgroundRequest => SessionRecord
}

request_channel! {
    /// Ends a session its agent runs in the background through the agent's
    /// own stop (`claude stop <job>`), which keeps its conversation, run with
    /// no window. Fails with a sentence, in the agent's own words where it
    /// gave some, when the stop did not succeed. Added in 4.9.
    SessionStopBackground = "session:stopBackground", BackgroundSessionRequest => ()
}

request_channel! {
    /// Stops keeping stopped children their parents kept: each named
    /// session that is a kept child stops being kept. It ends nothing and
    /// deletes nothing: the child stays in History, and its parent can still
    /// resume it. A session named that is not a kept child is left as it is.
    /// Answers how many it took out. Added in 2.2.
    SessionRemove = "session:remove", RemoveSessionsRequest => RemovedSessions
}

request_channel! {
    /// A session's terminal grid changed.
    SessionResize = "session:resize", SessionResizeRequest => (), needs Terminal
}

request_channel! {
    /// The grid a running session's terminal has now. A client that watches a
    /// session without typing into it asks first, to draw the screen the watch
    /// stream carries at the size it was drawn at. Fails with a sentence when
    /// the session is not running. Added in 2.1.
    SessionSize = "session:size", SessionSizeRequest => SessionSizeResult
}

request_channel! {
    /// The last lines on a session's screen, once it has ended: its screen
    /// went with it, and the host keeps those. None for one that printed
    /// nothing, one that ended before the host last started and one still
    /// running. Added in 4.24, when only a command's were kept.
    SessionLastLines = "session:lastLines", SessionLastLinesRequest => SessionLastLinesResult
}

request_channel! {
    /// Gives a session's terminal this client's size, though the client only
    /// watches it and has typed nothing. Asked again, it takes the new size.
    /// It holds until the client gives it back or its connection ends, or a
    /// person types through another client; it survives the client opening the
    /// session's stream again. While another client's later ask has the size,
    /// this one waits under it. The client learns the size a session has from
    /// `session:size`. Fails with a sentence when the session is not running.
    /// Added in 4.17.
    SessionTakeSize = "session:takeSize", SessionTakeSizeRequest => (), needs Terminal
}

request_channel! {
    /// Gives back the size this client asked for with `session:takeSize`. The
    /// session returns to the size of the client that has it otherwise: one
    /// whose ask still stands, else the last to type that is still attached,
    /// else the attached one that reported its size last. With none it keeps
    /// the size it has. Nothing happens when this client asked for none. Fails
    /// with a sentence when the session is not running. Added in 4.17.
    SessionGiveSize = "session:giveSize", SessionGiveSizeRequest => (), needs Terminal
}

request_channel! {
    /// Presses the key that stops the turn a session's agent is in, only
    /// while it is in one and no prompt is open. It is not a person's typing.
    /// Fails with a sentence for an agent with no such key, a command, and a
    /// session that has ended. Added in 4.17.
    SessionInterrupt = "session:interrupt", SessionInterruptRequest => InterruptedSession, needs Terminal
}

request_channel! {
    /// Answers the prompt a session waits on, `SessionActivityState::prompt`,
    /// with the agent's own key for that answer. It is not a person's typing.
    /// Fails with a sentence for the person when that prompt is not the one
    /// open any more or cannot be answered from here. Added in 4.18.
    SessionAnswerPrompt = "session:answerPrompt", AnswerPromptRequest => AnsweredPrompt, needs Terminal
}

request_channel! {
    /// Which sessions this client's user can see now, so the host can judge
    /// whether an exit is worth a notification.
    SessionFocus = "session:focus", SessionFocusRequest => ()
}

request_channel! {
    /// Whether this client is looking at the process-and-ports pass. The pass
    /// runs only while some client is.
    SessionsWatch = "sessions:watch", SessionsWatchRequest => ()
}

request_channel! {
    /// The answer to a `session:confirm`.
    SessionConfirmed = "session:confirmed", SessionConfirmAnswer => ()
}

event_channel! {
    /// What every hosted session is doing, the whole set on every change.
    SessionActivityChanged = "session:activity", state Vec<SessionActivityState>
}

event_channel! {
    /// Every live agent session on the machine, the host's own marked.
    SessionsOverviewChanged = "sessions:overview", state SessionsOverview
}

event_channel! {
    /// What each hosted session holds: its process tree and its ports.
    SessionResourcesChanged = "sessions:resources", state Vec<SessionResources>
}

event_channel! {
    /// A session ended: its finished row, exit code and duration included.
    SessionExit = "session:exit", event SessionRecord
}

event_channel! {
    /// A session a person started, whose program exited by itself, ended
    /// where this client's user could not see it, judged from what the
    /// client last said on `session:focus`: its finished row, for the client
    /// to turn into its OS notification. A stopped session and a child's end
    /// are sent nobody. Sent to one client at a time, numbered for that
    /// client alone.
    SessionNotify = "session:notify", event SessionRecord
}

event_channel! {
    /// Bring a session forward, such as when its exit notification is
    /// clicked.
    SessionActivate = "session:activate", event SessionActivation
}

event_channel! {
    /// A live session is about to be ended and the user has to agree first.
    /// Answered on `session:confirmed`.
    SessionConfirm = "session:confirm", event SessionConfirmRequest
}

stream_channel! {
    /// A session's terminal: its output host to client, its input client to
    /// host, as raw bytes.
    SessionTerminal = "session:data", opens SessionStreamOpen, needs Terminal
}

stream_channel! {
    /// One connection to a port a running session's own process tree listens
    /// on, at an address the host's loopback reaches: what the client sends
    /// goes to it and what it answers comes back, as raw bytes, each way
    /// under the stream's credit. The host connects only to its own loopback
    /// address (`127.0.0.1`, or `::1` for a port bound there alone), never to
    /// another interface or computer. Any other port, or a session that is
    /// not running, closes the stream at once with a sentence saying why, and
    /// no connection is opened. The stream closes with a sentence when its
    /// session ends, and without one once the server has closed the
    /// connection and everything it sent has gone.
    SessionPortForward = "sessions:port", opens SessionPortOpen
}

// ---------------------------------------------------------------------------
// Payloads
// ---------------------------------------------------------------------------

/// A new session with everything it is launched with, short of Floti's
/// agent tools, which the host registers for each launch itself.
///
/// The composition starts from the saved profile `profile_id` names, or from
/// nothing. Each composition field that is set replaces the profile's; a null
/// one keeps it. The folder is always `cwd`, never the profile's root.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct StartSessionRequest {
    /// The folder the session runs in.
    pub cwd: String,
    /// The discovered project this is, when it is one. Recorded, not used to
    /// launch.
    #[serde(default)]
    pub project_path: Option<String>,
    /// Basis for the session's name, made unique against running sessions.
    #[serde(default)]
    pub name: Option<String>,
    /// The agent backend to run, or null for the host's default.
    #[serde(default)]
    pub backend: Option<BackendId>,
    /// The saved profile whose composition the session starts from, or null.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub profile_id: Option<u64>,
    /// Project paths composed into the session as overlays.
    #[serde(default)]
    pub overlays: Option<Vec<String>>,
    /// Further folders the session may work in: a profile's access.
    #[serde(default)]
    pub extra_folders: Option<Vec<String>>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<EffortLevel>,
    /// A named agent definition to run as.
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    /// Submitted as the session's first message.
    #[serde(default)]
    pub opening_prompt: Option<String>,
    /// Initial grid, from the pane that will host it.
    pub cols: u16,
    pub rows: u16,
}

/// A session from the new-session launcher. The profile goes as an id and a
/// conversation to reopen as its id; the host reads both back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSessionRequest {
    /// The folder the session runs in. Unused when `resume` is set.
    pub cwd: String,
    #[serde(default)]
    pub project_path: Option<String>,
    /// Basis for the session's name; the folder's name when absent.
    #[serde(default)]
    pub name: Option<String>,
    /// The saved profile whose composition the session is given, or null.
    #[ts(type = "number | null")]
    pub profile_id: Option<u64>,
    /// Null passes no permission flag, whatever the profile says.
    pub permission_mode: Option<PermissionMode>,
    /// A conversation in the history index to reopen, or null for a new one.
    pub resume: Option<String>,
    /// The agent backend to run, or null for the host's default. A resumed
    /// conversation runs on the backend that recorded it.
    #[serde(default)]
    pub backend: Option<BackendId>,
    /// The agent to start it as (protocol 2.3), by name, or null for none.
    /// The host composes it as it composes a child's: its body after the
    /// project's instructions, its tool rules, its worktree and whether it
    /// may start agents; nothing of it is typed. A resume composes it again
    /// from its file as it is then. An agent that is gone or cannot be loaded
    /// is refused, naming it, and nothing starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    /// The model and effort the launcher chose (protocol 2.3). Present, they
    /// replace what the profile and the agent give, each null passing no
    /// flag, as `permissionMode` does. Absent, the profile's and the agent's
    /// apply, as they did for a client before 2.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chosen: Option<LaunchChoices>,
    pub cols: u16,
    pub rows: u16,
}

/// A launch a launcher is about to make, as far as what it composes in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct NotTakenRequest {
    /// The backend it would run on.
    pub backend: BackendId,
    /// The saved profile whose overlays it would compose in, or null for none.
    #[ts(type = "number | null")]
    pub profile_id: Option<u64>,
}

/// The model and effort a launcher chose for a session, each null for the
/// backend's own default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchChoices {
    pub model: Option<String>,
    pub effort: Option<EffortLevel>,
}

/// What a launch composed, for anything worth saying before the terminal
/// paints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchedSession {
    pub session: SessionRecord,
    /// Plugin namespaces the session was given, such as `["dev", "api"]`.
    pub overlays: Vec<String>,
    /// Whether composed project instructions were passed.
    pub composed_instructions: bool,
    /// Problems that did not stop the launch.
    pub warnings: Vec<String>,
    /// Parts of the workspace the session's backend has no equivalent for, and
    /// so did not get, such as commands for an agent without slash commands.
    #[serde(default)]
    pub not_taken: Vec<WorkspacePart>,
}

impl LaunchedSession {
    /// This answer as a connection speaking `protocol` is told it:
    /// `not_taken` names only the parts that version can read.
    pub fn known_at(mut self, protocol: ProtocolVersion) -> Self {
        self.not_taken.retain(|part| part.known_at(protocol));
        self
    }
}

/// A session the host's last run was hosting when it stopped without shutting
/// down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestorableSession {
    /// Its row, now `lost`.
    #[ts(type = "number")]
    pub id: u64,
    /// What it was called.
    pub name: String,
    pub cwd: String,
    pub branch: Option<String>,
    /// The profile it was launched from, by name, or null for none.
    pub profile: Option<String>,
    /// True when its profile has since been deleted. It reopens without.
    pub profile_gone: bool,
    /// Why its profile could not be read (protocol 3.0), as a sentence, or
    /// absent when it could. Such a session is offered unticked, and
    /// restoring it is restoring it without its profile
    /// (`SessionToRestore.withoutProfile`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub profile_problem: Option<String>,
    /// When it was last spoken to, epoch ms, or null when not known.
    #[ts(type = "number | null")]
    pub last_at: Option<u64>,
    /// Why it cannot be reopened, as a sentence, or null when it can.
    pub blocked: Option<String>,
    /// The agent it was started as (protocol 2.3), or absent for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    /// Why its agent cannot be composed again (protocol 2.3): it is gone, or
    /// its file cannot be loaded, as a sentence naming it. Absent when it can,
    /// or when it was started as none. Such a session is offered unticked,
    /// and restoring it is restoring it without its agent
    /// (`SessionToRestore.withoutAgent`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_problem: Option<String>,
    /// The conversation it was last in, which History resumes it by. Absent
    /// when Floti never learned it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation_id: Option<String>,
    /// What History calls that conversation: the name given by hand, else the
    /// title its agent gave it, else the one derived from its prompts. Absent
    /// when History does not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// True when History's name for its conversation could not be read, so
    /// `title` is absent for that reason rather than because History does
    /// not have it. Absent when it was read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub title_unreadable: bool,
}

/// What a crash took, offered back once. Where each session goes on screen is
/// the client's: the layout belongs to the device, not the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOffer {
    /// In the order they were started in.
    pub sessions: Vec<RestorableSession>,
    /// How many more were lost whose conversation is still running elsewhere.
    /// Left alone: reopening one would be a second process on one
    /// conversation.
    pub elsewhere: u32,
    /// When this host found the sessions lost, as epoch ms: the newest moment
    /// it added one to the offer. Absent from a host that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub lost_at: Option<u64>,
}

/// One lost session to reopen, at the grid of the pane it goes back to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionToRestore {
    #[ts(type = "number")]
    pub id: u64,
    pub cols: u16,
    pub rows: u16,
    /// Reopen it without the agent it was started as (protocol 2.3): what a
    /// person chose for a session whose agent the offer named a problem with.
    /// Absent, its agent is composed again, and a file that cannot be loaded
    /// refuses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub without_agent: bool,
    /// Reopen it without the profile it was launched from (protocol 3.0):
    /// what a person chose for a session whose profile the offer could not
    /// read. Absent, a profile that cannot be read refuses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub without_profile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSessionsRequest {
    /// None at all is "not now".
    pub sessions: Vec<SessionToRestore>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoredSession {
    /// The lost row the session reopened.
    #[ts(type = "number")]
    pub from: u64,
    pub launched: LaunchedSession,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct UnrestoredSession {
    #[ts(type = "number")]
    pub id: u64,
    pub name: String,
    /// Why it could not be reopened, as a sentence.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSessionsResult {
    pub restored: Vec<RestoredSession>,
    pub failed: Vec<UnrestoredSession>,
    /// The asked-for sessions whose conversation a running session already
    /// holds (protocol 3.0): nothing was started for them, and each names the
    /// session to show instead. Absent when there were none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<AlreadyRunning>>", optional)]
    pub running: Vec<AlreadyRunning>,
}

impl RestoreSessionsResult {
    /// This answer as a connection speaking `protocol` is told it: each
    /// launch names only the parts that version can read.
    pub fn known_at(mut self, protocol: ProtocolVersion) -> Self {
        self.restored = self
            .restored
            .into_iter()
            .map(|restored| RestoredSession {
                launched: restored.launched.known_at(protocol),
                ..restored
            })
            .collect();
        self
    }
}

/// A lost session not reopened because its conversation already runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct AlreadyRunning {
    /// The lost row that was asked for.
    #[ts(type = "number")]
    pub from: u64,
    /// The running session that holds its conversation.
    pub session: SessionRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct CloseSessionRequest {
    #[ts(type = "number")]
    pub id: u64,
    /// Skip the "still running" confirmation, because the caller already
    /// asked.
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct CloseSessionResult {
    /// False when the session is still running because the user has to agree
    /// first: the host asked on `session:confirm`, and the session ends only
    /// when a client agrees on `session:confirmed`.
    pub closed: bool,
}

/// Renaming a session. Null, or only whitespace, clears the label, and the
/// session is called by its name again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RenameSessionRequest {
    #[ts(type = "number")]
    pub id: u64,
    pub label: Option<String>,
}

/// What the user's phones are told of a session from now on. Added in 4.21.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetNotifyRequest {
    /// The session's row id.
    #[ts(type = "number")]
    pub session: u64,
    /// Null follows the default.
    pub level: Option<NotifyLevel>,
}

/// The sessions a client asks how they ended, by row id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionEndingsRequest {
    #[ts(type = "number[]")]
    pub ids: Vec<u64>,
}

/// How one session ended, as its row holds it: the status fields of its
/// [`SessionRecord`] and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionEnding {
    #[ts(type = "number")]
    pub id: u64,
    /// `exited` for a session that exited or was stopped, `lost` for one that
    /// was running when the host that ran it went away, `running` for one
    /// that still runs.
    pub status: SessionStatus,
    /// ISO 8601, or null while running and for a lost session.
    pub ended_at: Option<String>,
    #[ts(type = "number | null")]
    pub duration_ms: Option<u64>,
    /// As [`SessionRecord::exit_code`].
    pub exit_code: Option<i32>,
    /// Whether the host ended it itself, as [`SessionRecord::stopped`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub stopped: bool,
    /// Who ended it, as [`SessionRecord::ended_by`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ended_by: Option<EndedBy>,
}

impl From<&SessionRecord> for SessionEnding {
    fn from(record: &SessionRecord) -> Self {
        Self {
            id: record.id,
            status: record.status,
            ended_at: record.ended_at.clone(),
            duration_ms: record.duration_ms,
            exit_code: record.exit_code,
            stopped: record.stopped,
            ended_by: record.ended_by,
        }
    }
}

/// The stopped children a person removes, by row id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSessionsRequest {
    #[ts(type = "number[]")]
    pub ids: Vec<u64>,
}

/// What `session:remove` took out of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemovedSessions {
    /// How many of the sessions named were kept children, and are not now.
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionResizeRequest {
    #[ts(type = "number")]
    pub id: u64,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionSizeRequest {
    #[ts(type = "number")]
    pub id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionSizeResult {
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionLastLinesRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionLastLinesResult {
    /// Plain text, the oldest first, at most 40.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionTakeSizeRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionGiveSizeRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionInterruptRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct InterruptedSession {
    /// Whether the key was pressed. False when there was nothing to stop: the
    /// session was not in a turn, or a prompt was open.
    pub interrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnswerPromptRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    /// The [`SessionPrompt::id`] of the prompt the person answered.
    pub prompt_id: String,
    pub answer: PromptAnswer,
}

/// The answer was given: its key was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnsweredPrompt {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionFocusRequest {
    /// The sessions on screen: those in the panels on show.
    /// A client that sends no `active` sends none while its window is not
    /// in front.
    #[ts(type = "number[]")]
    pub ids: Vec<u64>,
    /// Whether the client's window is in front: sent when its OS window
    /// gains or loses focus, with the sessions on screen either way. Absent
    /// from a client before protocol 4.3, whose `ids` are empty while its
    /// window is not in front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionsWatchRequest {
    /// False means this client is not looking any more.
    pub watching: bool,
}

/// What a confirmation is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum SessionConfirmKind {
    CloseSession,
    Quit,
}

/// "This session is still running": asked by the host, answered by a client
/// on `session:confirmed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionConfirmRequest {
    /// Correlates the answer with the question.
    #[ts(type = "number")]
    pub id: u64,
    pub kind: SessionConfirmKind,
    pub message: String,
    pub detail: String,
    /// What the agreeing button says.
    pub confirm_label: String,
    /// Names of the sessions this ends, for the dialog to list.
    pub session_names: Vec<String>,
    /// For closing a parent: the rows of the running children that end with
    /// it, its own children and theirs. Absent from a host before protocol
    /// 2.1 and from a question about a session with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<f64>>", optional)]
    pub ending_ids: Vec<u64>,
    /// For closing a parent: the rows of the running children started to
    /// outlive it, which keep running.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<f64>>", optional)]
    pub outliving_ids: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionConfirmAnswer {
    /// The `id` of the `session:confirm` it answers.
    #[ts(type = "number")]
    pub id: u64,
    pub agreed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivation {
    #[ts(type = "number")]
    pub id: u64,
}

/// Which session's terminal a `session:data` stream carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionStreamOpen {
    #[ts(type = "number")]
    pub id: u64,
    /// Watch only: the host takes no keys and no size from this stream, so
    /// the session receives neither, while the stream still carries its
    /// current screen and its live output. Absent reads false, as it does
    /// from a client before protocol 2.1.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub watch: bool,
    /// Tells the client of the terminal's size and place as they change, and
    /// may take up from where it was (protocol 4.23). Absent, the stream is a
    /// redraw and then output, with nothing told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub follow: Option<TerminalFollow>,
}

/// Which session's port a `sessions:port` stream connects to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionPortOpen {
    /// The session's row id.
    #[ts(type = "number")]
    pub id: u64,
    /// The port its process tree listens on.
    pub port: u16,
}

/// What a live session says it is doing: in its backend's own records where
/// it keeps them, or else in the OSC 7501 reports its program writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum SessionActivity {
    Busy,
    Shell,
    Idle,
    Waiting,
    /// Running, and its program reports an error. Only a program's OSC 7501
    /// report says this.
    Error,
}

/// What one hosted session is doing, from its backend's own records, or
/// else its program's OSC 7501 reports. Null activity is ordinary: no record
/// or report yet, a process not proved alive, or a status the host does not
/// know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivityState {
    /// The host's session row id.
    #[ts(type = "number")]
    pub id: u64,
    pub activity: Option<SessionActivity>,
    /// What a `waiting` session waits on: the agent's own sentence, or for a
    /// reported block its kind in words (`permission prompt`, `question`,
    /// `sign-in`), or the program's message when it gave no kind. Null
    /// otherwise.
    pub waiting_for: Option<String>,
    /// The program's own message for an `error`, at most 200 characters.
    /// Null otherwise.
    pub message: Option<String>,
    /// How far a `busy` session's program says it is, 0 to 100. Absent where
    /// it does not say. Added in 4.25.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<u8>,
    /// What a `busy` session on a local model waits for before its answer
    /// begins; `progress` then says how far that is, where it is known.
    /// Absent otherwise. Added in 4.48.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doing: Option<SessionDoing>,
    /// The conversation id the agent reports now. Not necessarily the
    /// record's: a cleared conversation gets a new one in the same process.
    pub conversation_id: Option<String>,
    /// The permission prompt a `waiting` session has open, where the host
    /// knows what it asks. Absent otherwise. Added in 4.18.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt: Option<SessionPrompt>,
}

/// What a local model does before it answers. Added in 4.48.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SessionDoing {
    /// It waits until another session's turn on another model is over, as one
    /// model is loaded at a time.
    WaitingForModel {
        /// The name of the model it is to run on.
        model: String,
    },
    LoadingModel {
        /// The model's name.
        model: String,
    },
    /// It reads the conversation it was sent.
    ReadingMessage,
}

/// The most [`SessionPrompt::text`] holds, in bytes.
pub const PROMPT_TEXT_BYTES: usize = 8 * 1024;

/// The most of its edits' lines a prompt carries, in bytes, every file's
/// together.
pub const PROMPT_EDIT_LINES_BYTES: usize = 32 * 1024;

/// A permission prompt an agent has open. Added in 4.18.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionPrompt {
    /// The host's own id for it, which `session:answerPrompt` names.
    pub id: String,
    pub action: PromptAction,
    /// The tool the agent asks to use, by the agent's name for it.
    pub tool: String,
    /// The command, the path, or the tool's summary or input: at most 8 KB,
    /// one that was cut ending in an ellipsis. A character that is not seen,
    /// or that turns the text's direction, stands as its code, such as
    /// `<U+202E>`, here and in `description` and `edits`.
    pub text: String,
    /// What the agent says the call is for, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    /// What an `edit` would change, where the agent says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub edits: Option<Vec<FileEdit>>,
    /// The answers a client may give. Empty for a prompt that is answered in
    /// the session's terminal only, as is one with anything cut or shown as
    /// its code: nobody allows what they cannot read.
    pub answers: Vec<PromptAnswer>,
}

/// What a prompt asks to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum PromptAction {
    /// Run a command.
    Run,
    /// Change files.
    Edit,
    Other,
}

/// An answer to a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum PromptAnswer {
    /// Allow this one call, and nothing after it.
    AllowOnce,
    Deny,
}

/// One live agent session on the machine, whoever started it. Listing is
/// machine-wide; anything richer hangs off `hostSessionId`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LiveSession {
    /// The host's session row id, or null for a session the host does not
    /// run.
    #[ts(type = "number | null")]
    pub host_session_id: Option<u64>,
    /// The backend whose records list it.
    pub backend: BackendId,
    /// The pid it registered under, or the terminal's pid for a hosted
    /// session with no record yet.
    pub pid: u32,
    /// Whether the backend's record for it was found.
    pub registered: bool,
    pub cwd: Option<String>,
    pub name: Option<String>,
    /// From the backend's record, or else the program's OSC 7501 reports.
    pub activity: Option<SessionActivity>,
    pub waiting_for: Option<String>,
    /// The program's own message for an `error`, at most 200 characters.
    /// Null otherwise.
    pub message: Option<String>,
    /// When the status was last published, epoch ms: for a report, when its
    /// state last changed.
    #[ts(type = "number | null")]
    pub status_since_ms: Option<u64>,
    /// The agent version that wrote the record.
    pub version: Option<String>,
    /// How the agent was run, in its own words, such as `cli`.
    pub entrypoint: Option<String>,
    #[ts(type = "number | null")]
    pub started_at_ms: Option<u64>,
    pub conversation_id: Option<String>,
    /// A session its agent runs in the background, with no terminal of its
    /// own (Claude Code's `claude --bg`); absent for any other, and from a
    /// host before 4.9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background: Option<BackgroundSession>,
    /// What it is, with `backend`, among the sessions listed: the key its
    /// backend gives its record, such as Claude Code's pid or Codex's thread
    /// id, or the terminal's pid for a hosted session with no record. Absent
    /// from a host before 4.13, whose sessions are told apart by `pid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key: Option<String>,
    /// True when `pid` is a process its agent shares between sessions, such
    /// as Codex's app-server daemon, which holds every Codex thread: not this
    /// session's own, so it has no tree of its own. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shared_process: Option<bool>,
    /// True when its agent records its folder only once the session has a
    /// first message, and it has none yet: `cwd` is null until then. Absent
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub details_pending: Option<bool>,
}

/// What an agent's record says of a session it runs in the background.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundSession {
    /// The agent's own id for it, which its attach and stop take.
    pub job_id: String,
    /// Whether a terminal is showing it now.
    pub attached: bool,
}

/// A background session, by the backend whose records list it and its job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundSessionRequest {
    pub backend: BackendId,
    pub job_id: String,
}

/// A background session to show as a new session, with the grid of the
/// panel it lands in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenBackgroundRequest {
    pub backend: BackendId,
    pub job_id: String,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionsOverview {
    /// Hosted first, then the rest; each group by start time, newest last.
    pub sessions: Vec<LiveSession>,
    /// When the records were read, epoch ms.
    #[ts(type = "number")]
    pub read_at_ms: u64,
}

/// One process in a hosted session's tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionProcess {
    pub pid: u32,
    pub parent_pid: u32,
    /// The image name, such as `docker.exe`.
    pub name: String,
    /// The full command line, or null where the OS would not give it up.
    pub command_line: Option<String>,
    /// How far below the session's own process this sits. The root is 0.
    pub depth: u32,
    /// Listening ports, ascending, or null where the socket query could not
    /// run. Never merged with `[]`.
    pub ports: Option<Vec<u16>>,
}

/// A listening socket held somewhere in a session's process tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionPort {
    pub port: u16,
    pub pid: u32,
    /// The image name of the process holding it.
    pub process: String,
    /// Every local address it is bound to, sorted.
    pub addresses: Vec<String>,
}

/// What one hosted session is holding. "Could not look" is null and "nothing
/// there" is empty, and the two are never merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionResources {
    #[ts(type = "number")]
    pub id: u64,
    /// The terminal's pid: the root of the tree.
    pub root_pid: u32,
    /// The tree under `rootPid`, root first then breadth-first, or null.
    pub processes: Option<Vec<SessionProcess>>,
    /// Whether `rootPid` was in the enumeration.
    pub root_seen: bool,
    pub ports: Option<Vec<SessionPort>>,
    /// How many processes in the tree would not give up a command line.
    pub opaque: u32,
    /// When the pass ran, epoch ms.
    #[ts(type = "number")]
    pub at_ms: u64,
}
