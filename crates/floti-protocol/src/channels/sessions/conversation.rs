//! A session's conversation as its agent records it, and the messages a
//! client queues for the session.
//!
//! A client that reads a session without drawing its terminal subscribes to
//! [`SessionConversation`] for what was said, and to [`SessionMessages`] for
//! where the texts it sent stand. Both are keyed by session, so a client
//! follows several sessions at once, each with its own snapshot and numbers.
//! Everything here comes from the agent's own records, never its screen.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

pub(super) fn declare(catalogue: &mut Catalogue) {
    catalogue
        .keyed_event::<SessionConversation>()
        .request::<ConversationBefore>()
        .request::<SessionEnqueue>()
        .request::<SessionCancelQueued>()
        .keyed_event::<SessionMessages>();
}

/// The most blocks a conversation's snapshot or one page of earlier blocks
/// holds.
pub const CONVERSATION_BLOCKS: usize = 200;

/// The most a tool call's one-line summary holds, in characters.
pub const TOOL_SUMMARY_CHARS: usize = 200;

/// The most of a tool call's output a block carries, in bytes.
pub const TOOL_OUTPUT_BYTES: usize = 16 * 1024;

/// The most of its edits' lines a block carries, in bytes, every file's
/// together.
pub const EDIT_LINES_BYTES: usize = 32 * 1024;

event_channel! {
    /// One session's conversation as it is recorded: its latest blocks, then
    /// each new block and each change to one.
    SessionConversation = "session:conversation", keyed HostSessionKey,
        state ConversationEvent, snapshot ConversationSnapshot
}

request_channel! {
    /// Blocks of a session's conversation from before one the client has,
    /// for a reader scrolling back. Fails with a sentence when the
    /// conversation the session is in now does not hold that block, or cannot
    /// be read.
    ConversationBefore = "conversation:before", ConversationBeforeRequest => ConversationPage
}

request_channel! {
    /// Queues a text as a session's next turn. It is typed once the session
    /// can take a turn, behind whatever was queued before it, and never over
    /// a person's typing or into a prompt. Fails with a sentence when the
    /// text is empty or the session has ended or takes no typed turns.
    SessionEnqueue = "session:enqueue", EnqueueMessageRequest => EnqueuedMessage, needs Terminal
}

request_channel! {
    /// Takes back a queued text that has not been typed yet.
    SessionCancelQueued = "session:cancelQueued", CancelQueuedRequest => CancelledMessage, needs Terminal
}

event_channel! {
    /// The texts clients queued for one session and where each stands, the
    /// whole list on every change, oldest first: every one still queued and
    /// the latest of the others. What agents send is not here.
    SessionMessages = "session:messages", keyed HostSessionKey, state Vec<ClientMessage>
}

/// Names the session a keyed subscription follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HostSessionKey {
    #[ts(type = "number")]
    pub host_session_id: u64,
}

/// Whether a session's conversation could be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ConversationState {
    /// It was read: `blocks` are its latest.
    Ready,
    /// The session has no conversation yet.
    None,
    /// The records could not be read, or this session's agent keeps none
    /// Floti reads.
    Unknown,
}

/// A session's conversation as a subscription starts with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSnapshot {
    pub state: ConversationState,
    /// The agent's id for the conversation, where the session is in one.
    pub conversation_id: Option<String>,
    /// The latest blocks, oldest first: at most 200, and fewer when they
    /// would not fit one frame.
    pub blocks: Vec<ConversationBlock>,
    /// Whether the conversation holds blocks before the first of these,
    /// which `conversation:before` answers.
    pub has_earlier: bool,
}

/// What changed in a session's conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum ConversationEvent {
    /// New blocks, in order, after every one before them.
    Append { blocks: Vec<ConversationBlock> },
    /// A block changed: a tool call's result arrived. The block may be one
    /// from before the snapshot.
    Update { block: ConversationBlock },
    /// The session moved to another conversation (`/clear`, a resume, a
    /// fork), or whether its conversation can be read changed: this takes
    /// the place of everything before it.
    Reset { snapshot: ConversationSnapshot },
}

/// One piece of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationBlock {
    /// Stays the block's own across snapshots, pages and host restarts.
    pub id: String,
    /// When it was recorded, in epoch milliseconds.
    #[ts(type = "number")]
    pub at: u64,
    #[serde(flatten)]
    pub body: BlockBody,
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BlockBody {
    /// What the person said.
    User { text: String },
    /// What the agent answered: Markdown as it wrote it.
    Assistant { text: String },
    /// The agent's thinking, where it records any.
    Thinking { text: String },
    /// A tool the agent called.
    Tool {
        name: String,
        /// What it was called on, on one line: a path, a command, a pattern.
        /// At most 200 characters, and empty when the call names nothing.
        summary: String,
        state: ToolState,
        /// What it answered, or null while it runs or when it answered
        /// nothing to read.
        output: Option<ToolOutput>,
        /// The files it changed, one entry a file, where the agent's record
        /// holds the change. Left out when there is none. Added in 4.18.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<FileEdit>>", optional)]
        edits: Vec<FileEdit>,
        /// The agent's whole to-do list as it stands after this call, for a
        /// call that wrote it. Left out for any other call. Added in 4.18.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<TodoItem>>", optional)]
        todos: Vec<TodoItem>,
    },
}

/// Where a tool call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ToolState {
    /// No result is recorded yet.
    Running,
    Done,
    /// Its result says it failed, or it was refused or interrupted.
    Failed,
}

/// What a tool answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutput {
    /// Its first 16 KB.
    pub text: String,
    /// Whether there was more than `text` holds.
    pub truncated: bool,
}

/// What a tool call did, or would do, to one file. Added in 4.18.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileEdit {
    /// The file, as the agent named it.
    pub path: String,
    pub change: EditChange,
    /// Where a moved file went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub moved_to: Option<String>,
    /// How many lines the whole change adds, those cut from `hunks` too.
    pub added: u32,
    /// How many lines the whole change removes, those cut from `hunks` too.
    pub removed: u32,
    /// The changed lines with the lines around them, in the file's order. A
    /// block carries at most 32 KB of lines, and so does a prompt.
    pub hunks: Vec<DiffHunk>,
    /// Whether the change has more lines than `hunks` hold.
    pub truncated: bool,
}

/// What became of an edited file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum EditChange {
    Added,
    Changed,
    Deleted,
    /// It has another path now, `movedTo`, and may have changed as well.
    Moved,
}

/// One run of lines of a [`FileEdit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    /// The first line's number in the file before the change. Absent where
    /// the agent recorded no line numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub old_start: Option<u32>,
    /// The first line's number in the file after the change. Absent where
    /// the agent recorded no line numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub new_start: Option<u32>,
    /// Each line led by a space where it stayed, `+` where it was added and
    /// `-` where it was removed.
    pub lines: Vec<String>,
}

/// One entry of an agent's to-do list. Added in 4.18.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    /// On one line, at most 200 characters.
    pub text: String,
    pub state: TodoState,
}

/// Where a to-do stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum TodoState {
    Pending,
    /// The agent is on it.
    Now,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationBeforeRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    /// The id of the earliest block the client has.
    pub before: String,
    /// The most blocks to answer: 200 at most, whatever is asked.
    pub limit: u32,
}

/// Earlier blocks of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPage {
    /// The blocks just before the one asked about, oldest first.
    pub blocks: Vec<ConversationBlock>,
    /// Whether the conversation holds blocks before the first of these.
    pub has_earlier: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueMessageRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    /// The session's next turn, as the person wrote it.
    pub text: String,
}

/// A queued text, as `session:messages` lists it and `session:cancelQueued`
/// names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnqueuedMessage {
    #[ts(type = "number")]
    pub message_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct CancelQueuedRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    #[ts(type = "number")]
    pub message_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct CancelledMessage {
    /// Whether the text was still waiting, and so will never be typed. False
    /// for one already typed, dropped or cancelled, and for an id that is no
    /// client's message to this session.
    pub cancelled: bool,
}

/// A text a client queued for a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClientMessage {
    #[ts(type = "number")]
    pub id: u64,
    pub text: String,
    /// When it was queued, in epoch milliseconds.
    #[ts(type = "number")]
    pub at: u64,
    pub state: ClientMessageState,
    /// Why it waits, while it is queued; null once it is not.
    pub waits_for: Option<MessageWait>,
}

/// Where a client's message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClientMessageState {
    /// It waits in the session's queue.
    Queued,
    /// It was typed into the session as its next turn.
    Sent,
    /// A client took it back before it was typed.
    Cancelled,
    /// The session ended before it could be typed.
    Dropped,
}

/// Why a queued message waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum MessageWait {
    /// A person has typed in the session's terminal since its last turn, and
    /// their keys come first.
    PersonTyped,
    /// The session waits on a prompt a person must answer.
    Prompt,
    /// The session has not begun its first turn.
    NotStarted,
    /// The session is in a turn, or takes the messages queued before this
    /// one first.
    Working,
}
