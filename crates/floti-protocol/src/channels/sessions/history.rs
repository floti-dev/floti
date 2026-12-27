//! History, the index of an agent's past conversations, and the archive, the
//! conversations the host kept after the agent deleted them. Both are
//! read-only to clients, except that a history session can be named by hand.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::backend::BackendId;
use crate::channel::Catalogue;
use crate::channels::common::{ChildReport, EndedBy, PermissionMode, SessionRecord};

pub(super) fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<ReadHistorySummary>()
        .request::<HistorySessions>()
        .request::<HistoryPrompts>()
        .request::<HistoryProjects>()
        .request::<HistoryRefresh>()
        .request::<HistoryRename>()
        .request::<HistoryResume>()
        .event::<HistoryChanged>()
        .request::<ArchiveConversation>()
        .request::<ReadArchiveStats>()
        .event::<ArchiveChanged>();
}

request_channel! {
    /// What the history index holds now.
    ReadHistorySummary = "history:summary", () => HistorySummary
}

request_channel! {
    HistorySessions = "history:sessions", HistoryQuery => HistoryPage
}

request_channel! {
    /// Every prompt of one conversation, in the order it was submitted.
    HistoryPrompts = "history:prompts", HistorySessionRef => Vec<HistoryPrompt>
}

request_channel! {
    HistoryProjects = "history:projects", () => Vec<HistoryProject>
}

request_channel! {
    /// Forces an index pass now.
    HistoryRefresh = "history:refresh", () => HistorySummary
}

request_channel! {
    /// Names one conversation by hand, or clears its name. Null for a
    /// conversation the index does not have.
    HistoryRename = "history:rename", RenameHistorySessionRequest => Option<HistorySession>
}

request_channel! {
    /// Reopens a conversation in the folder history recorded for it. Fails
    /// with a sentence when its transcript or folder has gone.
    HistoryResume = "history:resume", ResumeSessionRequest => ResumedSession
}

event_channel! {
    /// The history index moved.
    HistoryChanged = "history:changed", state HistorySummary
}

request_channel! {
    /// One archived conversation, or null when the archive never held it.
    ArchiveConversation = "archive:conversation", HistorySessionRef => Option<ArchivedConversation>
}

request_channel! {
    /// What the archive holds, against its ceiling.
    ReadArchiveStats = "archive:stats", () => ArchiveStats
}

event_channel! {
    /// The archive moved: a conversation was captured, or the ceiling dropped
    /// one.
    ArchiveChanged = "archive:changed", state ArchiveStats
}

/// Names one conversation by the id its agent gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistorySessionRef {
    pub session_id: String,
}

/// One prompt a person submitted, as the agent recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPrompt {
    pub session_id: String,
    /// Submission order across the whole record. Monotonic, not dense.
    #[ts(type = "number")]
    pub seq: u64,
    /// The prompt as typed.
    pub text: String,
    /// Epoch ms.
    #[ts(type = "number")]
    pub at: u64,
}

/// What the archive holds for a conversation. "Never captured" is the
/// absence of a value, and is not the same fact as `evicted`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ArchiveSessionState {
    Archived,
    Evicted,
}

/// A conversation the history index knows about, and whether it can still be
/// resumed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistorySession {
    pub session_id: String,
    /// The backend that recorded it, and that a resume runs.
    pub backend: BackendId,
    /// The folder it ran in, exactly as recorded.
    pub project: String,
    /// Last path segment of `project`.
    pub project_name: String,
    pub prompt_count: u32,
    #[ts(type = "number")]
    pub first_at: u64,
    #[ts(type = "number")]
    pub last_at: u64,
    /// The opening prompt, verbatim.
    pub first_prompt: String,
    /// What to call it, derived from its prompts. Never empty.
    pub title: String,
    /// True when `title` is the host's stand-in for a record with no usable
    /// prompt.
    pub title_fallback: bool,
    /// The name given by hand, or null.
    pub label: Option<String>,
    /// The title the conversation's agent last gave its session
    /// (`session_title`), kept on the session's row. What to call it is
    /// `label`, then this, then `title`. Absent when no agent titled it, and
    /// from a host before protocol 2.2, which reads as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_title: Option<String>,
    /// The agent its newest session in Floti was started as (protocol 2.3),
    /// which a resume composes again. Absent for none, and from a host before
    /// 2.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    /// The permission mode its newest session in Floti ran with (protocol
    /// 2.3), which a resume as its agent keeps. Absent for one launched with
    /// none, and from a host before 2.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub permission_mode: Option<PermissionMode>,
    /// The transcript on disk, or null once it has been reaped.
    pub transcript_file: Option<String>,
    #[ts(type = "number | null")]
    pub transcript_bytes: Option<u64>,
    /// False when the recorded folder is no longer there.
    pub project_exists: bool,
    /// What the archive holds for it, or null when it never held anything.
    pub archive: Option<ArchiveSessionState>,
    /// Messages in the archive for it. Zero once the ceiling dropped them.
    pub archived_messages: Option<u32>,
    /// The first prompt that matched the search, when the query had one.
    /// Null for an unfiltered listing.
    #[serde(default, rename = "match")]
    pub matched: Option<String>,
    /// The conversation of the session that started its newest session in
    /// Floti, for a child. Absent for one nothing started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent: Option<String>,
    /// How many conversations its sessions started, ended ones included.
    /// Absent for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub children: Option<u32>,
    /// The branch its newest session in Floti ran on, as recorded at launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub branch: Option<String>,
    /// The profile its newest session in Floti was launched with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub profile_id: Option<u64>,
    /// The row id of its newest session in Floti (protocol 4.30). Absent once
    /// that session is in another conversation, for a conversation Floti ran
    /// no session of, and from a host before 4.30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub host_session_id: Option<u64>,
    /// How its newest session in Floti ended, once it has exited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ended_by: Option<EndedBy>,
    /// That session's exit code, where its program exited with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exit_code: Option<i32>,
    /// A child's newest report to its parent, read when the query lists a
    /// parent's children. Absent for one that never reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_report: Option<ChildReport>,
    /// For a `messages` search, the first matching messages, oldest first, up
    /// to two, each sent as an excerpt around its match rather than whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub matches: Option<Vec<HistoryMatchLine>>,
    /// For a `messages` search, how many of its messages matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub match_count: Option<u32>,
    /// The last thing its agent said in the archived conversation, tool
    /// calls left out, cut to 300 characters. Absent where the archive holds
    /// no reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_reply: Option<String>,
}

/// One command a session ran as a command child (`floti agent run`). A
/// command has no conversation, so it is never a session of History's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCommand {
    /// The command line, as it was run.
    pub command: String,
    /// When it started, epoch ms.
    #[ts(type = "number")]
    pub started_at: u64,
    /// True while it still runs.
    pub running: bool,
    /// How it ended, once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ended_by: Option<EndedBy>,
    /// Its exit code, where it exited by itself with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exit_code: Option<i32>,
}

/// One archived message that matched a search: where it is in the
/// conversation, and the part of it around the match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryMatchLine {
    /// The message's id in the archived conversation.
    pub uuid: String,
    /// Epoch ms.
    #[ts(type = "number")]
    pub at: u64,
    /// An excerpt of the message's text, at most 240 characters, around the
    /// first place a word of the query starts (its start when none is found),
    /// with `…` where it was cut. A message that short is sent whole.
    pub text: String,
}

/// One recorded folder, with how much history it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryProject {
    pub project: String,
    pub name: String,
    pub sessions: u32,
    pub prompts: u32,
    #[ts(type = "number")]
    pub last_at: u64,
    pub resumable: u32,
    pub exists: bool,
}

/// What the history index holds now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistorySummary {
    pub sessions: u32,
    pub prompts: u32,
    pub projects: u32,
    /// Conversations that could be resumed right now.
    pub resumable: u32,
    /// Newest prompt in the index, epoch ms, or null when it is empty.
    #[ts(type = "number | null")]
    pub latest_at: Option<u64>,
    /// The record being indexed, so a client can say where this came from.
    pub history_file: String,
    /// Bytes of it consumed so far.
    #[ts(type = "number")]
    pub indexed_bytes: u64,
    /// Set when the record could not be read at all.
    #[serde(default)]
    pub error: Option<String>,
}

/// What a search is over: prompts typed, or every archived message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum HistorySearchScope {
    Prompts,
    Messages,
}

/// Every field may be left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    /// Case-insensitive substring. Null or empty means no filter.
    #[serde(default)]
    pub search: Option<String>,
    /// What `search` is matched against. Null means `prompts`.
    #[serde(default)]
    pub scope: Option<HistorySearchScope>,
    /// One recorded folder, compared case-insensitively.
    #[serde(default)]
    pub project: Option<String>,
    /// Drop conversations that could not be resumed.
    #[serde(default)]
    pub resumable_only: Option<bool>,
    #[serde(default)]
    pub limit: Option<u32>,
    /// Only the conversations started by the sessions of this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent: Option<String>,
    /// Leave out the conversations another session started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub top_level: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    /// Most recently active first.
    pub sessions: Vec<HistorySession>,
    /// Conversations the query matched, before `limit`.
    pub total: u32,
    /// How long the query took, in ms.
    pub took_ms: f64,
    /// For a query naming a `parent`, the commands its sessions ran, oldest
    /// first. Absent for any other query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub commands: Option<Vec<HistoryCommand>>,
}

/// Naming a conversation in history. Null, or only whitespace, restores the
/// title derived from its prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RenameHistorySessionRequest {
    pub session_id: String,
    pub name: Option<String>,
}

/// Reopening a conversation: an id and a grid. The folder and the command are
/// decided by the host from its own index, or from the row of the ended session
/// it names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResumeSessionRequest {
    pub session_id: String,
    /// The agent to compose it as again (protocol 2.3), from its file as it
    /// is now, or absent for none: History passes the agent the conversation
    /// was started as, and leaves it out for Resume without the agent. An
    /// agent that is gone or cannot be loaded is refused, naming it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    /// The row id of the ended session it goes on from (protocol 4.28). It is
    /// brought back as that one was launched, from its row: the conversation
    /// it was in last, its name, profile, permission mode and agent, and
    /// `agent` is not read. Absent when a conversation is resumed from History.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub session: Option<u64>,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResumedSession {
    /// The session started, or with `alreadyRunning` the one that already
    /// holds the conversation.
    pub session: SessionRecord,
    /// The history row it came from.
    pub history: HistorySession,
    /// True when a running session already holds this conversation
    /// (protocol 3.0): nothing was started, and `session` is that one, to
    /// show instead. Absent when it was started.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub already_running: bool,
    /// What it came back without, such as a profile deleted since, each a
    /// sentence (protocol 4.28). Absent for nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ArchiveRole {
    User,
    Assistant,
}

/// One message of an archived conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveMessage {
    pub uuid: String,
    pub role: ArchiveRole,
    /// Epoch ms.
    #[ts(type = "number")]
    pub at: u64,
    pub text: String,
    /// True for one of the agent's messages that is only its thinking
    /// (protocol 3.0), which never ends a turn as its reply. Absent for any
    /// other, and for one archived before the archive told them apart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub thinking: bool,
}

/// One archived conversation. `messages` is empty for an evicted one, and the
/// row is still returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedConversation {
    pub session_id: String,
    /// The transcript it was read from. Usually gone by the time this is read.
    pub source_file: String,
    pub state: ArchiveSessionState,
    #[ts(type = "number | null")]
    pub first_at: Option<u64>,
    #[ts(type = "number | null")]
    pub last_at: Option<u64>,
    pub message_count: u32,
    /// Message text as read, before compression.
    #[ts(type = "number")]
    pub raw_bytes: u64,
    /// What it costs in the database now. Zero once evicted.
    #[ts(type = "number")]
    pub stored_bytes: u64,
    /// ISO 8601.
    pub captured_at: String,
    /// ISO 8601, or null.
    pub evicted_at: Option<String>,
    pub messages: Vec<ArchiveMessage>,
}

/// What the archive holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveStats {
    pub sessions: u32,
    /// Conversations the ceiling dropped.
    pub evicted_sessions: u32,
    #[ts(type = "number")]
    pub messages: u64,
    #[ts(type = "number")]
    pub raw_bytes: u64,
    /// Compressed message bodies: what the ceiling is enforced against.
    #[ts(type = "number")]
    pub stored_bytes: u64,
    /// The ceiling in force.
    #[ts(type = "number")]
    pub max_bytes: u64,
    /// Last-message time of the oldest and newest archived conversation.
    #[ts(type = "number | null")]
    pub oldest_at: Option<u64>,
    #[ts(type = "number | null")]
    pub newest_at: Option<u64>,
}
