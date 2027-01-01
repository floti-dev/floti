//! A session's conversation as its agent records it, and the messages a
//! client queues for the session.
//!
//! A client that reads a session without drawing its terminal subscribes to
//! [`SessionConversation`] for what was said, and to [`SessionMessages`] for
//! where the texts it sent stand. Both are keyed by session, so a client
//! follows several sessions at once, each with its own snapshot and numbers.
//! [`SessionTasks`] is what the agent has running in the background, and
//! [`SessionChangedFiles`] the files it and its children changed.
//! All of that comes from the agent's own records, never its screen.
//! [`SessionLinks`] is the plugins' pages they are about, as those plugins
//! left them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bytes::Bytes;
use crate::channel::Catalogue;
use crate::channels::plugins::PluginParams;

pub(super) fn declare(catalogue: &mut Catalogue) {
    catalogue
        .keyed_event::<SessionConversation>()
        .request::<ConversationBefore>()
        .request::<ConversationPicture>()
        .request::<SessionPicture>()
        .request::<SessionEnqueue>()
        .request::<SessionCancelQueued>()
        .request::<SessionSendNow>()
        .keyed_event::<SessionMessages>()
        .keyed_event::<SessionTasks>()
        .keyed_event::<SessionChangedFiles>()
        .request::<SessionFileEdits>()
        .keyed_event::<SessionLinks>()
        .request::<SessionTakeLink>();
}

/// The most blocks a conversation's snapshot or one page of earlier blocks
/// holds.
pub const CONVERSATION_BLOCKS: usize = 200;

/// The most blocks a phone's subscription starts with: about a screenful, as
/// its connection may be slow.
pub const PHONE_CONVERSATION_BLOCKS: usize = 30;

/// The most a tool call's one-line summary holds, in characters.
pub const TOOL_SUMMARY_CHARS: usize = 200;

/// The most of a tool call's output a block carries, in bytes.
pub const TOOL_OUTPUT_BYTES: usize = 16 * 1024;

/// The most of its edits' lines a block carries, in bytes, every file's
/// together.
pub const EDIT_LINES_BYTES: usize = 32 * 1024;

/// The most bytes of a picture one `conversation:picture` answer or one
/// `session:picture` request carries: 4 MiB, as a `plugins:file` answer does.
pub const PICTURE_PIECE_LEN: u64 = 4 * 1024 * 1024;

/// The most edits one `session:fileEdits` answer holds.
pub const FILE_EDITS: usize = 50;

/// The length of `session:enqueue`'s `once`.
pub const ENQUEUE_ONCE_LEN: usize = 16;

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
    /// One picture of a conversation's block, from `offset` on: at most
    /// [`PICTURE_PIECE_LEN`] bytes of it. Fails with a sentence when the
    /// conversation the session is in now holds no such picture, or it cannot
    /// be read. Added in 4.19.
    ConversationPicture = "conversation:picture", ConversationPictureRequest => PicturePiece
}

request_channel! {
    /// Sends the host a piece of a picture that a message will carry
    /// (`session:enqueue`'s `pictures`), under an id the client chose. Fails
    /// with a sentence when the host does not take the picture. Added in 4.19.
    SessionPicture = "session:picture", SessionPictureRequest => ReceivedPicture, needs Terminal
}

request_channel! {
    /// Queues a text as a session's next turn. It is typed once the session
    /// can take a turn, behind whatever was queued before it, and never over
    /// a person's typing or into a prompt. Fails with a sentence when it has
    /// neither text nor pictures, when one of its pictures is not here whole,
    /// or when the session has ended or takes no typed turns.
    SessionEnqueue = "session:enqueue", EnqueueMessageRequest => EnqueuedMessage, needs Terminal
}

request_channel! {
    /// Takes back a queued text that has not been typed yet.
    SessionCancelQueued = "session:cancelQueued", CancelQueuedRequest => CancelledMessage, needs Terminal
}

request_channel! {
    /// Gives a queued text to the agent during the turn it waits for, before
    /// whatever was queued ahead of it. A text whose turn has ended by then is
    /// typed as the queue has it. Answers whether it was typed: not over a
    /// person's typing or into a prompt, and not where the agent takes none
    /// during a turn. Added in 4.42.
    SessionSendNow = "session:sendNow", SendNowRequest => SentNow, needs Terminal
}

event_channel! {
    /// The texts clients queued for one session and where each stands, the
    /// whole list on every change, oldest first: every one still queued and
    /// the latest of the others. What agents send is not here.
    SessionMessages = "session:messages", keyed HostSessionKey, state Vec<ClientMessage>
}

event_channel! {
    /// What one session's agent has running in the background by its own
    /// means, the whole of it on every change. The host looks only while a
    /// client is subscribed. Added in 4.26.
    SessionTasks = "session:tasks", keyed HostSessionKey, state BackgroundTasks
}

event_channel! {
    /// The files one session and every session below it changed, as their
    /// agents recorded it: the whole list first, then what became of it. The
    /// host looks only while a client is subscribed. Added in 4.43.
    SessionChangedFiles = "session:changes", keyed HostSessionKey,
        state ChangedFilesEvent, snapshot ChangedFiles
}

request_channel! {
    /// The edits of one file that `session:changes` lists, with their lines,
    /// the latest first, whether or not the file is there still. Fails with a
    /// sentence when these sessions changed no such file, when it is not known
    /// because a record could not be read, or when they no longer hold the
    /// edit `before` names. Added in 4.43.
    SessionFileEdits = "session:fileEdits", FileEditsRequest => FileEditsPage
}

event_channel! {
    /// The pages of plugins that one session and every session below it are
    /// about, as the plugins left them: the whole list first, then what became
    /// of it. Those of a plugin that is off or gone are not in it. The host
    /// looks only while a client is subscribed. Added in 4.44.
    SessionLinks = "session:links", keyed HostSessionKey,
        state PluginLinksEvent, snapshot PluginLinks
}

request_channel! {
    /// Takes a link away from the list of one session, and from no other's:
    /// it is back once the plugin links that page again. Added in 4.44.
    SessionTakeLink = "session:takeLink", TakeLinkRequest => ()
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
    /// The latest blocks, oldest first: at most 200, or 30 for a phone, and
    /// fewer when they would not fit one frame.
    pub blocks: Vec<ConversationBlock>,
    /// Whether the conversation holds blocks before the first of these,
    /// which `conversation:before` answers.
    pub has_earlier: bool,
    /// What the blocks before the first of these came to. Left out when there
    /// are none, and by a host before protocol 4.33, which does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub before: Option<EarlierWork>,
    /// The model it is on and how full its context is. Left out while nothing
    /// is known of either, and by a host before protocol 4.38.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub using: Option<ModelUse>,
    /// How long the host took, in milliseconds, from getting the subscription
    /// to having this ready, with what it waited for. Only what a subscription
    /// starts with has it. Added in 4.51.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub took_ms: Option<u32>,
}

/// The model a conversation is on and what it holds of its context, as the
/// agent last recorded them. What is not known is left out. Added in 4.38.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelUse {
    /// The model by the id the agent records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub context: Option<ContextUse>,
}

/// How much of its context a conversation takes, as its agent counts it. Added
/// in 4.38.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContextUse {
    #[ts(type = "number")]
    pub tokens: u64,
    /// The tokens the agent counts them against: the model's window, or the
    /// size the agent compacts at. Left out where that is not known: a share
    /// is never guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub window: Option<u64>,
}

/// What a part of a conversation came to, for a client that has not read it.
/// Added in 4.33.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct EarlierWork {
    /// The files its calls changed, in order, without their lines: `hunks` is
    /// empty. Changes to one file may be counted together in one entry.
    pub edits: Vec<FileEdit>,
    /// The agent's to-do list as it stood after it, empty when it had none.
    pub todos: Vec<TodoItem>,
}

/// What changed in a session's conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum ConversationEvent {
    /// New blocks, in order, after every one before them. There are none
    /// where only `using` changed.
    Append {
        blocks: Vec<ConversationBlock>,
        /// The model and context as they are now, whole, where they changed.
        /// Added in 4.38.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        using: Option<ModelUse>,
    },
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
    /// The pictures in it, in order, which `conversation:picture` answers by
    /// their place here. Left out when it has none. Added in 4.19.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<BlockPicture>>", optional)]
    pub pictures: Vec<BlockPicture>,
}

/// A picture in a block: what is known of it without its bytes. Added in
/// 4.19.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BlockPicture {
    /// Its media type, such as `image/png`.
    #[serde(rename = "type")]
    pub media_type: String,
    /// Its whole size, where the agent's record tells it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub bytes: Option<u64>,
    /// In pixels, where it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub width: Option<u32>,
    /// In pixels, where it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub height: Option<u32>,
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
        /// The version of an artifact the call published. Left out for any
        /// other call. Added in 4.30.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        artifact: Option<PublishedArtifact>,
    },
}

/// The version of an artifact a tool call published, which
/// `artifacts:list` says the rest of. The artifact may have been deleted
/// since. Added in 4.30.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PublishedArtifact {
    /// The artifact's id.
    pub id: String,
    pub version: u32,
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
    /// The pictures that go with it, in order, each by the `uploadId` its
    /// bytes were sent under on `session:picture`. Left out when it has none.
    /// Added in 4.19.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub pictures: Vec<String>,
    /// [`ENQUEUE_ONCE_LEN`] random bytes the client made for this text. A
    /// second request with the same ones for the same session queues nothing
    /// and answers the first one's `messageId`, so a client that never heard
    /// the answer can send it again. Added in 4.21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub once: Option<Bytes>,
}

/// Names a piece of one picture of a conversation. Added in 4.19.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPictureRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    pub block_id: String,
    /// The picture's place in the block's `pictures`, from 0.
    pub index: u32,
    /// Where in the picture to start.
    #[ts(type = "number")]
    pub offset: u64,
}

/// A picture, or the part of it from an offset. A client reads from
/// `offset + body.length` until it holds `totalBytes`; an offset at or past
/// the end answers an empty body. Added in 4.19.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PicturePiece {
    /// Its media type, such as `image/png`.
    #[serde(rename = "type")]
    pub media_type: String,
    /// The length of the whole picture.
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub body: Bytes,
}

/// A piece of a picture for the session's next messages. Added in 4.19.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionPictureRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    /// The client's own id for the picture, the same in each of its pieces.
    pub upload_id: String,
    /// Where in the picture this piece starts.
    #[ts(type = "number")]
    pub offset: u64,
    /// The length of the whole picture.
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// At most 4 MiB.
    pub body: Bytes,
}

/// How much of a picture the host holds. Added in 4.19.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReceivedPicture {
    /// The bytes it has from the picture's start: where the next piece
    /// starts, and `totalBytes` once it has them all.
    #[ts(type = "number")]
    pub received_bytes: u64,
}

/// What a session's agent has running in the background. Added in 4.26.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTasks {
    /// Those its records say were started and have not ended, oldest first;
    /// empty when nothing runs, as once the session has ended. Null when that
    /// cannot be told: the records could not be read, or this session's agent
    /// does not record it.
    pub tasks: Option<Vec<BackgroundTask>>,
}

/// One thing an agent runs in the background. What Floti runs for it, its
/// children and its commands, are sessions of their own and not here. Added
/// in 4.26.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTask {
    /// The agent's own id for it, one of a kind within the session.
    pub id: String,
    pub kind: BackgroundTaskKind,
    /// What the agent called it, else its command line, on one line of at
    /// most 200 characters.
    pub name: String,
    /// Whether `name` is the command line, as the agent called it nothing.
    pub name_is_command_line: bool,
    /// When it was started, in epoch milliseconds.
    #[ts(type = "number")]
    pub started_at_ms: u64,
    /// The file on the host that what it writes goes to, as the agent's record
    /// names it. Absent where the record names none, as a subagent's. Added in
    /// 4.34.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub output: Option<String>,
}

/// What runs in the background. Added in 4.26.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundTaskKind {
    /// A command, one that watches for something among them.
    Command,
    /// A subagent.
    Agent,
}

/// The files a session and the sessions below it changed. Added in 4.43.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFiles {
    /// Each file once, the latest changed first.
    pub files: Vec<ChangedFile>,
    /// Whether every session's record has been looked at: more may come while
    /// it is false.
    pub whole: bool,
    /// How many of the sessions have a record that could not be read, so that
    /// what they changed may not be among `files`. Each is tried again.
    pub unread: u32,
}

/// What became of a [`ChangedFiles`]. Added in 4.43.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFilesEvent {
    /// The files that are new or say something else now, whole, the latest
    /// changed first.
    pub files: Vec<ChangedFile>,
    /// The `path` of each file that is not listed any more.
    pub gone: Vec<String>,
    pub whole: bool,
    pub unread: u32,
}

/// A file that sessions changed, all their edits together. Added in 4.43.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    /// Its whole path, one in an agent's worktree as the project's own file:
    /// one of a kind in the list.
    pub path: String,
    /// The path to show: from the project's folder on where it is in it, and
    /// from `~` on where it is in the home folder.
    pub name: String,
    /// Where to open it when that is not `path`: in the worktree it was
    /// changed in last, while that is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
    pub added: u32,
    pub removed: u32,
    pub deleted: bool,
    /// When it was changed last, in epoch milliseconds.
    #[ts(type = "number")]
    pub at: u64,
    /// The name of the session below that changed it last. Left out when no
    /// session below changed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child: Option<String>,
}

/// The plugin pages a session and the sessions below it are about. Added in
/// 4.44.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginLinks {
    /// Each page once, the latest linked first.
    pub links: Vec<PluginLink>,
}

/// What became of a [`PluginLinks`]. Added in 4.44.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginLinksEvent {
    /// The links that are new or say something else now, whole.
    pub links: Vec<PluginLink>,
    /// The `id` of each link that is not listed any more.
    pub gone: Vec<String>,
}

/// A page of a plugin, with what the plugin says of it. Its texts are shown as
/// they are, never as markup. Added in 4.44.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginLink {
    /// The same for the same page: one of a kind in the list.
    pub id: String,
    pub plugin: String,
    /// One of the tabs the plugin's manifest declares, as it reads now.
    pub tab: String,
    pub params: PluginParams,
    pub title: String,
    /// A word or two on how it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    /// What links to the page wherever it stands as a word in the chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// When it was linked last, in epoch milliseconds. No two are the same.
    #[ts(type = "number")]
    pub at: u64,
    /// The name of the session below that it was linked in last. Left out
    /// where that was the session itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child: Option<String>,
}

/// Names a link in one session's list. Added in 4.44.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TakeLinkRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    /// The link's `id`.
    pub id: String,
}

/// Asks for one file's edits. Added in 4.43.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileEditsRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    /// The file's whole path, as `session:changes` lists it or in a worktree.
    pub path: String,
    /// The last page's `earlier`. Left out for the latest edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub before: Option<String>,
    /// The most edits to answer: 50 at most, whatever is asked.
    pub limit: u32,
}

/// Some of the edits of one file, the latest first. Added in 4.43.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileEditsPage {
    pub edits: Vec<RecordedEdit>,
    /// The id to ask for what is `before` this page with. Left out when these
    /// are the earliest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub earlier: Option<String>,
    /// How many edits of this page are not in the agents' records any more,
    /// and so not in `edits`.
    pub lost: u32,
}

/// One edit of a file as it was recorded. Added in 4.43.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RecordedEdit {
    /// Stays the edit's own.
    pub id: String,
    /// When it was recorded, in epoch milliseconds.
    #[ts(type = "number")]
    pub at: u64,
    /// What the session that made it is called.
    pub session: String,
    /// The edit, its paths whole and in the project.
    pub edit: FileEdit,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SendNowRequest {
    #[ts(type = "number")]
    pub host_session_id: u64,
    #[ts(type = "number")]
    pub message_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SentNow {
    /// Whether the text was typed. False for one that waits on, one that no
    /// longer waited, and an id that is no client's message to this session.
    pub sent: bool,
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
    /// The `uploadId`s of the pictures that go with it. Left out when it has
    /// none. Added in 4.19.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub pictures: Vec<String>,
    /// It may not have been submitted, or only in part: a person typed in the
    /// session's terminal, a prompt opened, or the session or the host ended,
    /// after its typing began and before the host knew it done. Nothing more of
    /// it is typed. Only ever true of one that is `dropped`, and left out when
    /// it is not. Added in 4.19.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub unsure: bool,
    /// `session:sendNow` can give it to the agent now: it waits only for the
    /// agent's turn to end, and the agent takes a message during one. Left out
    /// when it cannot, and by a host before protocol 4.42.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub can_send_now: bool,
}

/// Where a client's message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClientMessageState {
    /// It waits in the session's queue.
    Queued,
    /// It was typed into the session, as its next turn or during the one it
    /// was in.
    Sent,
    /// A client took it back before it was typed.
    Cancelled,
    /// It will not be typed: the session ended first, one of its pictures was
    /// gone, or its typing was broken off ([`ClientMessage::unsure`]).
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
