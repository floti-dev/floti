// Generated from the floti-protocol crate by `cargo run -p floti-protocol --bin generate`. Do not edit.

/** The protocol version these declarations describe. */
export const PROTOCOL_VERSION = { major: 4, minor: 51 } as const;

/** The link version of the session keeper a host of this build takes back. */
export const KEEPER_LINK_VERSION = 1;

/** The largest frame body, in bytes. */
export const MAX_FRAME_LEN = 16777216;

/** Credit each direction of a new stream starts with, in bytes. */
export const DEFAULT_INITIAL_CREDIT = 262144;

/**
 * A phone that was added by a code.
 */
export type AddedPhone = { 
/**
 * Its device key's fingerprint, as `devices:attached` gives it.
 */
id: string, 
/**
 * The name it gave when it last connected.
 */
name: string, 
/**
 * When it was added, by the host's clock, as RFC 3339 text.
 */
addedAt: string, 
/**
 * When it was last connected by the host's door, in the same form.
 */
lastSeenAt: string, 
/**
 * Whether it is connected by that door now.
 */
connected: boolean, };

/**
 * What a browser tool call came to.
 */
export type AgentBrowserOutcome = { "status": "done", value: unknown, } | { "status": "failed", message: string, };

/**
 * The client's answer to a browser tool call.
 */
export type AgentBrowserToolAnswer = { 
/**
 * The `callId` of the call it answers.
 */
callId: number, outcome: AgentBrowserOutcome, };

/**
 * One browser tool call.
 */
export type AgentBrowserToolCall = { 
/**
 * Chosen by the host; the answer names it.
 */
callId: number, 
/**
 * The id of the hosted session whose agent called the tool.
 */
session: number, 
/**
 * The tool's name, such as `browser_navigate`.
 */
tool: string, 
/**
 * The tool's arguments, as the agent sent them.
 */
arguments: unknown, };

/**
 * What a write, a delete, a restore or an add came to.
 */
export type AgentChange = { 
/**
 * Whether the folder changed. False with no refusal when it already
 * held what was asked.
 */
changed: boolean, 
/**
 * The agent's file as it is now: after the change, or as it stands when
 * the change was refused; null when there is none.
 */
file: AgentFile | null, 
/**
 * Why nothing changed, as a sentence; null when the change was made or
 * nothing needed to.
 */
refusal: string | null, 
/**
 * The parser's problems with the text, when they are why it was
 * refused.
 */
problems: Array<AgentProblem>, 
/**
 * Set when the file is not what the client's change was based on.
 */
conflict: AgentConflict | null, };

/**
 * The file on disk, which is not what the client's change was based on.
 */
export type AgentConflict = { 
/**
 * The file's hash now; null when there is no file.
 */
onDiskHash: string | null, 
/**
 * The file's text now; null when there is no file.
 */
onDiskText: string | null, };

/**
 * What a floti-desktop tool call came to.
 */
export type AgentDesktopOutcome = { "status": "done", value: unknown, } | { "status": "failed", message: string, };

/**
 * The client's answer to a floti-desktop tool call.
 */
export type AgentDesktopToolAnswer = { 
/**
 * The `callId` of the call it answers.
 */
callId: number, outcome: AgentDesktopOutcome, };

/**
 * One floti-desktop tool call.
 */
export type AgentDesktopToolCall = { 
/**
 * Chosen by the host; the answer names it.
 */
callId: number, 
/**
 * The id of the hosted session whose agent called the tool.
 */
session: number, 
/**
 * The tool's name, such as `desktop_open`.
 */
tool: string, 
/**
 * The tool's arguments as the host passes them on: for `desktop_open`
 * a [`DesktopOpen`].
 */
arguments: unknown, };

/**
 * An agent's fields, as a start reads them.
 */
export type AgentFields = { description: string, profile: string | null, 
/**
 * The backends that may run its children, in order; empty for every
 * installed agent backend.
 */
backends: Array<string>, 
/**
 * The model each backend runs it with, by backend id.
 */
models: { [key in string]?: string }, 
/**
 * The effort each backend runs it with, by backend id.
 */
efforts: { [key in string]?: EffortLevel }, permission: PermissionMode | null, worktree: boolean, canStart: boolean, allowedTools: Array<string>, disallowedTools: Array<string>, 
/**
 * For a plain command line: the command, and the keys that submit a
 * task and stop it.
 */
command: string | null, submit: string | null, stop: string | null, 
/**
 * What its launches on Pi are given of Pi's own options (protocol
 * 4.40); null for none.
 */
pi?: PiOptions | null, };

/**
 * One agent's file.
 */
export type AgentFile = { name: string, 
/**
 * The file, such as `reviewer.md`.
 */
file: string, 
/**
 * Whether the text is the folder's file; false for a shipped agent a
 * host serves while it has no agents folder.
 */
inFolder: boolean, 
/**
 * The whole text.
 */
text: string, 
/**
 * The SHA-256 of the file's bytes, as lowercase hex: what a write or a
 * delete names as the text it was based on.
 */
hash: string, 
/**
 * Each value of the front matter as written, in the file's order, with
 * the line its field is on, whether or not the file is an agent.
 */
values: Array<AgentWrittenValue>, 
/**
 * The fields as a start reads them; null when the file is not an agent.
 */
fields: AgentFields | null, 
/**
 * The text after the front matter: the agent's instructions.
 */
body: string, 
/**
 * Every problem with it; empty when it is an agent.
 */
problems: Array<AgentProblem>, unusedLines: Array<AgentUnusedLine>, };

/**
 * An agent's instructions to render.
 */
export type AgentInstructions = { 
/**
 * The Markdown after the front matter, as the client has it now.
 */
text: string, };

/**
 * An agent, by name.
 */
export type AgentName = { name: string, };

/**
 * A call nobody waits on any more.
 */
export type AgentPluginCallCancel = { 
/**
 * The `callId` of the call withdrawn.
 */
callId: number, };

/**
 * The session a plugin tool call came from, as the plugin is told it: never
 * the host's row id and nothing of the session's conversation.
 */
export type AgentPluginCaller = { 
/**
 * Minted by the host when the session launched, random, and the same id
 * the plugin's `sessions.list` and `sessions` event show it under.
 */
id: string, 
/**
 * The session's name.
 */
label: string, 
/**
 * The folder it runs in.
 */
folder: string, };

/**
 * What a plugin tool call came to.
 */
export type AgentPluginOutcome = { "status": "done", value: unknown, } | { "status": "failed", message: string, };

/**
 * One plugin's tools, as a session reads them.
 */
export type AgentPluginServer = { 
/**
 * Its name as a session lists it, such as `floti-plugin-trackr`: the
 * name the user's permission rules use.
 */
name: string, 
/**
 * The plugin's id: lower-case letters, digits and dashes. The server is
 * served at `/mcp/plugin/<plugin>`.
 */
plugin: string, 
/**
 * What `initialize` tells a session, exactly as it reads it.
 */
instructions: string, tools: Array<AgentPluginTool>, };

/**
 * The plugin tool servers one client answers.
 */
export type AgentPluginServers = { servers: Array<AgentPluginServer>, };

/**
 * One tool of a plugin's server.
 */
export type AgentPluginTool = { name: string, description: string, 
/**
 * Its arguments' JSON Schema, an object.
 */
inputSchema: unknown, 
/**
 * Changes nothing: listed with `readOnlyHint`, and allowed without
 * asking in the sessions launched while it is offered.
 */
readOnly: boolean, };

/**
 * The client's answer to a plugin tool call.
 */
export type AgentPluginToolAnswer = { 
/**
 * The `callId` of the call it answers.
 */
callId: number, outcome: AgentPluginOutcome, };

/**
 * One plugin tool call.
 */
export type AgentPluginToolCall = { 
/**
 * Chosen by the host; the answer and a cancel name it.
 */
callId: number, 
/**
 * The id of the hosted session whose agent called the tool.
 */
session: number, 
/**
 * That session as the plugin knows it, minted by the host; null while
 * the host has no running session to name.
 */
caller: AgentPluginCaller | null, 
/**
 * The plugin's id.
 */
plugin: string, 
/**
 * The tool's name, as the server lists it.
 */
tool: string, 
/**
 * The tool's arguments, as the agent sent them.
 */
arguments: unknown, };

/**
 * One problem with an agent file.
 */
export type AgentProblem = { 
/**
 * The field it concerns, as the file spells it; null for a problem with
 * the whole file, such as front matter that does not parse.
 */
field: string | null, 
/**
 * The file's line it concerns, from 1; null when it concerns no one
 * line, such as a file that could not be read.
 */
line: number | null, 
/**
 * What is wrong, as a sentence fragment.
 */
message: string, 
/**
 * The backend id it concerns, for a problem with one backend's entry of
 * a field keyed by backend, such as `model` or `effort`. Absent for any
 * other problem, and from a host before this field.
 */
backend?: string, };

/**
 * One agent, as a listing shows it.
 */
export type AgentSummary = { name: string, description: string, 
/**
 * The file it is read from, such as `reviewer.md`; null for the default
 * the host makes from its backends, and for a shipped agent a host
 * serves while it has no agents folder.
 */
file: string | null, 
/**
 * The file's hash, as `agents:read` gives it; null where there is no
 * file.
 */
hash: string | null, 
/**
 * The installed backends it can run on, in the agent's order.
 */
backends: Array<string>, worktree: boolean, canStart: boolean, 
/**
 * The lines its file has that Floti no longer reads, in the file's
 * order.
 */
unusedLines: Array<AgentUnusedLine>, 
/**
 * Its fields, as a start reads them: what a launcher fills its pickers
 * with when a person starts a session as it.
 */
fields: AgentFields, 
/**
 * Why none of the host's backends can run it, as a sentence, when
 * `backends` is empty: none it lists is installed, or none that is can
 * enforce its rules. Null when one can.
 */
cannotRun: string | null, };

/**
 * A line an agent file has that Floti no longer reads: accepted and
 * ignored.
 */
export type AgentUnusedLine = { field: string, 
/**
 * The file's line, from 1.
 */
line: number, };

/**
 * One checkout under `.floti/worktrees`.
 */
export type AgentWorktree = { 
/**
 * The folder's name, which is also the branch's after `agent/`.
 */
name: string, 
/**
 * The checkout's root.
 */
folder: string, 
/**
 * The branch checked out there; null for a detached checkout.
 */
branch: string | null, 
/**
 * The session that last worked there, a running one first; null when
 * none ever did.
 */
child: WorktreeChild | null, 
/**
 * Whether git sees a modified or untracked file there. Null when git
 * could not be asked, which is not the same as nothing changed.
 */
uncommitted: boolean | null, };

/**
 * A project's agent worktrees, by name.
 */
export type AgentWorktrees = { worktrees: Array<AgentWorktree>, };

/**
 * One field's value as the file writes it.
 */
export type AgentWrittenValue = { 
/**
 * The field, as the file spells it.
 */
field: string, 
/**
 * The line it is on, from 1.
 */
line: number, 
/**
 * What follows the field's colon, and the indented lines under it with
 * their common indent taken off, trimmed.
 */
value: string, };

/**
 * What changed in the agents folder.
 */
export type AgentsChange = { 
/**
 * The agents whose files came, went or have other text, by the files'
 * names without `.md`, sorted. None where no file did.
 */
names: Array<string>, };

/**
 * Every agent a host has at one moment.
 */
export type AgentsListing = { 
/**
 * The agents folder, as the host spells it.
 */
folder: string, 
/**
 * Why this host changes nothing in its agents folder, as a sentence;
 * null when it may.
 */
readOnly: string | null, 
/**
 * The agents, the default first, then by name.
 */
agents: Array<AgentSummary>, 
/**
 * The files in the folder that are not agents, by name.
 */
bad: Array<BadAgentFile>, 
/**
 * The shipped agents the host would add, by name: those whose file the
 * folder does not have and that `agents` does not list already.
 */
shipped: Array<ShippedAgent>, 
/**
 * The host's agent backends as they are now, in its order, as the
 * welcome lists them: an agent CLI updated since the connection was
 * made brings its new models and levels here. Null from a host before
 * protocol 4.7, whose welcome's backends stand.
 */
installed?: Array<BackendDescriptor> | null, 
/**
 * The ids of the backends in `installed` that this host has now, in its
 * order: one whose executable it finds (the one the user chose where
 * they chose one), or one with no executable to find. Read from the
 * disk alone, with no agent CLI run, so a launcher lists them at once;
 * a CLI's version and sign-in are `setup:status`'s to say. Null from a
 * host before protocol 4.15, whose client asks `setup:status` instead.
 */
found?: Array<BackendId> | null, 
/**
 * The backend a start that names none, and no profile that names one,
 * runs on now, by the host's order: its default agent CLI where that is
 * ready, else the first that is. Null from a host before protocol 4.11.
 */
startsOn?: BackendId | null, };

export type AllowMoreStartsRequest = { 
/**
 * The parent session's row id.
 */
parentId: number, };

export type AllowMoreStartsResult = { 
/**
 * How many more starts the parent may make now.
 */
added: number, };

/**
 * A lost session not reopened because its conversation already runs.
 */
export type AlreadyRunning = { 
/**
 * The lost row that was asked for.
 */
from: number, 
/**
 * The running session that holds its conversation.
 */
session: SessionRecord, };

export type AnswerPromptRequest = { hostSessionId: number, 
/**
 * The [`SessionPrompt::id`] of the prompt the person answered.
 */
promptId: string, answer: PromptAnswer, };

/**
 * The answer was given: its key was pressed.
 */
export type AnsweredPrompt = Record<string, never>;

/**
 * The host's identity.
 */
export type AppInfo = { version: string, mode: AppMode, dataDir: string, dbFile: string, 
/**
 * The host's log file (`host.log` in its logs folder), where its
 * standard error and any panic land.
 */
logFile: string, 
/**
 * Whether a desktop started the host (`floti host --desktop`), rather
 * than the user's sign-in or a shell.
 */
desktop: boolean, 
/**
 * Migration tags this build applied or found already applied.
 */
migrations: Array<string>, 
/**
 * The Windows build number of the host's machine, for a terminal
 * renderer's ConPTY quirks; null on any other OS.
 */
windowsBuild: number | null, 
/**
 * The host's home directory, so a long path can be shown from `~`.
 * For showing only; every path the host acts on stays absolute.
 */
home: string, 
/**
 * The releases page, opened by the client and never fetched.
 */
releasesUrl: string, };

/**
 * How the host was started, which decides where its data lives.
 */
export type AppMode = "dev" | "dev-live" | "portable" | "installed";

/**
 * One message of an archived conversation.
 */
export type ArchiveMessage = { uuid: string, role: ArchiveRole, 
/**
 * Epoch ms.
 */
at: number, text: string, 
/**
 * True for one of the agent's messages that is only its thinking
 * (protocol 3.0), which never ends a turn as its reply. Absent for any
 * other, and for one archived before the archive told them apart.
 */
thinking?: boolean, };

export type ArchiveRole = "user" | "assistant";

/**
 * What the archive holds for a conversation. "Never captured" is the
 * absence of a value, and is not the same fact as `evicted`.
 */
export type ArchiveSessionState = "archived" | "evicted";

/**
 * What the archive holds.
 */
export type ArchiveStats = { sessions: number, 
/**
 * Conversations the ceiling dropped.
 */
evictedSessions: number, messages: number, rawBytes: number, 
/**
 * Compressed message bodies: what the ceiling is enforced against.
 */
storedBytes: number, 
/**
 * The ceiling in force.
 */
maxBytes: number, 
/**
 * Last-message time of the oldest and newest archived conversation.
 */
oldestAt: number | null, newestAt: number | null, };

/**
 * One archived conversation. `messages` is empty for an evicted one, and the
 * row is still returned.
 */
export type ArchivedConversation = { sessionId: string, 
/**
 * The transcript it was read from. Usually gone by the time this is read.
 */
sourceFile: string, state: ArchiveSessionState, firstAt: number | null, lastAt: number | null, messageCount: number, 
/**
 * Message text as read, before compression.
 */
rawBytes: number, 
/**
 * What it costs in the database now. Zero once evicted.
 */
storedBytes: number, 
/**
 * ISO 8601.
 */
capturedAt: string, 
/**
 * ISO 8601, or null.
 */
evictedAt: string | null, messages: Array<ArchiveMessage>, };

/**
 * What an artifact address answered, or the part of it from an offset.
 *
 * A client reads from `offset + body.length` until it holds `totalBytes`.
 * An offset at or past the end answers 200 with an empty body. A refusal
 * answers its whole text whatever the offset.
 */
export type ArtifactBytes = { 
/**
 * 200, or the refusal: 400 for an address that is not one, 404 for a
 * token or file that is not there, 403 for a path out of the pinned
 * folder.
 */
status: number, 
/**
 * Every header the address is served with, `content-type` among them.
 */
headers: Array<ArtifactHeader>, 
/**
 * The length of the whole body.
 */
totalBytes: number, body: Uint8Array, };

export type ArtifactBytesRequest = { 
/**
 * An address `content:artifact` minted, or one beside it that a frame
 * loaded.
 */
url: string, 
/**
 * Where in the body to start. Left out, the body starts at its first
 * byte, so a file within one piece takes one request.
 */
offset: number, };

export type ArtifactDeleteRequest = { artifact: string, };

/**
 * One file of a version, or the part of it from an offset.
 *
 * A client reads from `offset + body.length` until it holds `totalBytes`.
 * An offset at or past the end answers 200 with an empty body.
 */
export type ArtifactFile = { 
/**
 * 200, or 404 for a version or a file that is not there.
 */
status: number, 
/**
 * What the file is served as, or `text/plain` for a refusal's text.
 */
contentType: string, 
/**
 * The length of the whole file, or of the refusal.
 */
totalBytes: number, body: Uint8Array, };

export type ArtifactFileEntry = { 
/**
 * The path `artifacts:file` takes: `/` between its parts, not
 * percent-encoded.
 */
path: string, bytes: number, 
/**
 * The SHA-256 of its content, as lowercase hex.
 */
sha256: string, };

export type ArtifactFileRequest = { artifact: string, version: number, 
/**
 * The path on the version's origin, percent-decoded, without its leading
 * `/`.
 */
path: string, 
/**
 * Where in the file to start. Left out, it starts at the first byte.
 */
offset: number, };

export type ArtifactFiles = { 
/**
 * The path of the file to open, at the top of the version: always HTML.
 */
entry: string, 
/**
 * The headers every file is served with, wherever the version is shown:
 * its `Content-Security-Policy`, and what lets the page's own files load
 * in the origin the policy gives it.
 */
headers: { [key in string]?: string }, 
/**
 * At most 2,000, in the order of their paths.
 */
files: Array<ArtifactFileEntry>, };

/**
 * One response header, its name lower-cased.
 */
export type ArtifactHeader = { name: string, value: string, };

/**
 * Where a frame may load an HTML artifact from.
 */
export type ArtifactLink = { url: string, token: string, };

export type ArtifactPicture = { contentType: string, body: Uint8Array, };

export type ArtifactPictureAnswer = { 
/**
 * Null when it has none, and to a request that gave one.
 */
picture: ArtifactPicture | null, };

export type ArtifactPictureRequest = { artifact: string, version: number, 
/**
 * The picture to give it: a PNG, JPEG or WebP of at most 2 MiB. Absent,
 * this asks for the one it has.
 */
draw?: Uint8Array, };

export type ArtifactRestoreRequest = { artifact: string, };

/**
 * The links one artifact is shared by. Each is null when it has none.
 */
export type ArtifactShare = { artifact: string, 
/**
 * For the user's tailnet.
 */
tailnet: ArtifactShareLink | null, 
/**
 * For anybody on the internet who has it.
 */
public: ArtifactShareLink | null, };

/**
 * A link to an artifact's newest version. It stays until it is stopped, and
 * opens nothing while the host cannot share.
 */
export type ArtifactShareLink = { 
/**
 * `shared`, `starting`, `failed` while it is not up and is tried again, or
 * `private` where a public one was asked for and could not be made: that
 * one is no link, and says why.
 */
phase: SharePhase, 
/**
 * Where it opens, while it is shared; null otherwise.
 */
address: string | null, 
/**
 * Who asked for it.
 */
askedBy: ShareAsker, 
/**
 * Why it is not up, as one sentence, or null when there is no more to
 * say.
 */
problem: string | null, 
/**
 * The page where the user can allow public links, when they are not.
 */
allowAt: string | null, 
/**
 * Whether it is so new that it may not open yet, as a public one is for
 * up to a minute.
 */
settling: boolean, };

export type ArtifactShareRequest = { artifact: string, 
/**
 * Whether to share it, or to stop.
 */
share: boolean, 
/**
 * Whether the link for anybody on the internet is meant, or the one on
 * the tailnet. Absent, a share is on the tailnet and a stop ends both.
 */
public?: boolean, };

export type ArtifactVersion = { number: number, kind: KeptArtifactKind, 
/**
 * The session that goes on with the conversation of the one that made
 * this version: that one itself, or a later one that resumed it. Null
 * when no session made it.
 */
session: number | null, sessionTitle: string | null, backend: BackendId, 
/**
 * In ISO 8601.
 */
madeAt: string, picture: boolean, };

/**
 * One version of one artifact.
 */
export type ArtifactVersionRequest = { artifact: string, version: number, };

export type ArtifactVersions = { 
/**
 * The newest first.
 */
versions: Array<ArtifactVersion>, };

export type ArtifactVersionsRequest = { artifact: string, };

/**
 * A device holding at least one open connection to the host.
 */
export type AttachedDevice = { 
/**
 * Its key's fingerprint, as `welcome.device` gives each connection its
 * own.
 */
fingerprint: string, 
/**
 * The name its client gave in `hello` when it attached: its device name,
 * or the client's own name when it gave none.
 */
name: string, 
/**
 * Whether it is connected from another computer, through `floti
 * connect`, rather than on the host's own.
 */
away: boolean, 
/**
 * When its first open connection was welcomed, by the host's clock, as
 * RFC 3339 text.
 */
since: string, 
/**
 * How many connections it holds open: its window, its other pages and
 * its sessions' screens each hold one.
 */
connections: number, };

/**
 * Every device attached to the host now.
 */
export type AttachedDevices = { 
/**
 * Each attached device once, however many connections it holds, in the
 * order they attached.
 */
devices: Array<AttachedDevice>, };

/**
 * One backend the host can run, and the features it declares.
 */
export type BackendDescriptor = { id: BackendId, 
/**
 * What to call it on screen, such as "Claude Code".
 */
name: string, 
/**
 * What it supports. A feature a newer host names and this version does
 * not know is dropped on decode, so it reads as Unknown here.
 */
features: Array<BackendFeature>, 
/**
 * How it takes a workspace: which instruction files it reads, and which
 * parts of a workspace reach it and which it has no equivalent for.
 */
workspace: WorkspaceSupport, 
/**
 * The models a launch can name for it, spelled as the agent's own model
 * option takes them, in the order a picker lists them. Empty is an agent
 * with no model to choose, or a host before protocol 4.4: the agent's
 * own default runs.
 */
models: Array<string>, 
/**
 * Who provides each model, by its id, for a picker to group them by.
 * Empty, and left out, for an agent that does not say: a picker then
 * takes the part of the id before `/`, where every id has one. Added in
 * 4.39.
 */
modelProviders?: { [key in string]?: string }, 
/**
 * The user's favorites among `models`, in their order, for a picker to
 * put first. Empty, and left out, for an agent that keeps none. Added
 * in 4.39.
 */
favoriteModels?: Array<string>, 
/**
 * The effort levels it takes, its own words, lowest first. Empty is an
 * agent with no effort setting, or a host before protocol 4.4, and a
 * launch that names one is refused.
 */
efforts: Array<EffortLevel>, 
/**
 * The levels of each model whose levels are not all of `efforts`, in
 * the agent's order: a model it does not name takes `efforts`. Empty
 * for an agent whose models all take the same, or a host before
 * protocol 4.7, which a client before it is never sent.
 */
modelEfforts: { [key in string]?: Array<EffortLevel> }, 
/**
 * Whether it has Auto: a mode of its own in which the agent's own judge
 * decides each action no rule names. Auto is offered only for a backend
 * that has it. A host before protocol 4.4 sends none, which reads as no.
 */
auto: boolean, 
/**
 * Whether its own sandbox runs actions inside the workspace without
 * asking in Ask and Accept edits, asking only before it leaves the
 * sandbox: a launcher says so where such a backend is chosen with one
 * of those modes. A host before protocol 4.5 sends none, which reads as
 * no.
 */
sandboxRunsWorkspaceActions: boolean, 
/**
 * The command a person types, before a conversation's id, to reopen it
 * in the agent's own CLI in its folder, such as `claude --resume`:
 * History's and the restore offer's resume line. None for a backend
 * that cannot resume, or a host before protocol 4.6, and the line then
 * names no command.
 */
resumeCommand: string | null, 
/**
 * Whether it can run on the models of the host's computer
 * (`localModels:status`), which a launch then names
 * [`LOCAL_MODEL_PREFIX`](crate::channels::local_models::LOCAL_MODEL_PREFIX)
 * and the model's id. They are not among `models`. A host before protocol
 * 4.48 sends none, which reads as no.
 */
localModels: boolean, 
/**
 * Whether its own program has a sign-in for a provider of models, which
 * `agents:connectProvider` opens in a plain terminal. Left out where it
 * has none, as by a host before protocol 4.49.
 */
connectsProviders?: boolean, };

/**
 * Something Floti can do or show for a backend's sessions.
 */
export type BackendFeature = "run" | "status" | "agentTools" | "resume" | "history" | "usage" | "config" | "signInCheck";

/**
 * Names an agent backend, such as `claude-code`.
 *
 * Open-ended on purpose: a new backend on the host must not need a new
 * client to decode the sessions it runs.
 */
export type BackendId = string;

/**
 * What one agent CLI keeps in a project, read through its backend's
 * workspace support (`WorkspaceSupport::project_files` and the parts it
 * takes).
 */
export type BackendInventory = { backend: BackendId, 
/**
 * Its project files the folder holds, as its workspace support names
 * them (`.claude/`, `CLAUDE.md`, `.claude/settings.json`), in that
 * order. Never empty.
 */
files: Array<string>, 
/**
 * The skills a session on it is given from the project.
 */
skills: number, 
/**
 * Its commands; null for an agent CLI that takes none from a project.
 */
commands: number | null, 
/**
 * Its subagent definitions; null for an agent CLI that takes none from
 * a project.
 */
agents: number | null, };

/**
 * What the host found out about one backend's executable.
 *
 * Carries no credential. Whether the backend is signed in is decided from a
 * sign-in artefact existing, never from opening one, and the remedy for "no"
 * is a sentence naming the backend's own command.
 */
export type BackendStatus = { 
/**
 * Whether an executable was found and ran.
 */
installed: boolean, 
/**
 * The executable, or null when there is not one.
 */
path: string | null, source: ExecutableSource | null, 
/**
 * The executable's own version output.
 */
version: string | null, 
/**
 * The `x.y.z` parsed out of it, or null when it carried none.
 */
semver: string | null, 
/**
 * Whether that version is inside `testedRange`.
 */
tested: boolean, testedRange: TestedRange, 
/**
 * The backend's config folder, or null for a backend that has none.
 */
configDir: string | null, configDirExists: boolean, 
/**
 * Signed in, not signed in, or Unknown: a backend that cannot be asked
 * without opening a credential store, or that declares no sign-in check.
 */
signedIn: Knowable<boolean>, 
/**
 * Which signal decided `signedIn`, so a client can say why.
 */
signInSignal: string, 
/**
 * What went wrong locating or running the executable, if anything.
 */
error: string | null, };

/**
 * What an agent's record says of a session it runs in the background.
 */
export type BackgroundSession = { 
/**
 * The agent's own id for it, which its attach and stop take.
 */
jobId: string, 
/**
 * Whether a terminal is showing it now.
 */
attached: boolean, };

/**
 * A background session, by the backend whose records list it and its job.
 */
export type BackgroundSessionRequest = { backend: BackendId, jobId: string, };

/**
 * One thing an agent runs in the background. What Floti runs for it, its
 * children and its commands, are sessions of their own and not here. Added
 * in 4.26.
 */
export type BackgroundTask = { 
/**
 * The agent's own id for it, one of a kind within the session.
 */
id: string, kind: BackgroundTaskKind, 
/**
 * What the agent called it, else its command line, on one line of at
 * most 200 characters.
 */
name: string, 
/**
 * Whether `name` is the command line, as the agent called it nothing.
 */
nameIsCommandLine: boolean, 
/**
 * When it was started, in epoch milliseconds.
 */
startedAtMs: number, 
/**
 * The file on the host that what it writes goes to, as the agent's record
 * names it. Absent where the record names none, as a subagent's. Added in
 * 4.34.
 */
output?: string, };

/**
 * What runs in the background. Added in 4.26.
 */
export type BackgroundTaskKind = "command" | "agent";

/**
 * What a session's agent has running in the background. Added in 4.26.
 */
export type BackgroundTasks = { 
/**
 * Those its records say were started and have not ended, oldest first;
 * empty when nothing runs, as once the session has ended. Null when that
 * cannot be told: the records could not be read, or this session's agent
 * does not record it.
 */
tasks: Array<BackgroundTask> | null, };

/**
 * A file in the agents folder that is not an agent.
 */
export type BadAgentFile = { 
/**
 * The agent it would be, by its file's name.
 */
name: string, 
/**
 * The file, such as `reviewer.md`.
 */
file: string, 
/**
 * The file's hash; null when it could not be read.
 */
hash: string | null, 
/**
 * Every problem with it.
 */
problems: Array<AgentProblem>, };

/**
 * A picture in a block: what is known of it without its bytes. Added in
 * 4.19.
 */
export type BlockPicture = { 
/**
 * Its media type, such as `image/png`.
 */
type: string, 
/**
 * Its whole size, where the agent's record tells it.
 */
bytes?: number, 
/**
 * In pixels, where it is known.
 */
width?: number, 
/**
 * In pixels, where it is known.
 */
height?: number, };

/**
 * A project as the last scan left it.
 */
export type CachedProject = { path: string, name: string, kind: ProjectKind, workspacePath: string | null, hasClaudeDir: boolean, inventory: ClaudeInventory, git: GitState | null, 
/**
 * ISO 8601.
 */
lastSeenAt: string, 
/**
 * The workspace manifest's `template:`, for a workspace row; null otherwise.
 */
template: string | null, };

export type CancelQueuedRequest = { hostSessionId: number, messageId: number, };

export type CancelledMessage = { 
/**
 * Whether the text was still waiting, and so will never be typed. False
 * for one already typed, dropped or cancelled, and for an id that is no
 * client's message to this session.
 */
cancelled: boolean, };

export type Capability = "terminal" | "files" | "pluginPages" | "browser" | "desktop" | "compressed" | "early";

/**
 * An archived conversation's row as the client kept it.
 */
export type CarriedConversation = { sessionId: string, 
/**
 * The transcript it was read from, usually gone.
 */
sourceFile: string, state: ArchiveSessionState, firstAt: number | null, lastAt: number | null, messageCount: number, rawBytes: number, storedBytes: number, 
/**
 * ISO 8601.
 */
capturedAt: string, 
/**
 * ISO 8601, or null.
 */
evictedAt: string | null, };

/**
 * One conversation's messages, or part of them.
 */
export type CarriedConversationPart = { 
/**
 * The conversation's row, the same on every part.
 */
conversation: CarriedConversation, 
/**
 * 0 for its first part.
 */
part: number, 
/**
 * In the order they happened. Empty for a dropped conversation.
 */
messages: Array<ArchiveMessage>, 
/**
 * True on the part that ends the conversation.
 */
last: boolean, };

export type CarriedConversations = { parts: Array<CarriedConversationPart>, };

/**
 * What one batch of conversations did.
 */
export type CarriedConversationsMerged = { 
/**
 * Conversations whose last part arrived and whose row was written.
 */
added: number, 
/**
 * Parts skipped because the host already holds their conversation.
 */
kept: number, 
/**
 * Messages written.
 */
messages: number, 
/**
 * Conversations the archive's size limit dropped after the batch, the
 * host's own included.
 */
evicted: number, };

/**
 * A name somebody gave a session in History.
 */
export type CarriedSessionName = { sessionId: string, name: string, 
/**
 * ISO 8601.
 */
renamedAt: string, };

export type CarriedSessionNames = { names: Array<CarriedSessionName>, };

/**
 * One assistant message's token usage.
 */
export type CarriedUsageRow = { 
/**
 * The message's own uuid, from its transcript.
 */
uuid: string, 
/**
 * Epoch ms.
 */
at: number, model: string, input: number, output: number, cacheWrite5m: number, cacheWrite1h: number, cacheRead: number, };

export type CarriedUsageRows = { rows: Array<CarriedUsageRow>, };

/**
 * What one batch did.
 */
export type CarryMerged = { 
/**
 * Rows the host did not have, and now has.
 */
added: number, 
/**
 * Rows the host already had, kept as they were.
 */
kept: number, };

/**
 * Conversations by the id their agent gave them.
 */
export type CarrySessionIds = { sessionIds: Array<string>, };

/**
 * Whether the copy has run to the end on this host.
 */
export type CarryStatus = { 
/**
 * ISO 8601 time it finished, or null while it has not.
 */
finishedAt: string | null, };

/**
 * A file that sessions changed, all their edits together. Added in 4.43.
 */
export type ChangedFile = { 
/**
 * Its whole path, one in an agent's worktree as the project's own file:
 * one of a kind in the list.
 */
path: string, 
/**
 * The path to show: from the project's folder on where it is in it, and
 * from `~` on where it is in the home folder.
 */
name: string, 
/**
 * Where to open it when that is not `path`: in the worktree it was
 * changed in last, while that is there.
 */
file?: string, added: number, removed: number, deleted: boolean, 
/**
 * When it was changed last, in epoch milliseconds.
 */
at: number, 
/**
 * The name of the session below that changed it last. Left out when no
 * session below changed it.
 */
child?: string, };

/**
 * The files a session and the sessions below it changed. Added in 4.43.
 */
export type ChangedFiles = { 
/**
 * Each file once, the latest changed first.
 */
files: Array<ChangedFile>, 
/**
 * Whether every session's record has been looked at: more may come while
 * it is false.
 */
whole: boolean, 
/**
 * How many of the sessions have a record that could not be read, so that
 * what they changed may not be among `files`. Each is tried again.
 */
unread: number, };

/**
 * What became of a [`ChangedFiles`]. Added in 4.43.
 */
export type ChangedFilesEvent = { 
/**
 * The files that are new or say something else now, whole, the latest
 * changed first.
 */
files: Array<ChangedFile>, 
/**
 * The `path` of each file that is not listed any more.
 */
gone: Array<string>, whole: boolean, unread: number, };

/**
 * A typed path checked: the shell as the pickers show it, or a sentence
 * saying why it cannot be one. Exactly one of the two is set.
 */
export type CheckedShell = { shell: DetectedShell | null, problem: string | null, };

/**
 * A child's report to its parent: the words it was sent with, as its card
 * shows them.
 */
export type ChildReport = { 
/**
 * `done`, `stuck` or `note`.
 */
state: string, 
/**
 * The report's text, up to 4000 characters.
 */
text: string, 
/**
 * ISO 8601.
 */
at: string, };

/**
 * What a project holds in either shape a workspace is written in: Claude's
 * (`CLAUDE.md` and `.claude/`) and the shared one (`AGENTS.md` and
 * `.agents/skills`), counted the way a launch composes them, and what each
 * agent CLI the host runs keeps there.
 */
export type ClaudeInventory = { 
/**
 * The skills in `.claude/skills` and `.agents/skills`, a skill folder
 * in both counted once.
 */
skills: number, commands: number, agents: number, hooks: boolean, settings: boolean, claudeMd: boolean, mcp: boolean, 
/**
 * An `AGENTS.md` in the project: the shared shape's instructions file.
 * Absent reads false, as it does from a host before protocol 4.2.
 */
agentsMd?: boolean, 
/**
 * A `.agents/` folder in the project: the shared shape's, beside
 * `.claude/`. Absent reads false, as it does from a host before
 * protocol 4.2.
 */
agentsDir?: boolean, 
/**
 * What each of the host's agent CLIs keeps in the project, in the
 * host's order, one for each that has any of its project files there.
 * `[]` is a folder none of them keeps anything in. Null is a host before
 * protocol 4.11, or a row cached before it, which did not look.
 */
backends?: Array<BackendInventory> | null, };

export type ClientInfo = { 
/**
 * What the client calls itself, such as "Floti desktop 3.0.0".
 */
name: string, kind: ClientKind, 
/**
 * The name of the device it runs on, such as the computer's name, shown
 * in every client's list of attached devices. Absent, the list shows
 * `name`.
 */
deviceName?: string, };

export type ClientKind = "desktop" | "tui" | "phone" | "website" | "other";

/**
 * A text a client queued for a session.
 */
export type ClientMessage = { id: number, text: string, 
/**
 * When it was queued, in epoch milliseconds.
 */
at: number, state: ClientMessageState, 
/**
 * Why it waits, while it is queued; null once it is not.
 */
waitsFor: MessageWait | null, 
/**
 * The `uploadId`s of the pictures that go with it. Left out when it has
 * none. Added in 4.19.
 */
pictures?: Array<string>, 
/**
 * It may not have been submitted, or only in part: a person typed in the
 * session's terminal, a prompt opened, or the session or the host ended,
 * after its typing began and before the host knew it done. Nothing more of
 * it is typed. Only ever true of one that is `dropped`, and left out when
 * it is not. Added in 4.19.
 */
unsure?: boolean, 
/**
 * `session:sendNow` can give it to the agent now: it waits only for the
 * agent's turn to end, and the agent takes a message during one. Left out
 * when it cannot, and by a host before protocol 4.42.
 */
canSendNow?: boolean, };

/**
 * Where a client's message stands.
 */
export type ClientMessageState = "queued" | "sent" | "cancelled" | "dropped";

export type CloseSessionRequest = { id: number, 
/**
 * Skip the "still running" confirmation, because the caller already
 * asked.
 */
force: boolean, };

export type CloseSessionResult = { 
/**
 * False when the session is still running because the user has to agree
 * first: the host asked on `session:confirm`, and the session ends only
 * when a client agrees on `session:confirmed`.
 */
closed: boolean, };

export type ConfigFile = { path: string, 
/**
 * Relative to the scope's base folder, forward-slashed.
 */
relPath: string, kind: ConfigFileKind, 
/**
 * How it is addressed: a skill's folder name, a command's namespace
 * path, or the file name.
 */
name: string, size: number, mtimeMs: Millis, 
/**
 * `description:` from the frontmatter, when there is one.
 */
description: string | null, 
/**
 * A file the console will not offer to edit as text.
 */
binary: boolean, };

/**
 * A file's bytes, with the hash every write is checked against.
 */
export type ConfigFileContent = { path: string, exists: boolean, content: string, 
/**
 * sha256 of the bytes on disk, hex.
 */
hash: string, size: number, mtimeMs: Millis, 
/**
 * The bytes are not text; an editor refuses these.
 */
binary: boolean, };

/**
 * What a file in a config tree is, as the agent resolves it. `agents-md`,
 * a project's `AGENTS.md` (the shared shape's instructions file), is since
 * protocol 4.2. No variant carries a doc of its own: one would make this
 * type's schema a `oneOf` rather than an `enum` gaining a value.
 */
export type ConfigFileKind = "skill" | "command" | "agent" | "workflow" | "hook" | "settings" | "settings-local" | "claude-md" | "mcp" | "rule" | "other" | "agents-md";

/**
 * One config tree.
 */
export type ConfigScope = { kind: ConfigScopeKind, 
/**
 * The folder config resolves from; for `user`, the agent CLI's config
 * folder.
 */
path: string, 
/**
 * The `.claude` folder; for `user`, the agent CLI's config folder.
 */
claudeDir: string, label: string, exists: boolean, 
/**
 * The agent CLI whose config folder a user scope is. Null for a
 * project or workspace scope, a folder every agent CLI reads in its own
 * shape, and from a host before protocol 4.12, whose one user scope is
 * Claude Code's.
 */
backend?: BackendId | null, };

/**
 * Where a config tree sits in the precedence chain.
 */
export type ConfigScopeKind = "user" | "workspace" | "project";

/**
 * A config scope, by its base folder.
 */
export type ConfigScopeRef = { scopePath: string, };

export type ConfigSnapshotMeta = { id: number, scopePath: string, 
/**
 * Relative to `scopePath`, forward-slashed.
 */
filePath: string, contentHash: string, bytes: number, reason: ConfigWriteReason, createdAt: string, };

export type ConfigTree = { scope: ConfigScope, files: Array<ConfigFile>, 
/**
 * Folders that could not be read; the rest of the tree stands.
 */
errors: Array<string>, scannedAt: string, };

/**
 * Why a snapshot was taken. A note's versions are taken for an edit or a
 * restore; the other reasons are those of versions an agent's config files
 * were given by earlier releases, which the store still holds.
 */
export type ConfigWriteReason = "edit" | "create" | "restore" | "mcp" | "approve" | "rename" | "delete";

export type ConnectProviderRequest = { backend: BackendId, 
/**
 * The size of the terminal it runs in.
 */
cols: number, rows: number, };

/**
 * How long each step of a connection took, in the order they come. One it did
 * not come to is left out. Added in 4.51.
 */
export type ConnectionSteps = { 
/**
 * Looking the host's name up.
 */
lookup?: number, 
/**
 * Reaching the computer, over TCP or from anywhere.
 */
tcp?: number, keyExchange?: number, signIn?: number, 
/**
 * The handshake with the host, over SSH with running `floti connect`.
 */
floti?: number, welcome?: number, 
/**
 * From the welcome to the first session list.
 */
list?: number, };

/**
 * A connection, until the session list had come. Added in 4.51.
 */
export type ConnectionTiming = { 
/**
 * Whether the session list came. One that failed was in the last of its
 * steps.
 */
made: boolean, steps: ConnectionSteps, 
/**
 * What came from the host meanwhile.
 */
bytes: number, 
/**
 * Unknown for one that failed before a way there was found.
 */
way: TimingWay, 
/**
 * What the phone was on when it was made, or failed.
 */
network: TimingNetwork, };

/**
 * One frontmatter `key: value`, as a chip.
 */
export type ContentChip = { key: string, value: string, values: Array<string>, };

/**
 * What the source turned out to contain.
 */
export type ContentCounts = { tables: number, taskItems: number, taskItemsChecked: number, codeBlocks: number, highlightedBlocks: number, callouts: number, wikilinks: number, brokenWikilinks: number, tags: number, headings: number, };

/**
 * One entry of a folder listing. Ignored entries are carried, not dropped.
 */
export type ContentDirEntry = { name: string, relPath: string, path: string, directory: boolean, 
/**
 * A symlink or junction: listed, never descended.
 */
link: boolean, 
/**
 * How the file would open; null for a folder.
 */
kind: ContentFileKind | null, ext: string, size: number, mtimeMs: Millis, ignored: boolean, ignoredBy: ContentIgnoreReason | null, };

/**
 * One folder, read on demand.
 */
export type ContentDirListing = { scopePath: string, 
/**
 * Relative to the scope; empty for the scope folder.
 */
relPath: string, entries: Array<ContentDirEntry>, 
/**
 * How many entries are ignored.
 */
ignored: number, 
/**
 * What decided the ignores.
 */
ignoreSource: ContentIgnoreReason, 
/**
 * Set when the folder could not be read at all.
 */
error: string | null, tookMs: Millis, };

export type ContentDocument = { file: ContentFile, content: ConfigFileContent, rendered: RenderedMarkdown | null, 
/**
 * Set when the file could not be rendered; the source still shows.
 */
error: string | null, };

export type ContentFile = { path: string, 
/**
 * Relative to the scope, forward-slashed.
 */
relPath: string, 
/**
 * The `relPath` of the root it was found under.
 */
root: string, rootKind: ContentRootKind, kind: ContentFileKind, 
/**
 * The base name without extension: what a wikilink names.
 */
slug: string, 
/**
 * Lower-cased extension without the dot; empty for none.
 */
ext: string, title: string, size: number, mtimeMs: Millis, 
/**
 * Frontmatter `type`, `date` and `tags`.
 */
noteType: string | null, date: string | null, tags: Array<string>, };

/**
 * How a file opens: rendered, framed, as source, or not at all.
 */
export type ContentFileKind = "markdown" | "html" | "data" | "text" | "source" | "binary";

export type ContentHeading = { depth: number, text: string, slug: string, };

/**
 * Why a listed entry is greyed.
 */
export type ContentIgnoreReason = "gitignore" | "default";

export type ContentRenderRequest = { scopePath: string, path: string, source: string, };

/**
 * Why a folder of content is offered.
 */
export type ContentRootKind = "notes" | "context" | "skills" | "docs" | "root" | "found";

/**
 * A scope whose content can be read.
 */
export type ContentScope = { kind: ConfigScopeKind, path: string, label: string, };

export type ContentSearchHit = { path: string, relPath: string, root: string, title: string, matches: number, 
/**
 * The file's own name or title matched.
 */
nameMatch: boolean, 
/**
 * The first few matching lines.
 */
lines: Array<ContentSearchLine>, };

export type ContentSearchLine = { line: number, 
/**
 * The line, trimmed, with the match inside it.
 */
text: string, 
/**
 * The match's offsets within `text`.
 */
from: number, to: number, };

export type ContentSearchRequest = { scopePath: string, query: string, };

export type ContentSearchResult = { query: string, hits: Array<ContentSearchHit>, filesSearched: number, 
/**
 * The kinds whose text was read; every file is matched on its name.
 */
bodyKinds: Array<ContentFileKind>, filesWithText: number, bytesSearched: number, totalMatches: number, tookMs: Millis, 
/**
 * The corpus was read from disk rather than served warm.
 */
cold: boolean, truncated: boolean, };

/**
 * One link of a note to a file, a `[[wikilink]]` or an ordinary one, and what
 * it points at. Web addresses and headings of the note itself are none.
 */
export type ContentWikilink = { 
/**
 * What it names, without the `#` and the `|` and what is after them, an
 * ordinary link's percent-encoding undone.
 */
target: string, label: string, heading: string | null, 
/**
 * Absolute path, a folder's too for an ordinary link, or null when there
 * is nothing.
 */
resolved: string | null, };

/**
 * How much of its context a conversation takes, as its agent counts it. Added
 * in 4.38.
 */
export type ContextUse = { tokens: number, 
/**
 * The tokens the agent counts them against: the model's window, or the
 * size the agent compacts at. Left out where that is not known: a share
 * is never guessed.
 */
window?: number, };

export type ConversationBeforeRequest = { hostSessionId: number, 
/**
 * The id of the earliest block the client has.
 */
before: string, 
/**
 * The most blocks to answer: 200 at most, whatever is asked.
 */
limit: number, };

/**
 * One piece of a conversation.
 */
export type ConversationBlock = { 
/**
 * Stays the block's own across snapshots, pages and host restarts.
 */
id: string, 
/**
 * When it was recorded, in epoch milliseconds.
 */
at: number, 
/**
 * The pictures in it, in order, which `conversation:picture` answers by
 * their place here. Left out when it has none. Added in 4.19.
 */
pictures?: Array<BlockPicture>, } & ({ "kind": "user", text: string, } | { "kind": "assistant", text: string, } | { "kind": "thinking", text: string, } | { "kind": "tool", name: string, 
/**
 * What it was called on, on one line: a path, a command, a pattern.
 * At most 200 characters, and empty when the call names nothing.
 */
summary: string, state: ToolState, 
/**
 * What it answered, or null while it runs or when it answered
 * nothing to read.
 */
output: ToolOutput | null, 
/**
 * The files it changed, one entry a file, where the agent's record
 * holds the change. Left out when there is none. Added in 4.18.
 */
edits?: Array<FileEdit>, 
/**
 * The agent's whole to-do list as it stands after this call, for a
 * call that wrote it. Left out for any other call. Added in 4.18.
 */
todos?: Array<TodoItem>, 
/**
 * The version of an artifact the call published. Left out for any
 * other call. Added in 4.30.
 */
artifact?: PublishedArtifact, });

/**
 * What changed in a session's conversation.
 */
export type ConversationEvent = { "event": "append", blocks: Array<ConversationBlock>, 
/**
 * The model and context as they are now, whole, where they changed.
 * Added in 4.38.
 */
using?: ModelUse, } | { "event": "update", block: ConversationBlock, } | { "event": "reset", snapshot: ConversationSnapshot, };

/**
 * Earlier blocks of a conversation.
 */
export type ConversationPage = { 
/**
 * The blocks just before the one asked about, oldest first.
 */
blocks: Array<ConversationBlock>, 
/**
 * Whether the conversation holds blocks before the first of these.
 */
hasEarlier: boolean, };

/**
 * Names a piece of one picture of a conversation. Added in 4.19.
 */
export type ConversationPictureRequest = { hostSessionId: number, blockId: string, 
/**
 * The picture's place in the block's `pictures`, from 0.
 */
index: number, 
/**
 * Where in the picture to start.
 */
offset: number, };

/**
 * A session's conversation as a subscription starts with it.
 */
export type ConversationSnapshot = { state: ConversationState, 
/**
 * The agent's id for the conversation, where the session is in one.
 */
conversationId: string | null, 
/**
 * The latest blocks, oldest first: at most 200, or 30 for a phone, and
 * fewer when they would not fit one frame.
 */
blocks: Array<ConversationBlock>, 
/**
 * Whether the conversation holds blocks before the first of these,
 * which `conversation:before` answers.
 */
hasEarlier: boolean, 
/**
 * What the blocks before the first of these came to. Left out when there
 * are none, and by a host before protocol 4.33, which does not say.
 */
before?: EarlierWork, 
/**
 * The model it is on and how full its context is. Left out while nothing
 * is known of either, and by a host before protocol 4.38.
 */
using?: ModelUse, 
/**
 * How long the host took, in milliseconds, from getting the subscription
 * to having this ready, with what it waited for. Only what a subscription
 * starts with has it. Added in 4.51.
 */
tookMs?: number, };

/**
 * Whether a session's conversation could be read.
 */
export type ConversationState = "ready" | "none" | "unknown";

export type CreateTemplateRequest = { name: string, label: string | null, description: string | null, };

export type CreateWorkspaceOutcome = { 
/**
 * The workspace folder, or null when nothing was written.
 */
path: string | null, 
/**
 * Paths written, relative to `path`.
 */
created: Array<string>, 
/**
 * What went wrong, as sentences. With `path` set, a template applied in
 * part: `created` is what landed, and no rollback is claimed.
 */
problems: Array<string>, 
/**
 * The scan roots after the new workspace was added to them.
 */
roots: Array<string>, };

export type CreateWorkspaceRequest = { mode: WorkspaceMode, dir: string, name: string | null, 
/**
 * For `new` only: absent, `starter` or `minimal` (its old id) writes
 * Starter, the built-in template, and anything else names a template.
 */
template: string | null, };

/**
 * An agent's file to remove.
 */
export type DeleteAgentRequest = { name: string, 
/**
 * The hash `agents:read` or `agents:list` gave the file the client
 * means to delete. A missing or stale one is a conflict and deletes
 * nothing.
 */
expectedHash: string | null, };

/**
 * What `desktop_open` asks the window to show, with every path already
 * resolved, made absolute and checked by the host.
 */
export type DesktopOpen = { "view": "file", root: string, path: string, line?: number, changes?: boolean, } | { "view": "folder", root: string, path: string, } | { "view": "project", path: string, } | { "view": "history", search: string, conversation?: string, } | { "view": "settings", section?: string, } | { "view": "artifact", id: string, version: number, } | { "view": "plugin", plugin: string, tab: string, params: PluginParams, title: string, };

/**
 * A shell found on the host's machine.
 */
export type DetectedShell = { 
/**
 * Absolute path to the executable: what is launched and stored.
 */
path: string, 
/**
 * The file name, such as `pwsh.exe`.
 */
name: string, 
/**
 * A human label, such as "PowerShell 7".
 */
label: string, 
/**
 * The arguments the host would launch it with.
 */
args: Array<string>, };

/**
 * A running session a device started.
 */
export type DeviceSession = { 
/**
 * The session's row id.
 */
id: number, 
/**
 * What it is called: its label, or its name when it has none.
 */
name: string, };

/**
 * One run of lines of a [`FileEdit`].
 */
export type DiffHunk = { 
/**
 * The first line's number in the file before the change. Absent where
 * the agent recorded no line numbers.
 */
oldStart?: number, 
/**
 * The first line's number in the file after the change. Absent where
 * the agent recorded no line numbers.
 */
newStart?: number, 
/**
 * Each line led by a space where it stayed, `+` where it was added and
 * `-` where it was removed.
 */
lines: Array<string>, };

export type DisconnectDevice = { 
/**
 * The device's key's fingerprint, as `devices:attached` gives it.
 */
fingerprint: string, };

/**
 * A root that could not be read, and why.
 */
export type DiscoveryError = { path: string, message: string, };

export type DiscoveryResult = { 
/**
 * The roots that were scanned.
 */
roots: Array<string>, workspaces: Array<Workspace>, projects: Array<Project>, errors: Array<DiscoveryError>, 
/**
 * ISO 8601.
 */
scannedAt: string, durationMs: Millis, };

export type DismissNoticeRequest = { 
/**
 * The notice's `id`.
 */
id: string, };

/**
 * What a part of a conversation came to, for a client that has not read it.
 * Added in 4.33.
 */
export type EarlierWork = { 
/**
 * The files its calls changed, in order, without their lines: `hunks` is
 * empty. Changes to one file may be counted together in one entry.
 */
edits: Array<FileEdit>, 
/**
 * The agent's to-do list as it stood after it, empty when it had none.
 */
todos: Array<TodoItem>, };

/**
 * What became of an edited file.
 */
export type EditChange = "added" | "changed" | "deleted" | "moved";

/**
 * A draft, tokenised per line for an editor's underlay.
 */
export type EditorHighlight = { 
/**
 * The inner HTML of each line; empty when `tooLarge`.
 */
lines: Array<string>, language: string, highlighted: boolean, tooLarge: boolean, tookMs: Millis, };

/**
 * One skill, command, agent or workflow as a session would address it.
 */
export type EffectiveEntry = { 
/**
 * What you type: `acme:think`, or `think` unprefixed.
 */
invocation: string, name: string, source: EffectiveSource, 
/**
 * The overlay's namespace, or null when it resolves unprefixed.
 */
namespace: string | null, 
/**
 * The folder it came from.
 */
origin: string, path: string, description: string | null, };

/**
 * An instruction file a session would be given.
 */
export type EffectiveInstruction = { path: string, source: EffectiveSource, bytes: number, origin: string, };

/**
 * An MCP server as configured, and whether a session would load it.
 */
export type EffectiveMcpServer = { name: string, scope: McpScope, 
/**
 * The file that defines it.
 */
file: string, 
/**
 * The server's JSON, pretty-printed.
 */
config: string, transport: string, 
/**
 * Null for scopes where approval does not arise.
 */
approved: boolean | null, approvedBy: string | null, 
/**
 * Set when a higher-precedence scope defines the same name.
 */
shadowedBy: string | null, };

/**
 * An overlay a session would be given, and what it holds.
 */
export type EffectiveOverlay = { 
/**
 * The plugin manifest name, which is the namespace.
 */
name: string, projectPath: string, exists: boolean, skills: number, commands: number, agents: number, workflows: number, };

/**
 * One setting leaf, and which layer's value a session would see.
 */
export type EffectiveSetting = { 
/**
 * The leaf path, such as `env.FOO`.
 */
key: string, 
/**
 * JSON encoding of the winning value.
 */
value: string, winner: SettingsLayerKind, winnerFile: string, 
/**
 * Every layer defining this key, highest precedence first.
 */
candidates: Array<SettingCandidate>, 
/**
 * A lower layer's value is shadowed.
 */
overridden: boolean, };

/**
 * Where a resolved entry came from.
 */
export type EffectiveSource = "user" | "cwd" | "overlay";

export type EffectiveView = { cwd: string, 
/**
 * The profile this was computed for, or null for a plain folder.
 */
profileId: number | null, profileName: string | null, overlays: Array<EffectiveOverlay>, skills: Array<EffectiveEntry>, commands: Array<EffectiveEntry>, agents: Array<EffectiveEntry>, workflows: Array<EffectiveEntry>, sharedNames: Array<SharedName>, settingsLayers: Array<SettingsLayer>, settings: Array<EffectiveSetting>, 
/**
 * Instruction files, in the order they arrive.
 */
instructions: Array<EffectiveInstruction>, mcpServers: Array<EffectiveMcpServer>, warnings: Array<string>, computedAt: string, };

export type EffectiveViewRequest = { 
/**
 * Computed for a saved profile: its root and its overlays.
 */
profileId: number | null, 
/**
 * Or for a plain folder, with the overlays passed alongside.
 */
cwd: string | null, overlays: Array<string>, 
/**
 * The agent CLI whose config the view is read through, as a launch on
 * it would be given. Null reads the first of the host's agent CLIs that
 * has config files, as a host before protocol 4.12 did.
 */
backend?: BackendId | null, };

/**
 * How hard the agent thinks: a word its backend defines, spelled as the
 * agent's own option takes it (Claude Code's `--effort`, Codex's
 * `model_reasoning_effort`). Each backend lists its own words
 * ([`crate::BackendDescriptor::efforts`]); a launch naming one its model
 * lacks is refused.
 */
export type EffortLevel = string;

/**
 * How a session that has exited came to end.
 */
export type EndedBy = "exited" | "parent" | "person" | "floti";

export type EnqueueMessageRequest = { hostSessionId: number, 
/**
 * The session's next turn, as the person wrote it.
 */
text: string, 
/**
 * The pictures that go with it, in order, each by the `uploadId` its
 * bytes were sent under on `session:picture`. Left out when it has none.
 * Added in 4.19.
 */
pictures?: Array<string>, 
/**
 * [`ENQUEUE_ONCE_LEN`] random bytes the client made for this text. A
 * second request with the same ones for the same session queues nothing
 * and answers the first one's `messageId`, so a client that never heard
 * the answer can send it again. Added in 4.21.
 */
once?: Uint8Array, };

/**
 * A queued text, as `session:messages` lists it and `session:cancelQueued`
 * names it.
 */
export type EnqueuedMessage = { messageId: number, };

export type ErrorCode = "unknownChannel" | "notARequest" | "badPayload" | "unavailable" | "failed" | "missingCapability" | "notAnEvent" | "other";

/**
 * A request that failed. The connection stays open.
 */
export type ErrorReply = { 
/**
 * The request it answers.
 */
id: number, 
/**
 * The channel the request named, as it named it.
 */
channel: string, code: ErrorCode, message: string, };

/**
 * One numbered event. A client that sees a number other than the one it
 * expects has missed one, and resubscribes for a fresh snapshot.
 */
export type Event = { subscription: number, seq: number, payload: unknown, };

/**
 * Where a backend's executable came from.
 */
export type ExecutableSource = "setting" | "discovered";

/**
 * How one file stands against the last commit. "No changes" and "could not
 * look" are different answers.
 */
export type FileChangeState = { "kind": "tracked", lines: LineChanges, } | { "kind": "new" } | { "kind": "ignored" } | { "kind": "outside" } | { "kind": "unknown", reason: string, };

/**
 * What a tool call did, or would do, to one file. Added in 4.18.
 */
export type FileEdit = { 
/**
 * The file, as the agent named it.
 */
path: string, change: EditChange, 
/**
 * Where a moved file went.
 */
movedTo?: string, 
/**
 * How many lines the whole change adds, those cut from `hunks` too.
 */
added: number, 
/**
 * How many lines the whole change removes, those cut from `hunks` too.
 */
removed: number, 
/**
 * The changed lines with the lines around them, in the file's order. A
 * block carries at most 32 KB of lines, and so does a prompt.
 */
hunks: Array<DiffHunk>, 
/**
 * Whether the change has more lines than `hunks` hold.
 */
truncated: boolean, };

/**
 * Some of the edits of one file, the latest first. Added in 4.43.
 */
export type FileEditsPage = { edits: Array<RecordedEdit>, 
/**
 * The id to ask for what is `before` this page with. Left out when these
 * are the earliest.
 */
earlier?: string, 
/**
 * How many edits of this page are not in the agents' records any more,
 * and so not in `edits`.
 */
lost: number, };

/**
 * Asks for one file's edits. Added in 4.43.
 */
export type FileEditsRequest = { hostSessionId: number, 
/**
 * The file's whole path, as `session:changes` lists it or in a worktree.
 */
path: string, 
/**
 * The last page's `earlier`. Left out for the latest edits.
 */
before?: string, 
/**
 * The most edits to answer: 50 at most, whatever is asked.
 */
limit: number, };

/**
 * Where a file list came from.
 */
export type FileListSource = "git" | "walk";

export type FileListing = { root: string, 
/**
 * Root-relative, forward-slashed.
 */
files: Array<string>, source: FileListSource, 
/**
 * The walk stopped at its ceiling.
 */
truncated: boolean, error: string | null, };

/**
 * One file, read for the Files view.
 */
export type FileView = { 
/**
 * The folder it was read as part of, which may not be the one asked for:
 * the known folder it is in, or else the folder it stands in.
 */
root: string, path: string, 
/**
 * Relative to `root`, forward-slashed, or the full path of a file in no
 * known folder.
 */
relPath: string, exists: boolean, size: number, mtimeMs: Millis, binary: boolean, 
/**
 * Past the view's ceiling: not read.
 */
tooLarge: boolean, 
/**
 * The text, with line feeds only; how the file ends its lines is `eol`.
 */
content: string, eol: LineEnding | null, changes: FileChangeState, 
/**
 * Set when the file could not be shown at all.
 */
error: string | null, 
/**
 * Set, saying why, when a save of the file would be refused, as in an
 * agent's own config, which the agent's own commands edit.
 */
readOnly?: string, };

/**
 * What changed under a root.
 */
export type FilesChange = { root: string, 
/**
 * Root-relative and forward-slashed, `.git` standing for "the status
 * moved"; null when there were too many to name.
 */
paths: Array<string> | null, };

/**
 * One folder under a root.
 */
export type FilesDirRequest = { root: string, 
/**
 * Relative to the root, forward-slashed; empty for the root itself.
 */
relPath: string, };

/**
 * One file under a root.
 */
export type FilesPathRequest = { root: string, path: string, };

/**
 * A project the Files view shows.
 */
export type FilesRoot = { root: string, };

/**
 * Every changed path under a project.
 *
 * `files` is null when git could not be asked, which is Unknown and never
 * clean, and empty when it answered with nothing changed.
 */
export type FilesStatus = { root: string, 
/**
 * The repository's top level, or null outside one.
 */
repo: string | null, 
/**
 * Root-relative, forward-slashed path to its state.
 */
files: { [key in string]?: GitFileState } | null, error: string | null, };

export type FilesWatchRequest = { roots: Array<string>, };

/**
 * One entry at the top of the folder, and whether it would be copied.
 */
export type FolderEntry = { name: string, directory: boolean, 
/**
 * Files under it that would be copied; `truncated` says the count
 * stopped.
 */
fileCount: number, bytes: number, truncated: boolean, 
/**
 * Ticked when the dialog opens.
 */
included: boolean, 
/**
 * Set when the host will not copy it whatever is ticked, and why.
 */
refused: string | null, 
/**
 * A link. Never followed, never copied.
 */
link: boolean, };

/**
 * Which kind of folder becomes a template. The defaults and the wording
 * differ; nothing else.
 */
export type FolderTemplateKind = "workspace" | "folder";

export type FolderTemplatePreview = { dir: string, kind: FolderTemplateKind, entries: Array<FolderEntry>, 
/**
 * Files and bytes of everything ticked by default.
 */
fileCount: number, totalBytes: number, note: string, problems: Array<string>, };

/**
 * A folder to save as a template, as the client's picker produced it.
 */
export type FolderTemplateRequest = { dir: string, kind: FolderTemplateKind, };

/**
 * How git sees one path, against `HEAD` and the index.
 */
export type GitFileState = "modified" | "added" | "deleted" | "renamed" | "untracked" | "conflicted";

/**
 * A working tree's summary, for a project's chips.
 */
export type GitState = { branch: string | null, 
/**
 * Detached HEAD, mid-rebase, or otherwise not on a named branch.
 */
detached: boolean, 
/**
 * Files with any staged, unstaged or untracked change.
 */
dirty: number, ahead: number, behind: number, 
/**
 * Set when the folder is a repository but git could not answer.
 */
error: string | null, };

export type GroupAddRequest = { name: string, 
/**
 * The sessions in it from the start, by their `thread`, in their order.
 */
sessions: Array<string>, };

export type GroupOrderRequest = { groups: Array<string>, };

export type GroupRenameRequest = { group: string, name: string, };

/**
 * One group, by its id.
 */
export type GroupRequest = { group: string, };

/**
 * The client's first message. Frozen across majors.
 */
export type Hello = { protocol: ProtocolVersion, client: ClientInfo, 
/**
 * Capability names. Names the host does not know are ignored.
 */
capabilities: Array<string>, };

/**
 * One command a session ran as a command child (`floti agent run`). A
 * command has no conversation, so it is never a session of History's.
 */
export type HistoryCommand = { 
/**
 * The command line, as it was run.
 */
command: string, 
/**
 * When it started, epoch ms.
 */
startedAt: number, 
/**
 * True while it still runs.
 */
running: boolean, 
/**
 * How it ended, once it has.
 */
endedBy?: EndedBy, 
/**
 * Its exit code, where it exited by itself with one.
 */
exitCode?: number, };

/**
 * One archived message that matched a search: where it is in the
 * conversation, and the part of it around the match.
 */
export type HistoryMatchLine = { 
/**
 * The message's id in the archived conversation.
 */
uuid: string, 
/**
 * Epoch ms.
 */
at: number, 
/**
 * An excerpt of the message's text, at most 240 characters, around the
 * first place a word of the query starts (its start when none is found),
 * with `…` where it was cut. A message that short is sent whole.
 */
text: string, };

export type HistoryPage = { 
/**
 * Most recently active first.
 */
sessions: Array<HistorySession>, 
/**
 * Conversations the query matched, before `limit`.
 */
total: number, 
/**
 * How long the query took, in ms.
 */
tookMs: number, 
/**
 * For a query naming a `parent`, the commands its sessions ran, oldest
 * first. Absent for any other query.
 */
commands?: Array<HistoryCommand>, };

/**
 * One recorded folder, with how much history it holds.
 */
export type HistoryProject = { project: string, name: string, sessions: number, prompts: number, lastAt: number, resumable: number, exists: boolean, };

/**
 * One prompt a person submitted, as the agent recorded it.
 */
export type HistoryPrompt = { sessionId: string, 
/**
 * Submission order across the whole record. Monotonic, not dense.
 */
seq: number, 
/**
 * The prompt as typed.
 */
text: string, 
/**
 * Epoch ms.
 */
at: number, };

/**
 * Every field may be left out.
 */
export type HistoryQuery = { 
/**
 * Case-insensitive substring. Null or empty means no filter.
 */
search: string | null, 
/**
 * What `search` is matched against. Null means `prompts`.
 */
scope: HistorySearchScope | null, 
/**
 * One recorded folder, compared case-insensitively.
 */
project: string | null, 
/**
 * Drop conversations that could not be resumed.
 */
resumableOnly: boolean | null, limit: number | null, 
/**
 * Only the conversations started by the sessions of this one.
 */
parent?: string, 
/**
 * Leave out the conversations another session started.
 */
topLevel?: boolean, };

/**
 * What a search is over: prompts typed, or every archived message.
 */
export type HistorySearchScope = "prompts" | "messages";

/**
 * A conversation the history index knows about, and whether it can still be
 * resumed.
 */
export type HistorySession = { sessionId: string, 
/**
 * The backend that recorded it, and that a resume runs.
 */
backend: BackendId, 
/**
 * The folder it ran in, exactly as recorded.
 */
project: string, 
/**
 * Last path segment of `project`.
 */
projectName: string, promptCount: number, firstAt: number, lastAt: number, 
/**
 * The opening prompt, verbatim.
 */
firstPrompt: string, 
/**
 * What to call it, derived from its prompts. Never empty.
 */
title: string, 
/**
 * True when `title` is the host's stand-in for a record with no usable
 * prompt.
 */
titleFallback: boolean, 
/**
 * The name given by hand, or null.
 */
label: string | null, 
/**
 * The title the conversation's agent last gave its session
 * (`session_title`), kept on the session's row. What to call it is
 * `label`, then this, then `title`. Absent when no agent titled it, and
 * from a host before protocol 2.2, which reads as none.
 */
agentTitle?: string, 
/**
 * The agent its newest session in Floti was started as (protocol 2.3),
 * which a resume composes again. Absent for none, and from a host before
 * 2.3.
 */
agent?: string, 
/**
 * The permission mode its newest session in Floti ran with (protocol
 * 2.3), which a resume as its agent keeps. Absent for one launched with
 * none, and from a host before 2.3.
 */
permissionMode?: PermissionMode, 
/**
 * The transcript on disk, or null once it has been reaped.
 */
transcriptFile: string | null, transcriptBytes: number | null, 
/**
 * False when the recorded folder is no longer there.
 */
projectExists: boolean, 
/**
 * What the archive holds for it, or null when it never held anything.
 */
archive: ArchiveSessionState | null, 
/**
 * Messages in the archive for it. Zero once the ceiling dropped them.
 */
archivedMessages: number | null, 
/**
 * The first prompt that matched the search, when the query had one.
 * Null for an unfiltered listing.
 */
match: string | null, 
/**
 * The conversation of the session that started its newest session in
 * Floti, for a child. Absent for one nothing started.
 */
parent?: string, 
/**
 * How many conversations its sessions started, ended ones included.
 * Absent for none.
 */
children?: number, 
/**
 * The branch its newest session in Floti ran on, as recorded at launch.
 */
branch?: string, 
/**
 * The profile its newest session in Floti was launched with.
 */
profileId?: number, 
/**
 * The row id of its newest session in Floti (protocol 4.30). Absent once
 * that session is in another conversation, for a conversation Floti ran
 * no session of, and from a host before 4.30.
 */
hostSessionId?: number, 
/**
 * How its newest session in Floti ended, once it has exited.
 */
endedBy?: EndedBy, 
/**
 * That session's exit code, where its program exited with one.
 */
exitCode?: number, 
/**
 * A child's newest report to its parent, read when the query lists a
 * parent's children. Absent for one that never reported.
 */
lastReport?: ChildReport, 
/**
 * For a `messages` search, the first matching messages, oldest first, up
 * to two, each sent as an excerpt around its match rather than whole.
 */
matches?: Array<HistoryMatchLine>, 
/**
 * For a `messages` search, how many of its messages matched.
 */
matchCount?: number, 
/**
 * The last thing its agent said in the archived conversation, tool
 * calls left out, cut to 300 characters. Absent where the archive holds
 * no reply.
 */
lastReply?: string, };

/**
 * Names one conversation by the id its agent gave it.
 */
export type HistorySessionRef = { sessionId: string, };

/**
 * What the history index holds now.
 */
export type HistorySummary = { sessions: number, prompts: number, projects: number, 
/**
 * Conversations that could be resumed right now.
 */
resumable: number, 
/**
 * Newest prompt in the index, epoch ms, or null when it is empty.
 */
latestAt: number | null, 
/**
 * The record being indexed, so a client can say where this came from.
 */
historyFile: string, 
/**
 * Bytes of it consumed so far.
 */
indexedBytes: number, 
/**
 * Set when the record could not be read at all.
 */
error: string | null, };

export type HostQuitRequest = { 
/**
 * Whether the sessions the caller's device started end with the quit.
 */
end: boolean, };

/**
 * Names the session a keyed subscription follows.
 */
export type HostSessionKey = { hostSessionId: number, };

/**
 * The host's settings.
 *
 * One set for every client. What belongs to one client's window (theme,
 * layout, the terminal's look, the browser pane) is that client's own.
 */
export type HostSettings = { 
/**
 * Folders discovery scans. Empty means "not set up yet".
 */
scanRoots: Array<string>, 
/**
 * Projects lifted out of their workspace group into Pinned, by path.
 */
pinnedProjects: Array<string>, 
/**
 * When setup was finished, ISO 8601, or null while it has not been.
 */
firstRunCompletedAt: string | null, 
/**
 * An executable the user chose for a backend, for a machine where it is
 * not where the host looks. A backend absent here is found by the host.
 */
backendPaths: { [key in BackendId]?: string }, 
/**
 * The program plain terminals open with, or null to detect one.
 */
terminalShell: string | null, 
/**
 * How many bytes of the database the transcript archive may hold.
 */
transcriptArchiveMaxBytes: number, 
/**
 * Whether the host serves its browser tools to the sessions it hosts.
 */
browserMcp: boolean, 
/**
 * Whether those tools are confined to the browser's own machine. No
 * host reads it: it limits a desktop's own browser pane, which keeps it
 * per device and enforces it on every navigation. Kept here for clients
 * that still send it.
 */
browserMcpLocalOnly: boolean, 
/**
 * Whether the host tells a session what other sessions are doing.
 */
sessionMcp: boolean, 
/**
 * Whether the host serves floti-desktop, which opens Floti's views in an
 * attached window, to the sessions it hosts. A host before protocol 4.3
 * sends none, which reads as on.
 */
desktopMcp: boolean, 
/**
 * Whether the host serves floti-artifacts, which keeps the pages agents
 * make, to the sessions it hosts, with the skill for it. A host before
 * protocol 4.30 sends none, which reads as on.
 */
artifacts: boolean, 
/**
 * Reopen the sessions a crash took without asking first.
 */
restoreWithoutAsking: boolean, 
/**
 * Whether the sessions the host starts can start, list and stop
 * sessions of their own. A profile can turn it off for its own sessions.
 * A host before protocol 2.1 sends none, which reads as on.
 */
sessionAgents: boolean, 
/**
 * How many children one session may have running at once.
 */
agentChildrenPerParent: number, 
/**
 * How many agent-started sessions may run on the host at once.
 */
agentSessionsPerHost: number, 
/**
 * How many generations of sessions a session may start below it.
 */
agentDepth: number, 
/**
 * How many children one session may start in its life.
 */
agentStartsPerParent: number, 
/**
 * How many command children one session may have running at once,
 * counted apart from every agent limit above.
 */
agentCommandsPerParent: number, 
/**
 * Whether the host looks for a newer floti by itself, at most once a
 * day, and installs one it finds. A host from before it sends none,
 * which reads as on.
 */
updateCheck: boolean, 
/**
 * The agent CLI a launch that names no backend starts on, where neither
 * an agent nor a profile names one and this host has it installed; one
 * it does not have falls back to the first it does. A host before
 * protocol 4.8 sends none, which reads as the backend such a host
 * started a launch naming none on: its first.
 */
defaultBackend: BackendId, 
/**
 * Whether the host can be reached from anywhere, through a relay
 * (`route:state`). A host before protocol 4.20 sends none, which reads
 * as off.
 */
reachAnywhere: boolean, 
/**
 * The port of the computer's own SSH server, which is where that route
 * ends.
 */
reachSshPort: number, 
/**
 * The URL of a relay of the user's own to be reached through, or empty
 * for the public ones.
 */
reachRelay: string, 
/**
 * The https URL of the relay that hands messages to phones' push
 * services. Nothing is sent to it while no phone is registered
 * (`push:register`). A host before protocol 4.21 sends none.
 */
pushRelay: string, 
/**
 * What the user's phones are told of a session nobody chose a level for
 * (`session:setNotify`). A host before protocol 4.21 sends none.
 */
notifyDefault: NotifyLevel, 
/**
 * Whether the user's phones are told of sessions also while Floti was
 * last used on a computer (`client:used`). A host before protocol 4.21
 * sends none.
 */
notifyFromComputer: boolean, 
/**
 * Whether the web pages sessions serve get an address on the user's
 * tailnet (`shares:state`). A host before protocol 4.27 sends none, which
 * reads as off.
 */
sharePages: boolean, 
/**
 * Whether the host writes down what is said to it (`speech:*`). Turning
 * it on downloads the speech model. A host before protocol 4.45 sends
 * none, which reads as off.
 */
speech: boolean, 
/**
 * For a host whose `speech:status` has a cleanup; another keeps it and
 * does nothing with it. A host before protocol 4.46 sends none, which
 * reads as off.
 */
speechCleanup: boolean, 
/**
 * Words voice typing writes the user's way. A host before protocol 4.45
 * sends none.
 */
speechWords: Array<SpeechWord>, 
/**
 * Folders local models are looked for in beside the programs' own
 * (`localModels:*`). A host before protocol 4.48 sends none of the
 * `localModel` settings.
 */
localModelFolders: Array<string>, 
/**
 * The graphics card local models run on: `automatic`, `none` for the
 * processor alone, or a card's id in `localModels:status`.
 */
localModelCard: string, 
/**
 * The most of the computer's memory local models may take, in bytes, or
 * null for automatic.
 */
localModelMemoryLimit: number | null, 
/**
 * The folder llama.cpp is downloaded to, or null for one in Floti's own
 * data.
 */
localModelProgramFolder: string | null, 
/**
 * A llama.cpp server the user already has, used before one on the `PATH`
 * and a downloaded one, or null. Written as the program or a folder it is
 * in, and kept as the program. A host before protocol 4.49 sends none.
 */
localModelProgram: string | null, 
/**
 * The `http(s)` addresses of model servers the user added, on the host's
 * computer or another. A host before protocol 4.50 sends none.
 */
localModelServers: Array<string>, 
/**
 * A preset file for llama.cpp's router (`--models-preset`) that local
 * models take their options from, or null for the one the host's
 * environment names. A host before protocol 4.50 sends none.
 */
localModelPreset: string | null, };

/**
 * A change to some settings. A field left out is unchanged; a nullable
 * field sent as null is cleared.
 */
export type HostSettingsPatch = { scanRoots?: Array<string>, pinnedProjects?: Array<string>, firstRunCompletedAt?: string | null, 
/**
 * Replaces the whole map.
 */
backendPaths?: { [key in BackendId]?: string }, terminalShell?: string | null, transcriptArchiveMaxBytes?: number, browserMcp?: boolean, browserMcpLocalOnly?: boolean, sessionMcp?: boolean, desktopMcp?: boolean, artifacts?: boolean, restoreWithoutAsking?: boolean, sessionAgents?: boolean, agentChildrenPerParent?: number, agentSessionsPerHost?: number, agentDepth?: number, agentStartsPerParent?: number, agentCommandsPerParent?: number, updateCheck?: boolean, defaultBackend?: BackendId, reachAnywhere?: boolean, reachSshPort?: number, reachRelay?: string, pushRelay?: string, notifyDefault?: NotifyLevel, notifyFromComputer?: boolean, sharePages?: boolean, speech?: boolean, speechCleanup?: boolean, speechWords?: Array<SpeechWord>, localModelFolders?: Array<string>, localModelCard?: string, localModelMemoryLimit?: number | null, localModelProgramFolder?: string | null, localModelProgram?: string | null, localModelServers?: Array<string>, localModelPreset?: string | null, };

/**
 * Why the host is being stopped, which decides what its sessions become.
 */
export type HostStopReason = "stop" | "update" | "restart" | "relaunch";

export type HostStopRequest = { reason: HostStopReason, };

export type ImportIntoTemplateRequest = { template: string, 
/**
 * The config scope the entries are in.
 */
scopePath: string, 
/**
 * Paths as `config:tree` reports them for that scope.
 */
paths: Array<string>, };

export type ImportProfileResult = { 
/**
 * The profile added, or null when the document was not one.
 */
profile: Profile | null, 
/**
 * Why the document was not a profile, or null.
 */
error: string | null, 
/**
 * The name it was given because its own was taken, or null.
 */
renamedTo: string | null, };

export type InterruptedSession = { 
/**
 * Whether the key was pressed. False when there was nothing to stop: the
 * session was not in a turn, or a prompt was open.
 */
interrupted: boolean, };

/**
 * One artifact, by its newest version.
 */
export type KeptArtifact = { 
/**
 * The same for every version.
 */
id: string, title: string, 
/**
 * One line saying what it is, or empty.
 */
summary: string, kind: KeptArtifactKind, 
/**
 * The newest version's number. The first is 1.
 */
version: number, 
/**
 * The row id of the session that made the newest version, whose record
 * may be gone. Null when no session did.
 */
session: number | null, 
/**
 * The lasting id of that session (`SessionRecord.thread`), so the one that
 * goes on with its work has the artifact too. Absent when no session made
 * it, when its record is gone, and from a host before protocol 4.31.
 */
thread?: string, 
/**
 * What that session was called when it did, or null.
 */
sessionTitle: string | null, 
/**
 * The backend that session runs on.
 */
backend: BackendId, 
/**
 * When the first version was made, in ISO 8601.
 */
createdAt: string, 
/**
 * When the newest version was made, in ISO 8601.
 */
updatedAt: string, 
/**
 * Whether the newest version has a picture (`artifacts:picture`).
 */
picture: boolean, };

/**
 * What an artifact's version was written as.
 */
export type KeptArtifactKind = "html" | "markdown";

export type KeptArtifacts = { 
/**
 * The one changed last first.
 */
artifacts: Array<KeptArtifact>, };

export type KeptGroup = { 
/**
 * Its own for as long as it exists, and never another's.
 */
id: string, name: string, 
/**
 * In ISO 8601.
 */
createdAt: string, };

export type KeptGroups = { 
/**
 * In the person's order.
 */
groups: Array<KeptGroup>, };

/**
 * One panel. An owner has one of each thing at most.
 */
export type KeptPanel = { 
/**
 * Never used again for another panel.
 */
id: number, shows: PanelShows, 
/**
 * The session it was opened by or for, by its `thread`, or null for none.
 */
maker: string | null, 
/**
 * Whether it was kept, on any device. One that was not gives its place to
 * the next its maker opens.
 */
kept: boolean, 
/**
 * When it was added, in ISO 8601.
 */
openedAt: string, 
/**
 * The session a panel of kind `session` shows, as its newest row says,
 * for a client that does not list it because it ended. Null for every
 * other kind, and when the host has no row of it.
 */
session: PanelSession | null, };

export type KeptPanels = { 
/**
 * One for each group and each session that runs, those with no panels
 * too.
 */
owners: Array<OwnerPanels>, };

/**
 * A value Floti either has or could not get.
 *
 * "Could not look" and "nothing there" are never merged: `Known([])` is an
 * answer, `Unknown` is the absence of one.
 */
export type Knowable<T> = { "state": "known", "value": T } | { "state": "unknown" };

/**
 * The model and effort a launcher chose for a session, each null for the
 * backend's own default.
 */
export type LaunchChoices = { model: string | null, effort: EffortLevel | null, };

/**
 * Launching a profile: the profile supplies the folder, the overlays and
 * every flag, so the client sends an id and a grid and nothing else.
 */
export type LaunchProfileRequest = { profileId: number, cols: number, rows: number, };

/**
 * A session from the new-session launcher. The profile goes as an id and a
 * conversation to reopen as its id; the host reads both back.
 */
export type LaunchSessionRequest = { 
/**
 * The folder the session runs in. Unused when `resume` is set.
 */
cwd: string, projectPath: string | null, 
/**
 * Basis for the session's name; the folder's name when absent.
 */
name: string | null, 
/**
 * The saved profile whose composition the session is given, or null.
 */
profileId: number | null, 
/**
 * Null passes no permission flag, whatever the profile says.
 */
permissionMode: PermissionMode | null, 
/**
 * A conversation in the history index to reopen, or null for a new one.
 */
resume: string | null, 
/**
 * The agent backend to run, or null for the host's default. A resumed
 * conversation runs on the backend that recorded it.
 */
backend: BackendId | null, 
/**
 * The agent to start it as (protocol 2.3), by name, or null for none.
 * The host composes it as it composes a child's: its body after the
 * project's instructions, its tool rules, its worktree and whether it
 * may start agents; nothing of it is typed. A resume composes it again
 * from its file as it is then. An agent that is gone or cannot be loaded
 * is refused, naming it, and nothing starts.
 */
agent?: string, 
/**
 * The model and effort the launcher chose (protocol 2.3). Present, they
 * replace what the profile and the agent give, each null passing no
 * flag, as `permissionMode` does. Absent, the profile's and the agent's
 * apply, as they did for a client before 2.3.
 */
chosen?: LaunchChoices, cols: number, rows: number, };

/**
 * What a session was launched with, as its launch composed it.
 */
export type LaunchedAs = { 
/**
 * The agent file it was composed from, as the host spells its path;
 * null for no agent, the default the host makes from its backends, and
 * an agent a host serves with no agents folder.
 */
agentFile: string | null, 
/**
 * The model it runs with, or null for the backend's own.
 */
model: string | null, 
/**
 * The effort it runs with, or null for the backend's own.
 */
effort: EffortLevel | null, 
/**
 * The tools its agent lets it use without asking.
 */
allowedTools: Array<string>, 
/**
 * The tools its agent never lets it use.
 */
disallowedTools: Array<string>, 
/**
 * The agent tool families its launch was given, such as `floti-agents`.
 */
tools: Array<string>, 
/**
 * Whether it works in an agent worktree Floti made for it.
 */
worktree: boolean, };

/**
 * What a profile launch composed, for the pane to report before the terminal
 * paints.
 */
export type LaunchedProfile = { session: SessionRecord, profile: Profile, 
/**
 * Plugin namespaces the session was given.
 */
overlays: Array<string>, 
/**
 * Whether composed project instructions were passed.
 */
composedInstructions: boolean, 
/**
 * Problems that did not stop the launch.
 */
warnings: Array<string>, };

/**
 * What a launch composed, for anything worth saying before the terminal
 * paints.
 */
export type LaunchedSession = { session: SessionRecord, 
/**
 * Plugin namespaces the session was given, such as `["dev", "api"]`.
 */
overlays: Array<string>, 
/**
 * Whether composed project instructions were passed.
 */
composedInstructions: boolean, 
/**
 * Problems that did not stop the launch.
 */
warnings: Array<string>, 
/**
 * Parts of the workspace the session's backend has no equivalent for, and
 * so did not get, such as commands for an agent without slash commands.
 */
notTaken: Array<WorkspacePart>, };

/**
 * The lines of a file that differ from the last commit, numbered in the file
 * as it is now. Ranges are inclusive and 1-based.
 */
export type LineChanges = { changed: Array<[number, number]>, 
/**
 * Lines with something removed directly below them; 0 is above the
 * first line.
 */
removedAfter: Array<number>, changedCount: number, removedCount: number, };

/**
 * How a file ends its lines.
 */
export type LineEnding = "LF" | "CRLF" | "mixed";

/**
 * One live agent session on the machine, whoever started it. Listing is
 * machine-wide; anything richer hangs off `hostSessionId`.
 */
export type LiveSession = { 
/**
 * The host's session row id, or null for a session the host does not
 * run.
 */
hostSessionId: number | null, 
/**
 * The backend whose records list it.
 */
backend: BackendId, 
/**
 * The pid it registered under, or the terminal's pid for a hosted
 * session with no record yet.
 */
pid: number, 
/**
 * Whether the backend's record for it was found.
 */
registered: boolean, cwd: string | null, name: string | null, 
/**
 * From the backend's record, or else the program's OSC 7501 reports.
 */
activity: SessionActivity | null, waitingFor: string | null, 
/**
 * The program's own message for an `error`, at most 200 characters.
 * Null otherwise.
 */
message: string | null, 
/**
 * When the status was last published, epoch ms: for a report, when its
 * state last changed.
 */
statusSinceMs: number | null, 
/**
 * The agent version that wrote the record.
 */
version: string | null, 
/**
 * How the agent was run, in its own words, such as `cli`.
 */
entrypoint: string | null, startedAtMs: number | null, conversationId: string | null, 
/**
 * A session its agent runs in the background, with no terminal of its
 * own (Claude Code's `claude --bg`); absent for any other, and from a
 * host before 4.9.
 */
background?: BackgroundSession, 
/**
 * What it is, with `backend`, among the sessions listed: the key its
 * backend gives its record, such as Claude Code's pid or Codex's thread
 * id, or the terminal's pid for a hosted session with no record. Absent
 * from a host before 4.13, whose sessions are told apart by `pid`.
 */
key?: string, 
/**
 * True when `pid` is a process its agent shares between sessions, such
 * as Codex's app-server daemon, which holds every Codex thread: not this
 * session's own, so it has no tree of its own. Absent otherwise.
 */
sharedProcess?: boolean, 
/**
 * True when its agent records its folder only once the session has a
 * first message, and it has none yet: `cwd` is null until then. Absent
 * otherwise.
 */
detailsPending?: boolean, };

export type LocalModel = { 
/**
 * The same after a restart. A launch names the model
 * [`LOCAL_MODEL_PREFIX`] and this.
 */
id: string, 
/**
 * What to show. Models that would read the same have their quantization
 * in it.
 */
name: string, quantization: string | null, 
/**
 * All its files together. 0 where a server of the user's has it and does
 * not say.
 */
bytes: number, fit: LocalModelFit, standing: LocalModelStanding, 
/**
 * How far a load is, 0 to 100, where that is known.
 */
progress?: number, 
/**
 * Why it could not be loaded the last time, as a sentence, until it is
 * loaded or its options change.
 */
problem?: string, 
/**
 * The longest context it was trained for, in tokens. Null where its file
 * does not say.
 */
contextMax: number | null, 
/**
 * What the user set for it. Null while all of it is automatic.
 */
options: LocalModelOptions | null, 
/**
 * What the user's preset file sets for it, which `options` go before.
 * Absent where it sets nothing. Added in 4.50.
 */
preset?: LocalModelOptions, 
/**
 * The name of the user's server that runs it. Absent for one Floti runs.
 * Its `fit` is `unknown`, as that is not the host's to say. Added in 4.50.
 */
server?: string, };

export type LocalModelCard = { 
/**
 * What the setting `localModelCard` names it by. The same after a
 * restart.
 */
id: string, name: string, 
/**
 * Its memory. Null where it is not known.
 */
bytes: number | null, };

/**
 * The computer as it was found, with what the settings choose of it.
 */
export type LocalModelComputer = { cards: Array<LocalModelCard>, 
/**
 * Whether the cards could be looked for. Where not, `cards` is empty and
 * says nothing.
 */
cardKnown: boolean, 
/**
 * The id of the card in use, chosen by the user or by itself. Null for
 * the processor alone.
 */
card: string | null, 
/**
 * All the memory there is, in bytes. Null where the OS would not say.
 */
memory: number | null, 
/**
 * The most of it models may take, as set. Null is automatic.
 */
memoryLimit: number | null, };

/**
 * Where a model would run, by its size and what is chosen of the computer:
 * an estimate.
 */
export type LocalModelFit = "card" | "partly" | "tooBig" | "unknown";

/**
 * A folder models are looked for in.
 */
export type LocalModelFolder = { path: string, 
/**
 * The program whose folder it is, or the folder's own name.
 */
name: string, 
/**
 * The user added it (`localModelFolders`).
 */
own: boolean, 
/**
 * How many models were found in it.
 */
models: number, 
/**
 * Whether it could be read. A folder the user added that is not there
 * could not.
 */
readable: boolean, };

/**
 * How a model is run. Each is null for automatic.
 */
export type LocalModelOptions = { 
/**
 * In tokens.
 */
contextSize: number | null, 
/**
 * The most of the card's memory it may take, in bytes.
 */
cardLimit: number | null, 
/**
 * The most of the computer's memory it may take, in bytes, instead of the
 * limit for all models.
 */
memoryLimit: number | null, 
/**
 * How long it stays loaded once no open session uses it. 0 is not at all.
 * Automatic is [`KEEP_LOADED_MINUTES`].
 */
keepLoadedMinutes: number | null, 
/**
 * Further options of llama.cpp's server, word for word as its command
 * line takes them.
 */
extra: Array<string> | null, };

/**
 * The user's own preset file for llama.cpp's router. It is only read.
 */
export type LocalModelPreset = { 
/**
 * Null where there is none.
 */
path: string | null, 
/**
 * The user chose it (`localModelPreset`). Otherwise the host's environment
 * names it.
 */
own: boolean, 
/**
 * Why it is not used, as a sentence.
 */
problem: string | null, };

/**
 * The llama.cpp that runs the models.
 */
export type LocalModelProgram = { standing: LocalModelProgramStanding, 
/**
 * It is the user's own, located by them or found on their `PATH`:
 * nothing is downloaded or removed.
 */
own: boolean, 
/**
 * It is the one the setting `localModelProgram` names. Added in 4.49.
 */
located: boolean, 
/**
 * The one that setting names is not there any more, or no longer does, so
 * another is used where there is one. Added in 4.49.
 */
lost: boolean, 
/**
 * The bytes its download takes, all told. 0 where there is none.
 */
bytes: number, 
/**
 * How many of them are on the host's disk.
 */
here: number, 
/**
 * The folder the download is in or would go to; for the user's own, the
 * one the program is in.
 */
folder: string, 
/**
 * The version there is, or that would be downloaded. Null where it is not
 * known.
 */
version: string | null, };

export type LocalModelProgramStanding = { "kind": "missing" } | { "kind": "downloading" } | { "kind": "ready" } | { "kind": "failed", why: string, } | { "kind": "unavailable" };

/**
 * Names a model.
 */
export type LocalModelRequest = { id: string, };

/**
 * A server of the user's that runs models: Ollama, LM Studio, llama.cpp or any
 * other that speaks OpenAI's chat completions.
 */
export type LocalModelServer = { 
/**
 * The program's name, or the host and port where it does not tell which
 * it is.
 */
name: string, 
/**
 * As the user wrote it, for one they added.
 */
address: string, 
/**
 * The user added it (`localModelServers`). The others were found at the
 * usual ports of the host's computer.
 */
own: boolean, 
/**
 * How many of its models can be used.
 */
models: number, standing: LocalModelServerStanding, };

/**
 * What a server said when the host last asked it.
 */
export type LocalModelServerStanding = "looking" | "answers" | "silent" | "wantsKey";

export type LocalModelSetOptionsRequest = { id: string, 
/**
 * All of them, in place of those there were. Null makes all automatic.
 */
options: LocalModelOptions | null, };

export type LocalModelStanding = "unloaded" | "loading" | "loaded";

export type LocalModelsState = { program: LocalModelProgram, computer: LocalModelComputer, 
/**
 * By name.
 */
models: Array<LocalModel>, 
/**
 * Those that are there, and every one the user added.
 */
folders: Array<LocalModelFolder>, 
/**
 * The model servers that answered when the host last looked, and every one
 * the user added. Added in 4.50.
 */
servers: Array<LocalModelServer>, 
/**
 * The preset file the models take options from. Null from a host before
 * 4.50, which takes none.
 */
preset: LocalModelPreset | null, 
/**
 * The look stopped at its limit of files, so there may be more models.
 */
partial: boolean, 
/**
 * The host is looking now. Before its first look is done `models` and
 * `folders` are empty because nothing is known yet.
 */
looking: boolean, };

/**
 * An executable for a backend, as the client's file picker produced it.
 */
export type LocateBackendRequest = { backend: BackendId, path: string, };

export type McpScope = "local" | "user" | "project";

export type Message = { "type": "hello" } & Hello | { "type": "welcome" } & Welcome | { "type": "refused" } & Refused | { "type": "request" } & Request | { "type": "response" } & Response | { "type": "error" } & ErrorReply | { "type": "subscribe" } & Subscribe | { "type": "unsubscribe" } & Unsubscribe | { "type": "subscriptionError" } & SubscriptionError | { "type": "snapshot" } & Snapshot | { "type": "event" } & Event | { "type": "streamOpen" } & StreamOpen | { "type": "streamData" } & StreamData | { "type": "streamCredit" } & StreamCredit | { "type": "streamClose" } & StreamClose | { "type": "restartAsk" } & RestartAsk | { "type": "restart" } & Restart | { "type": "restartState" } & RestartState | { "type": "terminalState" } & TerminalState | { "type": "terminalHistory" } & TerminalHistory;

/**
 * Why a queued message waits.
 */
export type MessageWait = "personTyped" | "prompt" | "notStarted" | "working";

/**
 * Milliseconds, as a number that may have a fraction: a file's modification
 * time, or how long something took.
 *
 * Decodes from a CBOR float or integer, because a JavaScript client encodes
 * a whole number as an integer.
 */
export type Millis = number;

/**
 * The model a conversation is on and what it holds of its context, as the
 * agent last recorded them. What is not known is left out. Added in 4.38.
 */
export type ModelUse = { 
/**
 * The model by the id the agent records.
 */
model?: string, context?: ContextUse, };

/**
 * A launch a launcher is about to make, as far as what it composes in.
 */
export type NotTakenRequest = { 
/**
 * The backend it would run on.
 */
backend: BackendId, 
/**
 * The saved profile whose overlays it would compose in, or null for none.
 */
profileId: number | null, };

/**
 * What an error notice is about. Each one goes when its cause does, as well
 * as on a dismissal or when the parent ends.
 */
export type NoticeCause = "ended" | "launch" | "report";

/**
 * What a notice is about.
 */
export type NoticeKind = "needs-you" | "limit" | "error";

/**
 * The limit that refused a start.
 */
export type NoticeLimit = "children" | "sessions" | "depth" | "starts";

/**
 * How much of a session the user's phones are told. Added in 4.21.
 */
export type NotifyLevel = "every" | "needsMe" | "off";

/**
 * A background session to show as a new session, with the grid of the
 * panel it lands in.
 */
export type OpenBackgroundRequest = { backend: BackendId, jobId: string, cols: number, rows: number, };

/**
 * A session's chat, from the user's tap on it until it was drawn or they left
 * it. Every time is from the tap. A step it did not come to, or did not need, is
 * left out. Added in 4.51.
 */
export type OpeningTiming = { 
/**
 * Whether the phone held a connection at the tap. It may have been a dead
 * one that nothing had told of yet.
 */
connected: boolean, 
/**
 * Whether the phone had the chat already, from before.
 */
had: boolean, 
/**
 * Until the host was asked for it: it waits for a connection, and for its
 * turn on it. 0 for one that was asked for before the tap. Where a
 * connection ended before it came, this is of the last that it was asked
 * for on.
 */
askedMs?: number, 
/**
 * Until the first bytes of the message that carries it came. This, `wholeMs`
 * and `bytes` are left out too where the phone's core does not know them.
 */
firstMs?: number, 
/**
 * Until all of that message had come.
 */
wholeMs?: number, 
/**
 * Until its rows were on the screen, or what stands there for a chat with
 * none.
 */
drawnMs?: number, 
/**
 * Until the user left it, where it was not drawn by then.
 */
leftMs?: number, 
/**
 * How long the host took, by its own clock: what came as
 * [`ConversationSnapshot::took_ms`](super::sessions::ConversationSnapshot::took_ms).
 */
hostMs?: number, 
/**
 * The size of the message that carries it as it came, which is compressed on
 * most connections, without the little that encryption adds.
 */
bytes?: number, 
/**
 * As it was when the chat came, or when this ended where it did not.
 */
way: TimingWay, 
/**
 * What the phone was on at the tap.
 */
network: TimingNetwork, };

/**
 * The panels of one session or group.
 */
export type OwnerPanels = { owner: PanelOwner, 
/**
 * In their order.
 */
panels: Array<KeptPanel>, };

export type PanelAddRequest = { owner: PanelOwner, shows: PanelShows, 
/**
 * The session it is opened by or for, by its `thread`.
 */
maker?: string, 
/**
 * Whether it is kept from the start.
 */
kept: boolean, 
/**
 * The panel whose place it takes, by its id: that one goes in the same
 * change. One that was kept meanwhile, or is not this owner's, stays, and
 * this one is added last.
 */
replaces?: number, };

export type PanelOrderRequest = { owner: PanelOwner, panels: number[], };

/**
 * The session or group a panel belongs to.
 */
export type PanelOwner = { "kind": "session", session: string, } | { "kind": "group", group: string, };

/**
 * One panel, by its id.
 */
export type PanelRequest = { panel: number, };

/**
 * A session a panel shows, to draw and to resume.
 */
export type PanelSession = { 
/**
 * Its newest row's id: the session itself while it runs.
 */
id: number, 
/**
 * What it was called on screen when this list was made: its label, else
 * its name.
 */
name: string, 
/**
 * The conversation it was in last, which a resume reopens.
 */
conversationId: string | null, backend: BackendId, };

/**
 * What a panel shows.
 */
export type PanelShows = { "kind": "file", path: string, } | { "kind": "page", address: string, } | { "kind": "terminal", id: number, startedAtMs: number, } | { "kind": "session", session: string, };

/**
 * How a session asks before it acts. The values are the ones the launcher
 * offers; each backend maps them to its own flags.
 */
export type PermissionMode = "acceptEdits" | "auto" | "bypassPermissions" | "manual" | "dontAsk" | "plan";

/**
 * One of Pi's files.
 */
export type PiFile = { path: string, 
/**
 * Why Pi ignores it, or null where it does not. Nothing is written to it
 * meanwhile, and what it holds is not listed.
 */
problem: PiFileProblem | null, };

export type PiFileProblem = { 
/**
 * The line it is on, from 1, or null for the whole file.
 */
line: number | null, 
/**
 * What is wrong, as a sentence. It quotes nothing of the file but names.
 */
message: string, };

/**
 * A server's key, as far as anybody is told it.
 */
export type PiKey = { "kind": "none" } | { "kind": "variable", name: string, } | { "kind": "command" } | { "kind": "set" };

/**
 * Options of Pi's own for one launch, kept in a profile or a role (protocol
 * 4.40). They go with the launch alone and change none of Pi's settings;
 * another backend's launch takes none of them.
 */
export type PiOptions = { 
/**
 * Extensions and packages loaded beside the user's own, each as Pi's
 * `-e` takes it: a path on the host, or an `npm:` or `git:` spec.
 */
extensions: Array<string>, 
/**
 * Tools turned on (`+name`) or off (`-name`), as Pi's `--tools` takes
 * them; any other tool stays as Pi has it. A name without a sign is
 * refused: Pi reads a plain list as the only tools there are.
 */
tools: Array<string>, 
/**
 * The models Pi cycles through, in order, as its `--models` takes them:
 * a model's id or a pattern. Empty leaves them to Pi's own settings.
 */
models: Array<string>, };

/**
 * What a form for a server starts from.
 */
export type PiPreset = { id: string, name: string, 
/**
 * Where it listens unless it was told otherwise; empty for none.
 */
baseUrl: string, api: string, developerRole: boolean, reasoningEffort: boolean, };

export type PiProbeRequest = { 
/**
 * The server being changed, whose key is used where `key` is null and
 * the address is still on its host; null for a new one.
 */
id: string | null, baseUrl: string, api: string, 
/**
 * As in [`PiServerDraft`].
 */
key: string | null, };

/**
 * What a server answered.
 */
export type PiProbed = { 
/**
 * The address as Pi takes it.
 */
baseUrl: string, 
/**
 * Its models, each with the context window where the server says it.
 */
models: Array<PiServerModel>, };

/**
 * A provider Pi knows by itself.
 */
export type PiProvider = { id: string, name: string, 
/**
 * Whether it is signed in, by an account or a key; null where Pi could
 * not say.
 */
signedIn: boolean | null, 
/**
 * Whether a list shows it before the rest.
 */
common: boolean, };

export type PiRan = { 
/**
 * The plain terminal it runs in, or null where it has ended.
 */
terminal: PiTerminal | null, 
/**
 * What `piSetup:undo` takes, or null where it cannot be undone.
 */
undo: number | null, };

/**
 * One of Pi's own commands.
 */
export type PiRun = { "command": "signIn", provider: string, } | { "command": "install", source: string, } | { "command": "remove", source: string, } | { "command": "updatePackages" } | { "command": "refreshModels" };

export type PiRunRequest = { run: PiRun, 
/**
 * The size of the terminal it may run in.
 */
cols: number, rows: number, };

/**
 * A server of the user's own in `models.json`.
 */
export type PiServer = { 
/**
 * Its key in the file, which its models' names begin with.
 */
id: string, name: string, 
/**
 * Its address, without a password one may hold.
 */
baseUrl: string, 
/**
 * How it is spoken to, as Pi names it: `openai-completions`,
 * `anthropic-messages`. Empty where the file does not say.
 */
api: string, key: PiKey, 
/**
 * Whether it takes system messages in OpenAI's `developer` role.
 */
developerRole: boolean, 
/**
 * Whether it takes OpenAI's `reasoning_effort`.
 */
reasoningEffort: boolean, 
/**
 * Its chat models.
 */
models: Array<PiServerModel>, };

/**
 * A server to add or change.
 */
export type PiServerDraft = { 
/**
 * The one it changes, or null for a new one, whose id is made of its
 * name.
 */
id: string | null, name: string, baseUrl: string, api: string, 
/**
 * `$NAME` for a variable, `!command` for a command, or empty for none;
 * null keeps the one it has. Anything else is refused: Floti takes no
 * key.
 */
key: string | null, developerRole: boolean, reasoningEffort: boolean, 
/**
 * All its chat models: one left out is taken away.
 */
models: Array<PiServerModel>, };

/**
 * One model of a server.
 */
export type PiServerModel = { id: string, 
/**
 * In tokens; null leaves it to Pi, which takes 128000.
 */
contextWindow: number | null, 
/**
 * The longest answer, in tokens; null leaves it to Pi, which takes 16384.
 */
maxTokens: number | null, 
/**
 * Whether it thinks.
 */
reasoning: boolean, };

export type PiServerNamed = { id: string, };

/**
 * A change to `settings.json`: what is null stays.
 */
export type PiSettingsPatch = { 
/**
 * The models Pi switches between, whole; empty for all of them.
 */
favorites: Array<string> | null, tools: Array<PiSwitch> | null, extensions: Array<PiSwitch> | null, };

/**
 * Pi's configuration as its files have it.
 */
export type PiSetup = { 
/**
 * `models.json`, which holds the servers.
 */
modelsFile: PiFile, 
/**
 * `settings.json`, which holds the rest.
 */
settingsFile: PiFile, 
/**
 * The servers of the user's own, in the file's order.
 */
servers: Array<PiServer>, 
/**
 * The kinds of server a form starts from.
 */
presets: Array<PiPreset>, 
/**
 * The models Pi switches between, as written: ids or patterns.
 */
favorites: Array<string>, 
/**
 * Pi's built-in tools, each on or off for a new session.
 */
tools: Array<PiSwitch>, 
/**
 * Pi's built-in extensions.
 */
extensions: Array<PiSwitch>, 
/**
 * The packages installed for the user, as written.
 */
packages: Array<string>, };

/**
 * What a change came to.
 */
export type PiSetupWrote = { setup: PiSetup, 
/**
 * What `piSetup:undo` takes, or null where nothing changed.
 */
undo: number | null, };

/**
 * Something that is on or off.
 */
export type PiSwitch = { id: string, on: boolean, };

/**
 * A plain terminal, as `pterm:list` names it.
 */
export type PiTerminal = { id: number, startedAtMs: number, 
/**
 * The folder it is in.
 */
folder: string, };

export type PiUndo = { undo: number, };

/**
 * A picture, or the part of it from an offset. A client reads from
 * `offset + body.length` until it holds `totalBytes`; an offset at or past
 * the end answers an empty body. Added in 4.19.
 */
export type PicturePiece = { 
/**
 * Its media type, such as `image/png`.
 */
type: string, 
/**
 * The length of the whole picture.
 */
totalBytes: number, body: Uint8Array, };

export type PinProfilesRequest = { 
/**
 * The pinned profiles, in order.
 */
ids: number[], };

/**
 * A plain terminal open on the host.
 */
export type PlainTerminal = { id: number, 
/**
 * The folder its shell started in.
 */
folder: string, 
/**
 * The shell's executable.
 */
shell: string, 
/**
 * The title the shell or the program in it gave the terminal, or null
 * when it has none.
 */
title: string | null, 
/**
 * The names of the programs its shell has started and that still run,
 * such as `node.exe`: empty at the shell's prompt, and null when the host
 * has not looked or could not. It looks while a client is subscribed.
 */
running: Array<string> | null, 
/**
 * When it was opened, epoch ms, or null when that is not known: one taken
 * over from an older Floti.
 */
startedAtMs: number | null, 
/**
 * The device that opened it, or null when that is not known.
 */
openedBy: TerminalOpener | null, 
/**
 * What the program running in it reports about itself (OSC 7501), while
 * that program runs. Absent where none does. The host looks for the
 * program while a client is subscribed. Added in 4.25.
 */
report?: TerminalReport, };

/**
 * The folder a client's picker produced.
 */
export type PluginAddRequest = { 
/**
 * An absolute path on the host.
 */
path: string, 
/**
 * Whether it starts switched on, as it does when this is left out. New
 * in 4.37.
 */
enabled?: boolean, 
/**
 * Whether its tools start switched on, as they do when this is left out.
 * New in 4.37.
 */
toolsEnabled?: boolean, };

export type PluginAddResult = { 
/**
 * The folder asked for.
 */
path: string, 
/**
 * Why it was not added, as a sentence.
 */
error: string | null, plugins: Array<PluginInfo>, };

/**
 * What a plugin offers the sessions the host starts.
 */
export type PluginAgentInfo = { 
/**
 * The user's switch: whether new sessions are offered these tools.
 */
enabled: boolean, 
/**
 * The MCP server they appear under in a session.
 */
server: string, instructions: string | null, tools: Array<PluginToolInfo>, };

export type PluginAnswerRequest = { requestId: string, };

export type PluginBackgroundInfo = { url: string, state: PluginBackgroundState, error: string | null, };

export type PluginBackgroundState = "stopped" | "starting" | "running" | "crashed";

/**
 * What a bridge call came to: its value, or why it failed.
 */
export type PluginCallOutcome = { ok: true, value: unknown, } | { ok: false, code: PluginErrorCode, message: string, };

export type PluginCallRequest = { 
/**
 * The plugin's id, established by the client from the frame the call came
 * from; nothing the plugin wrote decides it.
 */
plugin: string, surface: PluginSurfaceKind, method: string, args: unknown[], 
/**
 * Chosen by the client, so `plugins:cancel` can name the call.
 */
callId: string, };

export type PluginCancelRequest = { callId: string, };

/**
 * A message posted on one of a plugin's `BroadcastChannel`s.
 */
export type PluginChannelMessage = { 
/**
 * The channel's name, as the page opened it.
 */
name: string, 
/**
 * What was posted, limited to what the protocol carries: the bridge
 * throws a `DataCloneError` for anything else, as structured clone does,
 * and nothing is sent.
 */
message: unknown, 
/**
 * Chosen by the bridge for the channel object that posted, so that one
 * is skipped and other channels of that name in the same page still
 * hear it.
 */
token: string, };

export type PluginCommandEvent = { id: string, };

/**
 * A Quick Open command the manifest declares.
 */
export type PluginCommandInfo = { id: string, title: string, 
/**
 * The tab it opens, or null for a command that arrives as the `command`
 * event.
 */
tab: string | null, };

export type PluginCommandRequest = { 
/**
 * The plugin's id.
 */
plugin: string, 
/**
 * The command's id in the manifest.
 */
id: string, };

/**
 * An event for a plugin's pages, by event name. Each client framing the
 * plugin delivers it to its own frames.
 */
export type PluginDelivery = { "event": "settings", plugin: string, data: { [key in string]?: PluginSettingValue }, to: PluginDeliveryTarget, } | { "event": "secrets", plugin: string, data: { [key in string]?: PluginPageSecretState }, to: PluginDeliveryTarget, } | { "event": "command", plugin: string, data: PluginCommandEvent, to: PluginDeliveryTarget, } | { "event": "sessions", plugin: string, data: Array<PluginSession>, to: PluginDeliveryTarget, } | { "event": "channel", plugin: string, data: PluginChannelMessage, to: PluginDeliveryTarget, };

/**
 * Which of a plugin's pages a delivery is for.
 */
export type PluginDeliveryTarget = "all" | "background";

/**
 * Why a bridge call failed: the `code` a plugin page's rejected promise
 * carries.
 */
export type PluginErrorCode = "not-declared" | "secret" | "network" | "timeout" | "aborted" | "invalid" | "unavailable" | "service" | "not-found" | "not-allowed" | "busy";

/**
 * A program the manifest names, with its fixed leading arguments.
 */
export type PluginExecInfo = { name: string, command: string, args: Array<string>, };

/**
 * One file of a plugin's pages, or the part of it from an offset.
 *
 * A client reads from `offset + body.length` until it holds `totalBytes`.
 * An offset at or past the end answers 200 with an empty body. A refusal
 * answers its whole text whatever the offset. A client keeps a file it read
 * for this `version` and `revision`; once either moves, it asks again.
 */
export type PluginFile = { 
/**
 * 200, or the refusal: 403 for a path outside the plugin's folder, 404
 * for a file that is not there or a plugin that is not on.
 */
status: number, 
/**
 * What the file is served as, from its extension, or `text/plain` for
 * a refusal's text.
 */
contentType: string, 
/**
 * The plugin's version, as its manifest says it. Null when it says none
 * or no plugin that is on has this id.
 */
version: string | null, 
/**
 * The host's revision of its read of the plugin's folder, as
 * `plugins:list` gives it. 0 when no plugin that is on has this id.
 */
revision: number, 
/**
 * The length of the whole file, or of the whole refusal.
 */
totalBytes: number, body: Uint8Array, };

/**
 * A file a plugin page loads, by the plugin and the path on its origin.
 */
export type PluginFileRequest = { 
/**
 * The plugin's id: the host of its `floti-plugin://<id>/` origin, which
 * the client established from the frame, never from what the page asked.
 */
plugin: string, 
/**
 * The path on that origin, percent-decoded, without its leading `/`:
 * `panel/index.html`. The host resolves it inside the plugin's folder.
 */
path: string, 
/**
 * Where in the file to start. Left out, it starts at the first byte, so
 * a file within one piece takes one request.
 */
offset: number, };

/**
 * The files a plugin's pages are made of: every file in the top folder of
 * each panel's and tab's entry, or in the whole plugin's folder for a page
 * at its root, `node_modules` and `.git` aside.
 *
 * `plugins:file` serves each of them. It may serve a page others, from
 * elsewhere in the plugin's folder: a client keeps none of those for the
 * `contentHash`, which does not cover them.
 */
export type PluginFiles = { 
/**
 * The hash of these files, as `plugins:list` gives it.
 */
contentHash: string, 
/**
 * At most 2,000, in the order of their paths.
 */
files: Array<PluginPageFile>, };

export type PluginFilesRequest = { 
/**
 * The plugin's id.
 */
plugin: string, };

/**
 * One registered plugin folder, as a client draws it.
 *
 * A folder whose manifest could not be read is still here, with `error`
 * saying why and every surface empty, so Settings can show it and offer
 * Reload. Only a plugin that is `enabled` with no `error` has surfaces on
 * screen.
 */
export type PluginInfo = { 
/**
 * The folder, as registered. The key Settings acts on.
 */
path: string, 
/**
 * Null when the manifest did not say one the host could read.
 */
id: string | null, name: string, version: string | null, description: string | null, enabled: boolean, 
/**
 * Why it is not loaded: no manifest, an unsupported `apiVersion`, a file
 * that is not built.
 */
error: string | null, warnings: Array<string>, 
/**
 * Bumped at every read of the folder. A page whose plugin moved on
 * reloads.
 */
revision: number, 
/**
 * SHA-256 over the paths and contents of its pages' files, the ones
 * `plugins:files` names, as lowercase hex. The same files give the same
 * hash after a restart of the host; a changed one gives another at the
 * host's next read of the folder. Left out for a plugin that did not
 * load, and for one whose files are too many or could not be read.
 * Added in 4.19.
 */
contentHash?: string, 
/**
 * The rail icon as a `data:` URL, drawn as a mask.
 */
icon: string | null, rail: PluginRail | null, panels: { [key in string]?: PluginPanelInfo }, tabs: { [key in string]?: PluginTabInfo }, 
/**
 * Its tabs open as pages of one panel, not a panel each.
 */
pageStrip: boolean, background: PluginBackgroundInfo | null, commands: Array<PluginCommandInfo>, settings: Array<PluginSettingSpec>, 
/**
 * The values the page shows: what the user set, else the manifest's
 * default, else null.
 */
settingValues: { [key in string]?: PluginSettingValue }, 
/**
 * The origins the plugin's fetch may reach, canonical.
 */
network: Array<string>, secrets: Array<PluginSecretInfo>, exec: Array<PluginExecInfo>, service: PluginServiceInfo | null, 
/**
 * It declares a program or a service: what it runs, runs with the user's
 * rights.
 */
runsPrograms: boolean, 
/**
 * The tools it offers sessions; null when its manifest declares none.
 */
agent: PluginAgentInfo | null, 
/**
 * Its pages may ask to start a session, which the user confirms each
 * time.
 */
startsSessions: boolean, 
/**
 * Its pages may see the host's sessions: names, folders, and whether each
 * is working.
 */
seesSessions: boolean, status: PluginStatusItem | null, badge: number | null, };

/**
 * A page of a plugin, with what the plugin says of it. Its texts are shown as
 * they are, never as markup. Added in 4.44.
 */
export type PluginLink = { 
/**
 * The same for the same page: one of a kind in the list.
 */
id: string, plugin: string, 
/**
 * One of the tabs the plugin's manifest declares, as it reads now.
 */
tab: string, params: PluginParams, title: string, 
/**
 * A word or two on how it stands.
 */
note?: string, 
/**
 * What links to the page wherever it stands as a word in the chat.
 */
text?: string, 
/**
 * When it was linked last, in epoch milliseconds. No two are the same.
 */
at: number, 
/**
 * The name of the session below that it was linked in last. Left out
 * where that was the session itself.
 */
child?: string, };

/**
 * The plugin pages a session and the sessions below it are about. Added in
 * 4.44.
 */
export type PluginLinks = { 
/**
 * Each page once, the latest linked first.
 */
links: Array<PluginLink>, };

/**
 * What became of a [`PluginLinks`]. Added in 4.44.
 */
export type PluginLinksEvent = { 
/**
 * The links that are new or say something else now, whole.
 */
links: Array<PluginLink>, 
/**
 * The `id` of each link that is not listed any more.
 */
gone: Array<string>, };

export type PluginLogLine = { 
/**
 * ISO 8601.
 */
at: string, stream: PluginLogStream, text: string, };

/**
 * Where a log line came from: the service's output, its errors, or the host
 * noting something about it.
 */
export type PluginLogStream = "out" | "err" | "host";

export type PluginMetrics = { path: string, plugin: string, 
/**
 * Working set across the plugin's page processes and its service. Null:
 * could not look.
 */
memoryKb: number | null, 
/**
 * Null: could not look.
 */
cpuPercent: number | null, processes: number, };

/**
 * One file of a plugin's pages, as the host's read of the folder found it.
 */
export type PluginPageFile = { 
/**
 * The path `plugins:file` takes: under the plugin's folder, `/` between
 * its parts, not percent-encoded.
 */
path: string, bytes: number, 
/**
 * The SHA-256 of its content, as lowercase hex.
 */
sha256: string, };

/**
 * A declared secret's state as the plugin sees it. `missing` covers both
 * not stored and stored without permission for this plugin, which the
 * plugin is not told apart.
 */
export type PluginPageSecretState = "ready" | "missing";

/**
 * An icon button in a panel's header. A press arrives as the page's `action`
 * event.
 */
export type PluginPanelAction = { id: string, 
/**
 * Its tooltip and accessible name.
 */
title: string, icon: PluginPanelActionIcon, };

/**
 * The icons a panel action may use: the client's own, so the header looks
 * like every other header.
 */
export type PluginPanelActionIcon = "refresh" | "plus" | "search" | "list" | "settings" | "external" | "pin" | "edit" | "trash" | "link" | "eye";

/**
 * A sidebar panel: the client's header, the plugin's page.
 */
export type PluginPanelInfo = { title: string, 
/**
 * The page, on the plugin's own origin.
 */
url: string, actions: Array<PluginPanelAction>, 
/**
 * The plugin says this page works on a phone. Left out when it does
 * not. Added in 4.19.
 */
mobile?: boolean, };

export type PluginParamValue = boolean | number | string;

/**
 * A tab's parameters: part of its identity, so the same tab with other
 * parameters is another tab.
 */
export type PluginParams = { [key in string]?: PluginParamValue };

/**
 * One plugin folder, as registered.
 */
export type PluginPathRequest = { path: string, };

/**
 * The plugin's place on the rail: its title and the panel it opens.
 */
export type PluginRail = { title: string, panel: string, };

export type PluginRemoveRequest = { path: string, 
/**
 * Keys only this plugin could use, which the user chose to delete with it.
 */
deleteSecrets: Array<string>, };

/**
 * A declared secret and whether the plugin can use it.
 */
export type PluginSecretInfo = { key: string, state: PluginSecretState, };

/**
 * Whether a secret the manifest declares can be used.
 */
export type PluginSecretState = "ready" | "missing" | "not-allowed";

export type PluginSelectOption = { value: string, label: string, };

export type PluginServiceInfo = { kind: PluginServiceKind, command: string, start: PluginServiceStart, state: PluginServiceState, pid: number | null, port: number | null, 
/**
 * Restarts after a crash, this run.
 */
restarts: number, error: string | null, };

/**
 * `node`: run by the host's own Node. `command`: any program.
 */
export type PluginServiceKind = "command" | "node";

/**
 * When the service starts: with the plugin, or on its first request.
 */
export type PluginServiceStart = "enable" | "demand";

export type PluginServiceState = "stopped" | "starting" | "running" | "crashed" | "failed";

/**
 * One session the host started since it opened, as a plugin may see it.
 * Nothing of its conversation: no prompt, no output, no transcript.
 */
export type PluginSession = { 
/**
 * The same id a tool call from this session carries. It means nothing
 * outside the host and does not survive a restart.
 */
id: string, name: string, cwd: string, state: PluginSessionState, 
/**
 * What the agent says it is doing. Null when it has ended, or the host
 * cannot tell.
 */
activity: PluginSessionActivity | null, 
/**
 * Since when `activity` has held, epoch ms. Null when the host cannot
 * tell.
 */
activitySince: number | null, 
/**
 * Epoch ms.
 */
startedAt: number, 
/**
 * Epoch ms, or null while it runs.
 */
endedAt: number | null, };

/**
 * `busy` working, `idle` done and waiting for the user's next message,
 * `waiting` for the user to answer something, `shell` running a command.
 */
export type PluginSessionActivity = "busy" | "idle" | "waiting" | "shell";

export type PluginSessionAnswer = { 
/**
 * The `requestId` of the `session` UI request this answers.
 */
requestId: string, 
/**
 * Whether the user started it.
 */
start: boolean, 
/**
 * The terminal size the client will draw it at.
 */
cols: number, rows: number, };

export type PluginSessionState = "running" | "ended";

export type PluginSetSettingRequest = { 
/**
 * The plugin's id.
 */
plugin: string, key: string, value: PluginSettingValue, };

/**
 * One field on a plugin's settings page, as its manifest declares it.
 */
export type PluginSettingSpec = { "type": "text", key: string, label: string, description?: string, default?: string, placeholder?: string, } | { "type": "number", key: string, label: string, description?: string, default?: number, min?: number, max?: number, } | { "type": "toggle", key: string, label: string, description?: string, default?: boolean, } | { "type": "select", key: string, label: string, description?: string, options: Array<PluginSelectOption>, default?: string, } | { "type": "secret", key: string, label: string, description?: string, 
/**
 * A key from the manifest's `secrets`.
 */
secret: string, };

/**
 * A value on a plugin's settings page.
 */
export type PluginSettingValue = boolean | number | string | null;

/**
 * The plugin's item on the status bar. Clicking it opens the plugin's rail
 * panel.
 */
export type PluginStatusItem = { text: string, tone?: PluginStatusTone, tooltip?: string, };

export type PluginStatusTone = "neutral" | "accent" | "success" | "warn" | "danger";

/**
 * Which kind of plugin page a call came from.
 */
export type PluginSurfaceKind = "panel" | "tab" | "background";

/**
 * One plugin folder and a switch: enabled, or its tools offered.
 */
export type PluginSwitchRequest = { path: string, enabled: boolean, };

export type PluginTabInfo = { title: string, url: string, 
/**
 * The plugin says this page works on a phone. Left out when it does
 * not. Added in 4.19.
 */
mobile?: boolean, };

/**
 * One tool as the manifest declares it.
 */
export type PluginToolInfo = { name: string, description: string, 
/**
 * Its arguments' JSON Schema, an object.
 */
inputSchema: unknown, 
/**
 * The manifest marks it as changing nothing.
 */
readOnly: boolean, };

/**
 * The host asking a client to do something a plugin asked for.
 */
export type PluginUiRequest = { "kind": "openTab", plugin: string, tab: string, params: PluginParams, title: string | null, 
/**
 * Opened as the preview, which the next one opened that way replaces.
 */
preview: boolean, } | { "kind": "secret", requestId: string, plugin: string, key: string, 
/**
 * The plugin's own origins, offered as the hosts the value may go to.
 */
hosts: Array<string>, } | { "kind": "session", requestId: string, plugin: string, 
/**
 * Checked by the host: an absolute path to a folder that exists.
 */
cwd: string, 
/**
 * One line, said as the session's first message.
 */
prompt: string, 
/**
 * What the session is called, before it is made unique among the
 * running ones.
 */
name: string, 
/**
 * The agent CLI it runs on: the host's order for a launch that
 * names none. A host before protocol 4.8 sends none; it runs Claude
 * Code.
 */
backend?: BackendId, 
/**
 * That agent CLI's name on screen, such as "Codex".
 */
backendName?: string, 
/**
 * Its program as a person types it, such as `codex`.
 */
program?: string, } | { "kind": "sessionWithdrawn", requestId: string, } | { "kind": "link", plugin: string, url: string, };

/**
 * A saved launch composition. `overlays` are composed into the session so
 * their skills and agents resolve; `access` is which folders the session
 * may touch. The two are not the same thing.
 */
export type Profile = { id: number, name: string, 
/**
 * The folder the session runs in.
 */
root: string, 
/**
 * Project paths composed into the session as plugins.
 */
overlays: Array<string>, 
/**
 * Folders the session may also touch.
 */
access: Array<string>, 
/**
 * The model of the profile's own backend (`backend`, Claude Code when
 * it names none): its entry in `models`, for a client before protocol
 * 4.10.
 */
model: string | null, 
/**
 * The effort of the profile's own backend: its entry in `efforts`, for
 * a client before protocol 4.10.
 */
effort: EffortLevel | null, permissionMode: PermissionMode | null, agent: string | null, 
/**
 * MCP server names.
 */
mcp: Array<string>, 
/**
 * Submitted as the session's first message.
 */
openingPrompt: string | null, 
/**
 * Launcher ordering; null means unpinned.
 */
pinnedOrder: number | null, 
/**
 * Whether this profile's sessions can start agents: null follows the
 * host's setting, false turns the agents tools off for them. A profile
 * cannot turn them on against the setting, so the host keeps true as
 * null.
 */
sessionAgents?: boolean | null, 
/**
 * Whether this profile's sessions run with Remote Control, under their
 * own names: true turns it on, null is off. A session started from it
 * gives its children Remote Control too, named for the whole line. The
 * host keeps false as null.
 */
remoteControl?: boolean | null, 
/**
 * The agent backend its sessions run on (protocol 4.4); null for the
 * launcher's default, Claude Code. A host before 4.4 sends none, which
 * reads as null.
 */
backend?: BackendId | null, 
/**
 * The model each backend runs it with, by backend id (protocol 4.10).
 * A launch takes the entry of the backend it runs on and no other, so
 * a profile switched to another backend and back keeps each one's. A
 * host before 4.10 sends none: `model` is then its backend's.
 */
models: { [key in string]?: string }, 
/**
 * The effort each backend runs it with, by backend id (protocol 4.10),
 * as `models` is.
 */
efforts: { [key in string]?: EffortLevel }, 
/**
 * What its launches on Pi are given of Pi's own options (protocol
 * 4.40), kept whatever backend it runs on; null for none.
 */
pi?: PiOptions | null, 
/**
 * ISO 8601.
 */
createdAt: string, 
/**
 * ISO 8601.
 */
updatedAt: string, };

export type ProfileDeleted = { deleted: boolean, };

/**
 * A profile as a portable document: what `profile:export` returns and
 * `profile:import` takes.
 */
export type ProfileDocument = { 
/**
 * From export, the file name to suggest; on import, the name of the file
 * it was read from, so an error can name it.
 */
fileName: string, 
/**
 * The profile, as YAML.
 */
yaml: string, };

/**
 * A profile before the host has given it an identity.
 */
export type ProfileDraft = { name: string, root: string, overlays: Array<string>, access: Array<string>, model: string | null, effort: EffortLevel | null, permissionMode: PermissionMode | null, agent: string | null, mcp: Array<string>, openingPrompt: string | null, pinnedOrder: number | null, 
/**
 * Whether this profile's sessions can start agents, as a saved
 * profile's `sessionAgents` says. A client before protocol 2.1 sends
 * none, which follows the host's setting.
 */
sessionAgents?: boolean | null, 
/**
 * Whether this profile's sessions run with Remote Control, as a saved
 * profile's `remoteControl` says. A client before protocol 2.1 sends
 * none, which is off.
 */
remoteControl?: boolean | null, 
/**
 * The agent backend its sessions run on, as a saved profile's `backend`
 * says. A client before protocol 4.4 sends none, which is the
 * launcher's default.
 */
backend?: BackendId | null, 
/**
 * Every backend's model, by backend id, replacing what the profile
 * holds (protocol 4.10); `model` is then not read. A client before
 * 4.10 sends none: `model` is its backend's (`backend`, Claude Code
 * when it names none), and the other backends' stay as stored.
 */
models?: { [key in string]?: string } | null, 
/**
 * Every backend's effort, by backend id, as `models` is.
 */
efforts?: { [key in string]?: EffortLevel } | null, 
/**
 * Pi's options, replacing what the profile holds (protocol 4.40); empty
 * ones clear them. A client before 4.40 sends none, and they stay as
 * stored.
 */
pi?: PiOptions | null, };

/**
 * Names one profile.
 */
export type ProfileRef = { id: number, };

export type Project = { 
/**
 * Absolute and normalised; a project's identity across scans.
 */
path: string, name: string, kind: ProjectKind, 
/**
 * The workspace this project belongs to, if any.
 */
workspacePath: string | null, hasClaudeDir: boolean, inventory: ClaudeInventory, git: GitState | null, };

/**
 * What a discovered folder turned out to be.
 */
export type ProjectKind = "workspace" | "repo" | "folder";

/**
 * What a prompt asks to do.
 */
export type PromptAction = "run" | "edit" | "other";

/**
 * An answer to a prompt.
 */
export type PromptAnswer = "allowOnce" | "deny";

/**
 * A protocol version: `major.minor`.
 */
export type ProtocolVersion = { major: number, minor: number, };

export type ProviderConnect = { 
/**
 * The plain terminal the sign-in runs in.
 */
terminal: PiTerminal, };

export type PtermCheckShellRequest = { 
/**
 * The executable's full path, as the user typed it.
 */
path: string, };

export type PtermCloseRequest = { id: number, };

export type PtermExited = { id: number, 
/**
 * The shell's exit code as the OS reports it, wrapped to a signed 32-bit
 * value: Windows' 0xC0000005 reads -1073741819.
 */
exitCode: number, };

export type PtermGiveSizeRequest = { id: number, };

export type PtermOpenRequest = { 
/**
 * The folder the shell starts in.
 */
path: string, cols: number, rows: number, 
/**
 * The executable to run. Null means the terminal-shell setting, and
 * failing that whatever the host detects.
 */
shell: string | null, 
/**
 * A shell of its own, for a terminal's panel, rather than the folder's one.
 */
separate: boolean, };

export type PtermOpened = { id: number, 
/**
 * The executable actually running.
 */
shell: string, 
/**
 * What was asked for when that is not what runs; null when they agree.
 */
requested: string | null, 
/**
 * A sentence about what went wrong, or null.
 */
problem: string | null, };

export type PtermResizeRequest = { id: number, cols: number, rows: number, };

/**
 * Which plain terminal a `pterm:data` stream carries.
 */
export type PtermStreamOpen = { id: number, 
/**
 * Attaches to watch only, as a session's stream does: the client's keys
 * and sizes reach nothing. Absent reads false (protocol 4.23).
 */
watch?: boolean, 
/**
 * Tells the client of the terminal's size and place as they change, and
 * may take up from where it was (protocol 4.23). Absent, the stream is a
 * redraw and then output, with nothing told.
 */
follow?: TerminalFollow, };

export type PtermTakeSizeRequest = { id: number, cols: number, rows: number, };

/**
 * A link that opens a server for anybody on the internet who has it. It is
 * only ever asked for, and once ended it is not made again by itself.
 */
export type PublicLink = { 
/**
 * `starting`, `shared`, or why it ended or never was: `failed`,
 * `refused` or `debugger`.
 */
phase: SharePhase, 
/**
 * Where it opens, while it is shared; null otherwise.
 */
address: string | null, 
/**
 * Who asked for it.
 */
askedBy: ShareAsker, 
/**
 * Why it failed, as one sentence, or null when there is no more to say.
 */
problem: string | null, 
/**
 * The page where the user can allow public links, when they are not.
 */
allowAt: string | null, 
/**
 * Whether it is so new that it may not open yet: its name takes up to a
 * minute to be known everywhere.
 */
settling: boolean, };

/**
 * The version of an artifact a tool call published, which
 * `artifacts:list` says the rest of. The artifact may have been deleted
 * since. Added in 4.30.
 */
export type PublishedArtifact = { 
/**
 * The artifact's id.
 */
id: string, version: number, };

/**
 * A phone's address at its push service. Whoever has it can send the phone
 * messages it cannot open, so it is never logged or shown: its `Debug` says
 * only its kind. Added in 4.21.
 */
export type PushAddress = { 
/**
 * The push service, such as `fcm`. The relay knows which there are.
 */
kind: string, 
/**
 * The address, which only that service reads.
 */
value: string, };

/**
 * Where a phone's messages go, and the key they are sealed for. Added in
 * 4.21.
 */
export type PushRegistration = { address: PushAddress, 
/**
 * The public half of the X25519 pair the phone made for messages alone,
 * 32 bytes.
 */
key: Uint8Array, };

/**
 * How much of a picture the host holds. Added in 4.19.
 */
export type ReceivedPicture = { 
/**
 * The bytes it has from the picture's start: where the next piece
 * starts, and `totalBytes` once it has them all.
 */
receivedBytes: number, };

/**
 * One edit of a file as it was recorded. Added in 4.43.
 */
export type RecordedEdit = { 
/**
 * Stays the edit's own.
 */
id: string, 
/**
 * When it was recorded, in epoch milliseconds.
 */
at: number, 
/**
 * What the session that made it is called.
 */
session: string, 
/**
 * The edit, its paths whole and in the project.
 */
edit: FileEdit, };

/**
 * The host's answer to a `hello` it cannot accept. Frozen across majors.
 */
export type Refused = { 
/**
 * The host's version.
 */
host: ProtocolVersion, 
/**
 * The version the client said.
 */
client: ProtocolVersion, update: UpdateSide, 
/**
 * A sentence naming both versions and which side to update.
 */
message: string, };

export type RemovePhone = { 
/**
 * The phone's id, as `phones:state` gives it.
 */
id: string, };

/**
 * The stopped children a person removes, by row id.
 */
export type RemoveSessionsRequest = { ids: number[], };

/**
 * One agent worktree to remove.
 */
export type RemoveWorktreeRequest = { project: string, 
/**
 * The worktree's folder, as `worktrees:list` gave it.
 */
folder: string, };

/**
 * What `session:remove` took out of the tree.
 */
export type RemovedSessions = { 
/**
 * How many of the sessions named were kept children, and are not now.
 */
removed: number, };

/**
 * Naming a conversation in history. Null, or only whitespace, restores the
 * title derived from its prompts.
 */
export type RenameHistorySessionRequest = { sessionId: string, name: string | null, };

/**
 * Renaming a session. Null, or only whitespace, clears the label, and the
 * session is called by its name again.
 */
export type RenameSessionRequest = { id: number, label: string | null, };

export type RenameTemplateRequest = { template: string, name: string, };

export type RenderedFrontmatter = { 
/**
 * A file with no `---` block has none.
 */
present: boolean, fields: Array<ContentChip>, raw: string, 
/**
 * Set when the block is not parseable YAML.
 */
error: string | null, 
/**
 * The line the closing fence sits on, 1-based.
 */
endLine: number, };

export type RenderedMarkdown = { 
/**
 * Sanitised HTML. A client injects it and never evaluates it.
 */
html: string, frontmatter: RenderedFrontmatter, headings: Array<ContentHeading>, links: Array<ContentWikilink>, tags: Array<string>, words: number, counts: ContentCounts, 
/**
 * Languages a code fence asked for that had no grammar.
 */
unknownLanguages: Array<string>, tookMs: Millis, };

/**
 * A call on a request channel.
 */
export type Request = { 
/**
 * Chosen by the client, unique among its requests in flight.
 */
id: number, channel: string, payload: unknown, };

/**
 * The answer to a request.
 */
export type Response = { id: number, payload: unknown, };

/**
 * Sent in place of `hello`: the host lets go of its session keeper, leaving
 * every session and plain terminal running in it, answers with
 * [`RestartState`], closes the connection and exits, as a crash would leave
 * things, so the next host takes the keeper back. A host without a keeper
 * stops as a stop for an update does. Frozen across majors.
 */
export type Restart = { client: ClientInfo, };

/**
 * Sent in place of `hello`: asks the host what restarting it for an update
 * would mean, answered with [`RestartState`], after which the host closes
 * the connection. It takes no protocol version, so a client on any version
 * the host would refuse can still ask. Frozen across majors.
 */
export type RestartAsk = { client: ClientInfo, };

/**
 * The host's answer to [`RestartAsk`] and [`Restart`]. Frozen across
 * majors.
 */
export type RestartState = { 
/**
 * The host program's own version, such as "2.4.1".
 */
hostVersion: string, 
/**
 * The protocol version the host speaks.
 */
protocol: ProtocolVersion, 
/**
 * How many sessions it runs.
 */
sessions: number, 
/**
 * The link version of the session keeper it holds them in, or none when
 * it runs no keeper. A host built with this link version takes that
 * keeper back.
 */
keeperLink: number | null, };

/**
 * A session the host's last run was hosting when it stopped without shutting
 * down.
 */
export type RestorableSession = { 
/**
 * Its row, now `lost`.
 */
id: number, 
/**
 * What it was called.
 */
name: string, cwd: string, branch: string | null, 
/**
 * The profile it was launched from, by name, or null for none.
 */
profile: string | null, 
/**
 * True when its profile has since been deleted. It reopens without.
 */
profileGone: boolean, 
/**
 * Why its profile could not be read (protocol 3.0), as a sentence, or
 * absent when it could. Such a session is offered unticked, and
 * restoring it is restoring it without its profile
 * (`SessionToRestore.withoutProfile`).
 */
profileProblem?: string, 
/**
 * When it was last spoken to, epoch ms, or null when not known.
 */
lastAt: number | null, 
/**
 * Why it cannot be reopened, as a sentence, or null when it can.
 */
blocked: string | null, 
/**
 * The agent it was started as (protocol 2.3), or absent for none.
 */
agent?: string, 
/**
 * Why its agent cannot be composed again (protocol 2.3): it is gone, or
 * its file cannot be loaded, as a sentence naming it. Absent when it can,
 * or when it was started as none. Such a session is offered unticked,
 * and restoring it is restoring it without its agent
 * (`SessionToRestore.withoutAgent`).
 */
agentProblem?: string, 
/**
 * The conversation it was last in, which History resumes it by. Absent
 * when Floti never learned it.
 */
conversationId?: string, 
/**
 * What History calls that conversation: the name given by hand, else the
 * title its agent gave it, else the one derived from its prompts. Absent
 * when History does not have it.
 */
title?: string, 
/**
 * True when History's name for its conversation could not be read, so
 * `title` is absent for that reason rather than because History does
 * not have it. Absent when it was read.
 */
titleUnreadable?: boolean, };

/**
 * What a crash took, offered back once. Where each session goes on screen is
 * the client's: the layout belongs to the device, not the host.
 */
export type RestoreOffer = { 
/**
 * In the order they were started in.
 */
sessions: Array<RestorableSession>, 
/**
 * How many more were lost whose conversation is still running elsewhere.
 * Left alone: reopening one would be a second process on one
 * conversation.
 */
elsewhere: number, 
/**
 * When this host found the sessions lost, as epoch ms: the newest moment
 * it added one to the offer. Absent from a host that does not say.
 */
lostAt?: number, };

export type RestoreSessionsRequest = { 
/**
 * None at all is "not now".
 */
sessions: Array<SessionToRestore>, };

export type RestoreSessionsResult = { restored: Array<RestoredSession>, failed: Array<UnrestoredSession>, 
/**
 * The asked-for sessions whose conversation a running session already
 * holds (protocol 3.0): nothing was started for them, and each names the
 * session to show instead. Absent when there were none.
 */
running?: Array<AlreadyRunning>, };

/**
 * Puts a snapshot's bytes back at `path`.
 */
export type RestoreSnapshotRequest = { id: number, path: string, };

export type RestoredSession = { 
/**
 * The lost row the session reopened.
 */
from: number, launched: LaunchedSession, };

/**
 * Reopening a conversation: an id and a grid. The folder and the command are
 * decided by the host from its own index, or from the row of the ended session
 * it names.
 */
export type ResumeSessionRequest = { sessionId: string, 
/**
 * The agent to compose it as again (protocol 2.3), from its file as it
 * is now, or absent for none: History passes the agent the conversation
 * was started as, and leaves it out for Resume without the agent. An
 * agent that is gone or cannot be loaded is refused, naming it.
 */
agent?: string, 
/**
 * The row id of the ended session it goes on from (protocol 4.28). It is
 * brought back as that one was launched, from its row: the conversation
 * it was in last, its name, profile, permission mode and agent, and
 * `agent` is not read. Absent when a conversation is resumed from History.
 */
session?: number, cols: number, rows: number, };

export type ResumedSession = { 
/**
 * The session started, or with `alreadyRunning` the one that already
 * holds the conversation.
 */
session: SessionRecord, 
/**
 * The history row it came from.
 */
history: HistorySession, 
/**
 * True when a running session already holds this conversation
 * (protocol 3.0): nothing was started, and `session` is that one, to
 * show instead. Absent when it was started.
 */
alreadyRunning?: boolean, 
/**
 * What it came back without, such as a profile deleted since, each a
 * sentence (protocol 4.28). Absent for nothing.
 */
warnings?: Array<string>, };

/**
 * A scan root.
 */
export type RootPath = { path: string, };

/**
 * What a phone reaches a host by. Never logged or shown: its `Debug` says
 * nothing of it.
 */
export type RouteAddress = { 
/**
 * The public key the host's end proves, as 64 hex digits.
 */
key: string, 
/**
 * What each stream must open with, as 64 hex digits.
 */
secret: string, 
/**
 * The URLs of every relay the host may be joined to.
 */
relays: Array<string>, };

/**
 * Whether a host can be reached from anywhere.
 */
export type RouteState = { 
/**
 * What reaches it, or null with the setting off. It stays the same until
 * `route:newAddress` or another relay, however often the host is
 * restarted or the setting turned off and on.
 */
address: RouteAddress | null, 
/**
 * Whether the host is joined to a relay now. One that is not joins again
 * by itself.
 */
joined: boolean, 
/**
 * Why the host cannot do it, as one sentence, or null.
 */
problem: string | null, };

export type SaveFolderAsTemplateRequest = { dir: string, kind: FolderTemplateKind, name: string, label: string, description: string, 
/**
 * The top-level entries to copy.
 */
include: Array<string>, };

export type SaveFolderAsTemplateResult = { ok: boolean, template: string | null, problems: Array<string>, 
/**
 * What landed, relative to the template.
 */
created: Array<string>, fileCount: number, totalBytes: number, };

export type SaveProfileRequest = { 
/**
 * Null to create; an id to update that profile in place.
 */
id: number | null, draft: ProfileDraft, };

export type SaveProfileResult = { profile: Profile | null, 
/**
 * Field-level problems. Non-empty means nothing was written.
 */
problems: Array<string>, };

export type ScanRequest = { 
/**
 * Read git state during the scan. A first paint skips it and refreshes
 * after.
 */
includeGit: boolean | null, };

export type ScanStatus = { running: boolean, 
/**
 * Set when the last scan failed outright rather than returning errors.
 */
error: string | null, };

/**
 * One file in a scope: whose versions to list, or which file to open.
 */
export type ScopedFile = { scopePath: string, path: string, };

/**
 * A stored secret, without its value.
 */
export type SecretInfo = { key: string, 
/**
 * Canonical origins the value may be sent to.
 */
hosts: Array<string>, 
/**
 * Plugin ids that may use it.
 */
plugins: Array<string>, 
/**
 * ISO 8601.
 */
updatedAt: string, };

export type SecretInput = { key: string, 
/**
 * Null keeps the stored value: changing who may use a secret is not
 * typing it again.
 */
value: string | null, hosts: Array<string>, plugins: Array<string>, };

export type SecretRemoveRequest = { key: string, };

export type SecretsState = { 
/**
 * Whether the host can encrypt. When it cannot, nothing can be stored.
 */
available: boolean, secrets: Array<SecretInfo>, 
/**
 * Why secrets cannot be used right now although the host can encrypt:
 * it is waiting on this computer's own store (such as a macOS keychain
 * prompt) or that store refused it. A sentence to show, saying what to
 * look for; absent when there is nothing to say. A host before protocol
 * 4.14 sends none.
 */
notice?: string, };

export type SendNowRequest = { hostSessionId: number, messageId: number, };

export type SentNow = { 
/**
 * Whether the text was typed. False for one that waits on, one that no
 * longer waited, and an id that is no client's message to this session.
 */
sent: boolean, };

/**
 * A timing as it is sent. Added in 4.51.
 */
export type SentTiming = { 
/**
 * How long ago it was over.
 */
agoMs: number, timing: Timing, };

export type SessionActivation = { id: number, };

/**
 * What a live session says it is doing: in its backend's own records where
 * it keeps them, or else in the OSC 7501 reports its program writes.
 */
export type SessionActivity = "busy" | "shell" | "idle" | "waiting" | "error";

/**
 * What one hosted session is doing, from its backend's own records, or
 * else its program's OSC 7501 reports. Null activity is ordinary: no record
 * or report yet, a process not proved alive, or a status the host does not
 * know.
 */
export type SessionActivityState = { 
/**
 * The host's session row id.
 */
id: number, activity: SessionActivity | null, 
/**
 * What a `waiting` session waits on: the agent's own sentence, or for a
 * reported block its kind in words (`permission prompt`, `question`,
 * `sign-in`), or the program's message when it gave no kind. Null
 * otherwise.
 */
waitingFor: string | null, 
/**
 * The program's own message for an `error`, at most 200 characters.
 * Null otherwise.
 */
message: string | null, 
/**
 * How far a `busy` session's program says it is, 0 to 100. Absent where
 * it does not say. Added in 4.25.
 */
progress?: number, 
/**
 * What a `busy` session on a local model waits for before its answer
 * begins; `progress` then says how far that is, where it is known.
 * Absent otherwise. Added in 4.48.
 */
doing?: SessionDoing, 
/**
 * The conversation id the agent reports now. Not necessarily the
 * record's: a cleared conversation gets a new one in the same process.
 */
conversationId: string | null, 
/**
 * The permission prompt a `waiting` session has open, where the host
 * knows what it asks. Absent otherwise. Added in 4.18.
 */
prompt?: SessionPrompt, };

/**
 * A command or a skill of a session.
 */
export type SessionCommand = { 
/**
 * What is typed for it, without the slash.
 */
name: string, 
/**
 * Other names it is typed by, with the same effect. None is another
 * command's name.
 */
aliases: Array<string>, description: string | null, 
/**
 * Whether what it does is seen or answered only in the session's
 * terminal, such as a picker.
 */
opensScreen: boolean, };

export type SessionConfirmAnswer = { 
/**
 * The `id` of the `session:confirm` it answers.
 */
id: number, agreed: boolean, };

/**
 * What a confirmation is about.
 */
export type SessionConfirmKind = "close-session" | "quit";

/**
 * "This session is still running": asked by the host, answered by a client
 * on `session:confirmed`.
 */
export type SessionConfirmRequest = { 
/**
 * Correlates the answer with the question.
 */
id: number, kind: SessionConfirmKind, message: string, detail: string, 
/**
 * What the agreeing button says.
 */
confirmLabel: string, 
/**
 * Names of the sessions this ends, for the dialog to list.
 */
sessionNames: Array<string>, 
/**
 * For closing a parent: the rows of the running children that end with
 * it, its own children and theirs. Absent from a host before protocol
 * 2.1 and from a question about a session with none.
 */
endingIds?: Array<number>, 
/**
 * For closing a parent: the rows of the running children started to
 * outlive it, which keep running.
 */
outlivingIds?: Array<number>, };

/**
 * What a local model does before it answers. Added in 4.48.
 */
export type SessionDoing = { "kind": "waitingForModel", 
/**
 * The name of the model it is to run on.
 */
model: string, } | { "kind": "loadingModel", 
/**
 * The model's name.
 */
model: string, } | { "kind": "readingMessage" };

/**
 * How one session ended, as its row holds it: the status fields of its
 * [`SessionRecord`] and nothing else.
 */
export type SessionEnding = { id: number, 
/**
 * `exited` for a session that exited or was stopped, `lost` for one that
 * was running when the host that ran it went away, `running` for one
 * that still runs.
 */
status: SessionStatus, 
/**
 * ISO 8601, or null while running and for a lost session.
 */
endedAt: string | null, durationMs: number | null, 
/**
 * As [`SessionRecord::exit_code`].
 */
exitCode: number | null, 
/**
 * Whether the host ended it itself, as [`SessionRecord::stopped`].
 */
stopped?: boolean, 
/**
 * Who ended it, as [`SessionRecord::ended_by`].
 */
endedBy?: EndedBy, };

/**
 * The sessions a client asks how they ended, by row id.
 */
export type SessionEndingsRequest = { ids: number[], };

export type SessionFocusRequest = { 
/**
 * The sessions on screen: those in the panels on show.
 * A client that sends no `active` sends none while its window is not
 * in front.
 */
ids: number[], 
/**
 * Whether the client's window is in front: sent when its OS window
 * gains or loses focus, with the sessions on screen either way. Absent
 * from a client before protocol 4.3, whose `ids` are empty while its
 * window is not in front.
 */
active?: boolean, };

export type SessionGiveSizeRequest = { hostSessionId: number, };

export type SessionInterruptRequest = { hostSessionId: number, };

export type SessionLastLinesRequest = { hostSessionId: number, };

export type SessionLastLinesResult = { 
/**
 * Plain text, the oldest first, at most 40.
 */
lines: Array<string>, };

/**
 * A session's [`NotifyLevel`], and what it would have by default. Added in
 * 4.21.
 */
export type SessionNotifyLevel = { 
/**
 * The level it has now.
 */
level: NotifyLevel, 
/**
 * Whether nobody chose one for it, so that it follows the default.
 */
isDefault: boolean, 
/**
 * The level it has while nobody chose one: the host's `notifyDefault`,
 * but `needsMe` in place of `every` for a session another session
 * started, which reports to that one when it finishes.
 */
defaultLevel: NotifyLevel, };

/**
 * A piece of a picture for the session's next messages. Added in 4.19.
 */
export type SessionPictureRequest = { hostSessionId: number, 
/**
 * The client's own id for the picture, the same in each of its pieces.
 */
uploadId: string, 
/**
 * Where in the picture this piece starts.
 */
offset: number, 
/**
 * The length of the whole picture.
 */
totalBytes: number, 
/**
 * At most 4 MiB.
 */
body: Uint8Array, };

/**
 * A listening socket held somewhere in a session's process tree.
 */
export type SessionPort = { port: number, pid: number, 
/**
 * The image name of the process holding it.
 */
process: string, 
/**
 * Every local address it is bound to, sorted.
 */
addresses: Array<string>, };

/**
 * Which session's port a `sessions:port` stream connects to.
 */
export type SessionPortOpen = { 
/**
 * The session's row id.
 */
id: number, 
/**
 * The port its process tree listens on.
 */
port: number, };

/**
 * One process in a hosted session's tree.
 */
export type SessionProcess = { pid: number, parentPid: number, 
/**
 * The image name, such as `docker.exe`.
 */
name: string, 
/**
 * The full command line, or null where the OS would not give it up.
 */
commandLine: string | null, 
/**
 * How far below the session's own process this sits. The root is 0.
 */
depth: number, 
/**
 * Listening ports, ascending, or null where the socket query could not
 * run. Never merged with `[]`.
 */
ports: Array<number> | null, };

/**
 * A permission prompt an agent has open. Added in 4.18.
 */
export type SessionPrompt = { 
/**
 * The host's own id for it, which `session:answerPrompt` names.
 */
id: string, action: PromptAction, 
/**
 * The tool the agent asks to use, by the agent's name for it.
 */
tool: string, 
/**
 * The command, the path, or the tool's summary or input: at most 8 KB,
 * one that was cut ending in an ellipsis. A character that is not seen,
 * or that turns the text's direction, stands as its code, such as
 * `<U+202E>`, here and in `description` and `edits`.
 */
text: string, 
/**
 * What the agent says the call is for, where it says.
 */
description?: string, 
/**
 * What an `edit` would change, where the agent says.
 */
edits?: Array<FileEdit>, 
/**
 * The answers a client may give. Empty for a prompt that is answered in
 * the session's terminal only, as is one with anything cut or shown as
 * its code: nobody allows what they cannot read.
 */
answers: Array<PromptAnswer>, };

/**
 * One hosted agent process, from spawn to exit.
 */
export type SessionRecord = { id: number, 
/**
 * The name handed to the agent, so the session can be found in its own
 * resume list later. Never rewritten; a rename writes `label`.
 */
name: string, 
/**
 * What Floti calls it on screen, or null for "use `name`".
 */
label: string | null, 
/**
 * What the session is doing, in its agent's words (`session_title`): one
 * line of at most 60 characters, shown beside its name. A name the user
 * gives wins over it. Absent until the agent sets one, and from a host
 * before protocol 2.2, which reads as none.
 */
title?: string, cwd: string, 
/**
 * The branch `cwd` was on when this was spawned. Null for a folder that
 * is not a repository, a detached HEAD, or a read that failed.
 */
branch: string | null, 
/**
 * The discovered project it was launched against, if it was one.
 */
projectPath: string | null, 
/**
 * The profile it was launched from, if it was one. The session outlives
 * a deleted profile.
 */
profileId: number | null, 
/**
 * Arguments after the executable, as spawned. A command child's holds the
 * shell program it ran through first, then its arguments. A phone is told
 * none.
 */
argv: Array<string>, 
/**
 * The agent's own id for the conversation this session is having, or
 * null. Assigned at launch where the backend lets Floti pick it (Claude
 * Code's `--session-id`); a resumed session carries the id it resumed.
 */
conversationId: string | null, 
/**
 * The agent backend running it. Claude Code is `claude-code`.
 */
backend: BackendId, status: SessionStatus, 
/**
 * ISO 8601.
 */
startedAt: string, 
/**
 * ISO 8601, or null while running and for a lost session.
 */
endedAt: string | null, durationMs: number | null, 
/**
 * Null while running, and for a session whose exit code was never
 * observed. The code as the OS reports it, wrapped to a signed 32-bit
 * value: Windows' 0xC0000005 reads -1073741819, as PowerShell's
 * `$LASTEXITCODE` says.
 */
exitCode: number | null, 
/**
 * The session that started this one with an agent tool, as its row id,
 * or null for a session a person started. A child that outlived its
 * parent keeps naming it. Absent from a host before protocol 2.1, which
 * reads as null.
 */
parentId?: number | null, 
/**
 * What the parent is called on screen (its label, else its name), or
 * null for a session with no parent.
 */
parentName?: string | null, 
/**
 * The agent the session was started as (a lead, a worker, a reviewer),
 * or null for a session started as none: one a person started, and a
 * command child.
 */
agent?: string | null, 
/**
 * The command line a command child runs, as its parent gave it after
 * `--`, or null for every other session. A command child's exit code is
 * `exit_code`, once it has exited. Absent from a host before protocol
 * 2.1, which reads as null.
 */
command?: string | null, 
/**
 * Whether the host ended the session itself - a client's Stop or End, an
 * agent's stop, its parent ending, a quit that ends it - and not the
 * program, which exited on its own. Marked before the process exits, so
 * a finished child reads "Stopped" or "Done". Absent reads false, as it
 * does from a host before protocol 2.1.
 */
stopped?: boolean, 
/**
 * How the session ended: its program exited by itself, or who stopped
 * it. Set on every session that has exited; absent while it runs, for a
 * lost session, and from a host before protocol 2.2, which reads as not
 * known (`stopped` still says whether the host ended it).
 */
endedBy?: EndedBy, 
/**
 * Whether the host keeps this stopped child for its parent to resume:
 * its parent stopped it with `keep`, or a person stopped it. Clients
 * draw no child that has exited, kept or not. Cleared when the child is
 * resumed and when a client removes it (`session:remove`). Set only on a
 * child that has exited; absent reads false, as it does from a host
 * before protocol 2.2.
 */
kept?: boolean, 
/**
 * What this child last told the session that started it with
 * `agents_report`, until its next turn starts. Absent when it has told
 * nothing since, for a session with no parent, and from a host before
 * this field, which reads as none.
 */
lastReport?: ChildReport, 
/**
 * Whether this child was started to keep running when its parent ends.
 * Absent reads false, as it does for a session with no parent and from a
 * host before protocol 2.1.
 */
outlive?: boolean, 
/**
 * The permission mode the session was launched in, or absent for a
 * session launched with none and from a host before this field.
 */
permissionMode?: PermissionMode, 
/**
 * What the session was launched with beyond its agent, profile and
 * permission mode, which have fields of their own (protocol 2.3), as its
 * Details show it. Absent for a plain command line, a row written
 * before it, and from a host before 2.3.
 */
launchedAs?: LaunchedAs, 
/**
 * What the user's phones are told of the session. Absent for a command
 * child, which is told of to nobody, and from a host before protocol
 * 4.21.
 */
notify?: SessionNotifyLevel, 
/**
 * The session's lasting id: a word of its own, the same for every row its
 * work goes on in, through a crash, a resume and a cleared conversation.
 * No two sessions that run have the same. What belongs to a session is
 * kept under it (`panels:*`, `groups:*`). Absent for a command child and
 * from a host before protocol 4.31.
 */
thread?: string, };

export type SessionResizeRequest = { id: number, cols: number, rows: number, };

/**
 * What one hosted session is holding. "Could not look" is null and "nothing
 * there" is empty, and the two are never merged.
 */
export type SessionResources = { id: number, 
/**
 * The terminal's pid: the root of the tree.
 */
rootPid: number, 
/**
 * The tree under `rootPid`, root first then breadth-first, or null.
 */
processes: Array<SessionProcess> | null, 
/**
 * Whether `rootPid` was in the enumeration.
 */
rootSeen: boolean, ports: Array<SessionPort> | null, 
/**
 * How many processes in the tree would not give up a command line.
 */
opaque: number, 
/**
 * When the pass ran, epoch ms.
 */
atMs: number, };

export type SessionSizeRequest = { id: number, };

export type SessionSizeResult = { cols: number, rows: number, };

/**
 * How a hosted session ended, or that it has not.
 *
 * `lost` is a row that was still `running` when the process that owned it
 * went away: a crash, a kill, a power cut. Stamping an end time later would
 * invent a duration nobody measured.
 */
export type SessionStatus = "running" | "exited" | "lost";

/**
 * Which session's terminal a `session:data` stream carries.
 */
export type SessionStreamOpen = { id: number, 
/**
 * Watch only: the host takes no keys and no size from this stream, so
 * the session receives neither, while the stream still carries its
 * current screen and its live output. Absent reads false, as it does
 * from a client before protocol 2.1.
 */
watch?: boolean, 
/**
 * Tells the client of the terminal's size and place as they change, and
 * may take up from where it was (protocol 4.23). Absent, the stream is a
 * redraw and then output, with nothing told.
 */
follow?: TerminalFollow, };

export type SessionTakeSizeRequest = { hostSessionId: number, cols: number, rows: number, };

/**
 * One lost session to reopen, at the grid of the pane it goes back to.
 */
export type SessionToRestore = { id: number, cols: number, rows: number, 
/**
 * Reopen it without the agent it was started as (protocol 2.3): what a
 * person chose for a session whose agent the offer named a problem with.
 * Absent, its agent is composed again, and a file that cannot be loaded
 * refuses it.
 */
withoutAgent?: boolean, 
/**
 * Reopen it without the profile it was launched from (protocol 3.0):
 * what a person chose for a session whose profile the offer could not
 * read. Absent, a profile that cannot be read refuses it.
 */
withoutProfile?: boolean, };

export type SessionsOverview = { 
/**
 * Hosted first, then the rest; each group by start time, newest last.
 */
sessions: Array<LiveSession>, 
/**
 * When the records were read, epoch ms.
 */
readAtMs: number, };

export type SessionsWatchRequest = { 
/**
 * False means this client is not looking any more.
 */
watching: boolean, };

/**
 * What the user's phones are told of a session from now on. Added in 4.21.
 */
export type SetNotifyRequest = { 
/**
 * The session's row id.
 */
session: number, 
/**
 * Null follows the default.
 */
level: NotifyLevel | null, };

/**
 * One layer's value for a setting.
 */
export type SettingCandidate = { layer: SettingsLayerKind, file: string, 
/**
 * JSON encoding of the value.
 */
value: string, };

export type SettingsLayer = { kind: SettingsLayerKind, file: string, exists: boolean, 
/**
 * Leaf paths the layer defines.
 */
keys: number, 
/**
 * Set when the file is there but could not be parsed.
 */
error: string | null, };

export type SettingsLayerKind = "user" | "project" | "local";

/**
 * What setup found for each agent backend the host can run.
 */
export type SetupStatus = { backends: { [key in BackendId]?: BackendStatus }, };

/**
 * One thing the host shares, or could.
 */
export type Share = { source: ShareSource, scope: ShareScope, phase: SharePhase, 
/**
 * Where it opens, while it is shared; null otherwise.
 */
address: string | null, 
/**
 * Who asked for it, or null when it was shared by itself, or not at all.
 */
askedBy: ShareAsker | null, 
/**
 * Its public link, beside the one on the tailnet: null while nobody has
 * asked for one, and absent from a host before protocol 4.29, which
 * makes none.
 */
public?: PublicLink | null, };

/**
 * Who asked for a share.
 */
export type ShareAsker = "user" | "agent";

/**
 * How far a share is.
 */
export type SharePhase = "private" | "stopped" | "debugger" | "refused" | "starting" | "shared" | "failed";

/**
 * Who can open a share.
 */
export type ShareScope = "tailnet";

/**
 * What is shared.
 */
export type ShareSource = { "kind": "sessionPort", 
/**
 * The session's row id.
 */
session: number, port: number, };

/**
 * A name carried by more than one source, each under its own invocation.
 */
export type SharedName = { name: string, invocations: Array<string>, };

export type SharesAskRequest = { 
/**
 * The session's row id.
 */
session: number, port: number, 
/**
 * Whether to share it, or to stop.
 */
share: boolean, 
/**
 * Whether its public link is meant, or the one on the tailnet. Absent,
 * as from a client before protocol 4.29, a share is on the tailnet and a
 * stop ends both.
 */
public?: boolean, };

/**
 * What a host shares, and whether it can.
 */
export type SharesState = { 
/**
 * Whether the setting is on.
 */
on: boolean, 
/**
 * Why the host can share nothing, as one sentence, or null.
 */
problem: string | null, 
/**
 * Each server it shares or could, by source. Empty with the setting off
 * or a problem.
 */
shares: Array<Share>, 
/**
 * Each artifact that is shared, by its id. With the setting off, each one
 * that is shared again once it is on, its links `failed`. Absent when there
 * is none, and from a host before protocol 4.32.
 */
artifacts?: Array<ArtifactShare>, };

/**
 * A shipped agent, as the host would write it.
 */
export type ShippedAgent = { name: string, description: string, };

/**
 * A code as the host shows it. Never logged: its `Debug` says only when it
 * ends.
 */
export type ShownCode = { 
/**
 * The code as text, for pasting.
 */
text: string, 
/**
 * The same as a QR code: a row of modules each, from the top, `1` for a
 * dark module and `0` for a light one. The light margin around it is not
 * in them.
 */
rows: Array<string>, 
/**
 * When it stops working, by the host's clock, as RFC 3339 text.
 */
expiresAt: string, };

/**
 * The whole current state of a channel that carries state, sent first on
 * every subscription.
 */
export type Snapshot = { subscription: number, 
/**
 * The number of the last event this state includes. The next event is
 * `seq + 1`.
 */
seq: number, state: unknown, };

/**
 * How a sound's samples are written.
 */
export type SoundEncoding = "pcm16" | "imaAdpcm";

/**
 * The form a sound comes in. Hosts take 16 kHz with one channel, in either
 * encoding.
 */
export type SoundForm = { encoding: SoundEncoding, 
/**
 * Samples a second.
 */
rate: number, channels: number, };

/**
 * Text to render or highlight as the file at `path` would be. The text is
 * what is in the editor, which may not be on disk.
 */
export type SourceToRender = { path: string, source: string, };

/**
 * How one part stands.
 */
export type SpeechPart = { standing: SpeechStanding, 
/**
 * The bytes it needs downloaded, all told. 0 where it is not available.
 */
bytes: number, 
/**
 * How many of them are on the host's disk, on or off.
 */
here: number, 
/**
 * What there is to know beside its standing, as a sentence: why it is not
 * available, why it did nothing for the last text, or, while it is ready
 * with fewer bytes here than it needs, why its newer files did not come. A
 * host before protocol 4.46 sends none.
 */
note?: string, };

/**
 * What is turned on by itself.
 */
export type SpeechPartName = "speech" | "cleanup";

/**
 * Its `Debug` says how long the sound is, and nothing of it.
 */
export type SpeechSoundRequest = { id: number, sound: Uint8Array, };

export type SpeechStanding = { "kind": "unavailable" } | { "kind": "off" } | { "kind": "downloading" } | { "kind": "ready" } | { "kind": "failed", why: string, };

export type SpeechStartRequest = { form: SoundForm, };

export type SpeechStarted = { 
/**
 * The text's id, for the requests that go on with it.
 */
id: number, };

export type SpeechState = { speech: SpeechPart, 
/**
 * Null on a host where it is not turned on by itself, which cleans up
 * whatever it writes down, and on one that cannot.
 */
cleanup: SpeechPart | null, };

/**
 * What was said. Both are empty when nothing was. Its `Debug` says how long
 * they are, and nothing of them.
 */
export type SpeechText = { 
/**
 * What was said, with the user's own words and the names Floti knows. A
 * host before protocol 4.46 sends what the speech model wrote.
 */
heard: string, 
/**
 * As the user would have typed it: the one to use. The same as `heard`
 * where there was nothing to clean up.
 */
text: string, };

/**
 * Names a text this connection began.
 */
export type SpeechTextRequest = { id: number, };

export type SpeechTurnOffRequest = { part: SpeechPartName, 
/**
 * Whether what was downloaded for it goes too.
 */
remove: boolean, };

export type SpeechTurnOnRequest = { part: SpeechPartName, };

/**
 * A word voice typing writes the user's way, such as a name.
 */
export type SpeechWord = { word: string, 
/**
 * What the speech model writes for it, which is always replaced. What
 * only sounds like the word is found without it.
 */
heard: Array<string>, 
/**
 * What it is, in a few words, or null.
 */
what: string | null, };

/**
 * One notice standing on a host.
 */
export type StandingNotice = { 
/**
 * Names this notice for `notices:dismiss`; the host makes it, and it
 * stays the same while the notice stands.
 */
id: string, kind: NoticeKind, 
/**
 * The session the notice is under: the child's parent, or for a start
 * refused the parent that asked.
 */
parentId: number, 
/**
 * What the parent is called on screen.
 */
parentName: string, 
/**
 * The child a needs-you or error notice is about, or none for a refused
 * start.
 */
childId?: number | null, 
/**
 * What the parent calls the child, or none.
 */
childName?: string | null, 
/**
 * For needs you, what the child waits on (a permission prompt, a
 * question, a sign-in); for a limit or an error, its sentence.
 */
text: string, 
/**
 * ISO 8601: when the notice began.
 */
since: string, 
/**
 * Which limit refused a start. Only a limit notice has one.
 */
limit?: NoticeLimit | null, 
/**
 * For a starts limit, how many more starts Allow adds for this parent:
 * the starts setting's value.
 */
allowMore?: number | null, 
/**
 * What an error notice is about; none for any other kind. A host on 4.0
 * sent none, and an error notice without one ended in error.
 */
cause?: NoticeCause | null, };

/**
 * A new session with everything it is launched with, short of Floti's
 * agent tools, which the host registers for each launch itself.
 *
 * The composition starts from the saved profile `profile_id` names, or from
 * nothing. Each composition field that is set replaces the profile's; a null
 * one keeps it. The folder is always `cwd`, never the profile's root.
 */
export type StartSessionRequest = { 
/**
 * The folder the session runs in.
 */
cwd: string, 
/**
 * The discovered project this is, when it is one. Recorded, not used to
 * launch.
 */
projectPath: string | null, 
/**
 * Basis for the session's name, made unique against running sessions.
 */
name: string | null, 
/**
 * The agent backend to run, or null for the host's default.
 */
backend: BackendId | null, 
/**
 * The saved profile whose composition the session starts from, or null.
 */
profileId: number | null, 
/**
 * Project paths composed into the session as overlays.
 */
overlays: Array<string> | null, 
/**
 * Further folders the session may work in: a profile's access.
 */
extraFolders: Array<string> | null, model: string | null, effort: EffortLevel | null, 
/**
 * A named agent definition to run as.
 */
agent: string | null, permissionMode: PermissionMode | null, 
/**
 * Submitted as the session's first message.
 */
openingPrompt: string | null, 
/**
 * Initial grid, from the pane that will host it.
 */
cols: number, rows: number, };

export type StreamClose = { stream: number, 
/**
 * Why, when it did not end normally.
 */
reason: string | null, };

/**
 * More credit from a stream's receiver: the sender may send `bytes` more.
 */
export type StreamCredit = { stream: number, bytes: number, };

/**
 * Bytes on a stream, never more than the receiver's credit allows.
 */
export type StreamData = { stream: number, data: Uint8Array, };

/**
 * Open a byte stream on a stream channel. Each direction starts with
 * `DEFAULT_INITIAL_CREDIT` bytes of credit.
 */
export type StreamOpen = { 
/**
 * Chosen by the side that opens it.
 */
stream: number, channel: string, 
/**
 * What to open, typed by the channel.
 */
params: unknown, };

/**
 * Start receiving an event channel.
 */
export type Subscribe = { 
/**
 * Chosen by the client; every snapshot and event for it carries it.
 */
subscription: number, channel: string, 
/**
 * Which of a keyed channel's topics to follow, in the type the channel
 * declares: each is a subscription of its own, with its own snapshot and
 * numbers. Left out on every other channel.
 */
key?: unknown, };

/**
 * A subscription the host did not start, and why. Nothing is ever sent for
 * it; the client may subscribe again under the same number.
 */
export type SubscriptionError = { 
/**
 * The subscription it refuses.
 */
subscription: number, 
/**
 * The channel the subscription named, as it named it.
 */
channel: string, code: ErrorCode, message: string, };

/**
 * Names a link in one session's list. Added in 4.44.
 */
export type TakeLinkRequest = { hostSessionId: number, 
/**
 * The link's `id`.
 */
id: string, };

/**
 * One row of the template picker.
 */
export type TemplateChoice = { 
/**
 * The folder name, and what a workspace records. `starter` for Starter,
 * the built-in template.
 */
id: string, label: string, description: string | null, 
/**
 * `order:` from `template.yaml`; null sorts last.
 */
order: number | null, 
/**
 * Starter, the built-in template, which has no folder behind it.
 */
builtIn: boolean, };

export type TemplateDeleteResult = { ok: boolean, 
/**
 * The template that is gone, or null when nothing was removed.
 */
template: string | null, problems: Array<string>, };

export type TemplateDetail = { id: string, dir: string, label: string, description: string, 
/**
 * Whether there is a `template.yaml` at all; absent is legal.
 */
hasManifest: boolean, 
/**
 * Everything but `template.yaml`, by path.
 */
files: Array<TemplateFile>, fileCount: number, totalBytes: number, 
/**
 * The newest modification time in the tree.
 */
modifiedAtMs: Millis, problems: Array<string>, };

/**
 * One file in a template, and what a workspace would receive it as.
 */
export type TemplateFile = { 
/**
 * Relative to the template folder, forward-slashed.
 */
relPath: string, 
/**
 * The path a new workspace gets; empty when the file is not written.
 */
target: string, size: number, mtimeMs: Millis, 
/**
 * A `.tpl`, whose placeholders are filled in on the way out.
 */
substituted: boolean, 
/**
 * A link, which is refused. Listed so the author can see why.
 */
link: boolean, };

/**
 * One file inside a template.
 */
export type TemplateFileRequest = { template: string, path: string, };

export type TemplateImportResult = { ok: boolean, 
/**
 * Targets that did not exist before, relative to the template.
 */
created: Array<string>, 
/**
 * Targets that did, and were replaced.
 */
replaced: Array<string>, problems: Array<string>, };

export type TemplateListing = { templates: Array<TemplateChoice>, 
/**
 * Where the user's templates live.
 */
dir: string, 
/**
 * One sentence per template that could not be read.
 */
problems: Array<string>, };

export type TemplateMetadataRequest = { template: string, label: string, description: string, };

/**
 * What a new workspace's "What gets written" lists.
 */
export type TemplatePreview = { template: string, 
/**
 * The manifest first, then everything else by path.
 */
entries: Array<string>, 
/**
 * The sentence under the list.
 */
note: string, problems: Array<string>, };

export type TemplatePreviewRequest = { template: string, mode: WorkspaceMode | null, };

/**
 * A template, by id.
 */
export type TemplateRef = { template: string, };

export type TemplateWriteResult = { ok: boolean, 
/**
 * The template's id afterwards, or null when nothing was written.
 */
template: string | null, 
/**
 * What went wrong, as sentences.
 */
problems: Array<string>, };

/**
 * The next `bytes` bytes of a followed stream, which bring the client's
 * terminal to where the program's is. A fill ends whatever an earlier one
 * began, its history included.
 */
export type TerminalFill = { kind: TerminalFillKind, bytes: number, };

export type TerminalFillKind = "whole" | "screen" | "missed";

/**
 * How a client follows a session's or plain terminal's stream: it is sent a
 * `terminalState` first, and again whenever the size changes or which client
 * answers the program does (protocol 4.23). A host before it ignores this,
 * and sends no `terminalState`.
 */
export type TerminalFollow = { 
/**
 * Where the terminal the client kept stands. The host sends only what it
 * missed when it holds all of it and the size has not changed since, and
 * a full redraw otherwise. Left out by a client whose terminal is not
 * whole: a fill or a history cut short, or another size than the last
 * one told.
 */
from?: TerminalPosition, 
/**
 * Sends the visible screen before the history, where there is a full
 * redraw to send. Absent reads false.
 */
screenFirst?: boolean, };

/**
 * A piece of what draws a followed terminal whole, as it was at the `screen`
 * fill before it: it comes between the live output, and counts against the
 * stream's credit as `streamData` does. Drawn in a second terminal of that
 * fill's size, with everything the stream brought after the fill applied to
 * it, it takes the place of the first.
 */
export type TerminalHistory = { stream: number, data: Uint8Array, 
/**
 * Whether this is the last piece.
 */
last: boolean, };

/**
 * The device a plain terminal was opened from.
 */
export type TerminalOpener = { 
/**
 * Its key's fingerprint, as `welcome.device` gives each connection its
 * own.
 */
fingerprint: string, 
/**
 * The name it went by when it opened the terminal.
 */
name: string, 
/**
 * Whether it is a phone. What a phone opened runs until it is closed or
 * its shell exits; what a computer opened also ends when that computer's
 * Floti quits and ends its sessions.
 */
phone: boolean, };

/**
 * A place in a terminal's output, for a client that follows it (protocol
 * 4.23): what `follow.from` takes the stream up from.
 */
export type TerminalPosition = { 
/**
 * Names one host process's hold of the terminal. It means nothing else,
 * and is another after the host restarts.
 */
run: string, 
/**
 * How much the program had written there, in bytes. A size change moves
 * it as well, so a client takes the offset each `terminalState` gives and
 * adds only the bytes it has applied since.
 */
offset: number, };

/**
 * What a program in a plain terminal reports about itself. Added in 4.25.
 */
export type TerminalReport = { activity: SessionActivity, 
/**
 * How far a `busy` program says it is, 0 to 100. Absent where it does
 * not say.
 */
progress?: number, 
/**
 * What a `waiting` program waits on, as a session's
 * [`SessionActivityState::waiting_for`] says it. Null otherwise.
 */
waitingFor: string | null, 
/**
 * The program's own message for an `error`, at most 200 characters.
 * Null otherwise.
 */
message: string | null, 
/**
 * When its state last changed, epoch ms.
 */
sinceMs: number, };

/**
 * Where a followed terminal stands, sent in order with its stream's data: it
 * holds for the bytes after it. Sent first on the stream, whenever the
 * terminal's size or `answers` changes, and when a client that fell behind is
 * caught up. Only a stream opened with `follow` has any (protocol 4.23).
 */
export type TerminalState = { stream: number, 
/**
 * Where the terminal is now, or once `fill` has been applied.
 */
position: TerminalPosition, cols: number, rows: number, 
/**
 * Whether this client's terminal is the one that answers what the program
 * asks of its terminal (its cursor, its colours, what it is). Only what
 * comes live is to be answered, never what a fill or a history holds.
 */
answers: boolean, 
/**
 * What the next bytes are when they are not the program's next output.
 */
fill?: TerminalFill, };

/**
 * The versions of a backend this host was tested against, inclusive.
 */
export type TestedRange = { min: string, max: string, };

/**
 * One timing. Added in 4.51.
 */
export type Timing = { "kind": "connection" } & ConnectionTiming | { "kind": "opening" } & OpeningTiming;

/**
 * The kind of network a phone is on. Added in 4.51.
 */
export type TimingNetwork = "wifi" | "mobile" | "other" | "unknown";

/**
 * How the host was reached. Added in 4.51.
 */
export type TimingWay = "direct" | "relayed" | "ssh" | "unknown";

/**
 * One entry of an agent's to-do list. Added in 4.18.
 */
export type TodoItem = { 
/**
 * On one line, at most 200 characters.
 */
text: string, state: TodoState, };

/**
 * Where a to-do stands.
 */
export type TodoState = "pending" | "now" | "done";

/**
 * What a tool answered.
 */
export type ToolOutput = { 
/**
 * Its first 16 KB.
 */
text: string, 
/**
 * Whether there was more than `text` holds.
 */
truncated: boolean, };

/**
 * Where a tool call stands.
 */
export type ToolState = "running" | "done" | "failed";

export type UnrestoredSession = { id: number, name: string, 
/**
 * Why it could not be reopened, as a sentence.
 */
reason: string, };

export type Unsubscribe = { subscription: number, };

/**
 * Where a `floti update` the host started has got to.
 */
export type UpdateProgress = { 
/**
 * The last line it said, as a sentence.
 */
line: string, 
/**
 * Whether everything is downloaded and checked and it waits for the
 * desktop app to quit, to replace it.
 */
waitingForApp: boolean, };

/**
 * Which side has to be updated for two versions to talk.
 */
export type UpdateSide = "client" | "host";

/**
 * What the host knows about updates now.
 */
export type UpdateState = { 
/**
 * The floti this host runs.
 */
running: string, 
/**
 * The channel it follows: `stable` unless `floti update --channel`
 * chose another.
 */
channel: string, 
/**
 * Why this host neither checks nor updates; null when it does.
 */
unavailable: UpdateUnavailable | null, 
/**
 * The channel's newest version, as the last check that read the
 * manifest found it; null when none has.
 */
newest: string | null, 
/**
 * When that check read the manifest, by the host's clock, as RFC 3339
 * text; null when none has.
 */
checkedAt: string | null, 
/**
 * Why the last check failed, as one sentence; null when it did not, or
 * none has run since the host started.
 */
failed: string | null, 
/**
 * Whether a check runs now.
 */
checking: boolean, 
/**
 * The `floti update` this host started, while it runs.
 */
installing: UpdateProgress | null, 
/**
 * Why the last `floti update` this host started failed, as the line it
 * ended with; null when it did not, until the next one starts.
 */
installFailed: string | null, };

/**
 * Why a host neither checks for updates nor updates anything.
 */
export type UpdateUnavailable = "readOnly" | "notStandalone";

/**
 * The two windows a limit is measured over.
 */
export type UsageGroup = "session" | "weekly";

/**
 * One plan limit, after every field has been checked.
 */
export type UsageLimit = { 
/**
 * The provider's name for it, such as `session` or `weekly_all`.
 */
kind: string, group: UsageGroup, 
/**
 * 0 to 100 as the provider reported it. Not rounded, not derived.
 */
percent: number, severity: UsageSeverity, 
/**
 * Epoch ms, or null when the provider sent no reset time.
 */
resetsAtMs: number | null, 
/**
 * The model a scoped limit applies to, or null.
 */
scope: string | null, 
/**
 * Whether this is the limit currently binding.
 */
isActive: boolean, };

export type UsageProblem = { kind: UsageProblemKind, 
/**
 * One sentence.
 */
detail: string, };

/**
 * Why there is no number to show. Every one of these paints nothing.
 */
export type UsageProblemKind = "no-file" | "unreadable" | "not-json" | "missing-key" | "unrecognised" | "stale" | "rolled-over";

/**
 * The provider's own judgement of how close a limit is.
 */
export type UsageSeverity = "normal" | "warning" | "critical";

/**
 * One backend's usage reading.
 */
export type UsageSnapshot = { 
/**
 * The backend this measures, such as `claude-code`.
 */
backend: BackendId, 
/**
 * The file it came from, so the number is traceable.
 */
file: string, 
/**
 * When the agent last had these figures from its provider, epoch ms.
 */
fetchedAtMs: number | null, limits: Array<UsageLimit>, 
/**
 * Set exactly when `limits` is empty and something was wrong.
 */
problem: UsageProblem | null, 
/**
 * The estimated-dollars half, or null where it has not been built.
 */
spend: UsageSpend | null, };

/**
 * Estimated spend, always an estimate and labelled as one.
 */
export type UsageSpend = { 
/**
 * The session window, aligned with the session limit's reset.
 */
session: UsageWindowCost, 
/**
 * Local midnight to now.
 */
today: UsageWindowCost, 
/**
 * A rolling 7 days.
 */
week: UsageWindowCost, 
/**
 * Version of the price table, such as `2026-08-10`.
 */
pricedAt: string, 
/**
 * Models seen with no entry in the price table.
 */
unpricedModels: Array<string>, 
/**
 * How long the last incremental pass took, in ms.
 */
indexMs: number, };

/**
 * The four token classes, priced separately.
 */
export type UsageTokens = { input: number, output: number, cacheWrite: number, cacheRead: number, };

export type UsageWindowCost = { tokens: UsageTokens, 
/**
 * US dollars, estimated from the price table.
 */
dollars: number, 
/**
 * Assistant messages the figure is a sum over.
 */
messages: number, };

/**
 * The host's answer to an accepted `hello`.
 */
export type Welcome = { 
/**
 * The version this connection speaks.
 */
protocol: ProtocolVersion, 
/**
 * The host program's own version, such as "0.4.1".
 */
hostVersion: string, 
/**
 * The capabilities the host accepted: those the client declared that
 * the host knows.
 */
capabilities: Array<Capability>, 
/**
 * Every backend the host can run, with the features it declares.
 */
backends: Array<BackendDescriptor>, 
/**
 * Whether this connection reached the host from another computer,
 * through `floti connect`.
 */
away?: boolean, 
/**
 * The fingerprint of the device this connection proved, as
 * `devices:attached` names it, so a client can tell its own row.
 */
device?: string, 
/**
 * The name the user knows the host's computer by, such as "Build box".
 */
computer?: string, };

export type WikilinkRequest = { scopePath: string, target: string, 
/**
 * The artifact the link was clicked in, which `[[index]]` prefers to
 * resolve beside.
 */
from: string, };

export type WikilinkTarget = { 
/**
 * The file, or null when nothing matches.
 */
path: string | null, };

export type Workspace = { path: string, name: string, 
/**
 * From its manifest when present: `workspace.yaml`, else `harness.yaml`.
 */
template: string | null, version: string | null, 
/**
 * The projects found under `repos/`.
 */
repoPaths: Array<string>, };

/**
 * A new workspace, or a folder of repositories turned into one.
 */
export type WorkspaceMode = "new" | "convert";

/**
 * A part of a workspace: what a profile's workspace can give a session besides
 * its folder.
 *
 * Two are portable, written to reach every full backend: instructions and
 * the skills in `.agents/skills`. Every other part is one agent's own, kept
 * in that agent's folder and passed to that agent alone.
 */
export type WorkspacePart = "instructions" | "skills" | "commands" | "subagents" | "workflows" | "claudeSkills" | "codex" | "pi" | "agentsPlugins";

/**
 * How a backend takes a workspace, declared before a launch so a client can
 * say what an agent will and will not get.
 *
 * The default is a plain session's: the folder and nothing else, because Floti
 * cannot know where an unknown CLI reads. Every part in [`WorkspacePart::ALL`]
 * is in exactly one of `takes` and `cannot_take`.
 */
export type WorkspaceSupport = { 
/**
 * The instruction file names it reads, such as `CLAUDE.md` and
 * `AGENTS.md`, in the order it reads them.
 */
instructionFiles: Array<string>, 
/**
 * The parts that reach it.
 */
takes: Array<WorkspacePart>, 
/**
 * The parts it has no equivalent for. A launch names each one of these a
 * workspace holds.
 */
cannotTake: Array<WorkspacePart>, 
/**
 * What it keeps in a project, each a path from the project's folder,
 * a folder's ending in `/`, in the order a project page lists them
 * (`.claude/`, `CLAUDE.md`, `.claude/settings.json`). One at the
 * folder's top level marks a folder as a project. Empty for a backend
 * that keeps nothing there, and from a host before protocol 4.11.
 */
projectFiles?: Array<string>, };

/**
 * The session that worked in a worktree.
 */
export type WorktreeChild = { 
/**
 * The child's name; a session a person started has its own name.
 */
name: string, 
/**
 * The name of the session that started it; null for a session a person
 * started, or when that session's record is gone.
 */
parent: string | null, 
/**
 * Whether it is running now.
 */
running: boolean, };

/**
 * What removing a worktree came to.
 */
export type WorktreeRemoval = { removed: boolean, 
/**
 * Why it was not removed, as a sentence; null when it was.
 */
refusal: string | null, };

/**
 * A project whose agent worktrees are asked for.
 */
export type WorktreesProject = { 
/**
 * The project's folder, as the host knows it.
 */
project: string, };

/**
 * A whole text to write under an agent's name.
 */
export type WriteAgentRequest = { name: string, text: string, 
/**
 * The hash `agents:read` gave the text was based on, or null for an
 * agent the client believes has no file: a file there now is a
 * conflict. For a rename, the hash of the file it renames.
 */
expectedHash: string | null, 
/**
 * The agent this one is renamed from: its file goes once `name`'s is
 * written, and its text is kept first. A file already called `name` is
 * never written over by a rename.
 */
renameFrom: string | null, };

export type WriteConfigRequest = { 
/**
 * The scope's base folder, recorded on the snapshot.
 */
scopePath: string, path: string, content: string, 
/**
 * The hash the editor's content came from, or null for a file it knows
 * does not exist yet. A mismatch stops the write.
 */
expectedHash: string | null, reason: ConfigWriteReason, };

export type WriteConfigResult = { ok: boolean, 
/**
 * The file after the write, or as it stands when the write was refused.
 */
file: ConfigFileContent, 
/**
 * The snapshot taken first, or null when nothing was written.
 */
snapshotId: number | null, 
/**
 * The bytes were already what was asked for.
 */
unchanged: boolean, 
/**
 * Set when the file on disk is not what the editor was based on.
 */
conflict: WriteConflict | null, 
/**
 * Set when the write was refused for another reason.
 */
error: string | null, };

/**
 * The file on disk is not what the editor was based on.
 */
export type WriteConflict = { onDiskHash: string, onDiskContent: string, mtimeMs: Millis, };

export type WslKeepAwakeRequest = { 
/**
 * The distro's name, as `wsl.exe --list` gives it.
 */
distro: string, 
/**
 * floti's full path inside the distro, for a login whose `PATH` does
 * not have it; absent for `floti` on that `PATH`.
 */
floti?: string, };

/** Every request channel: what it takes, what it answers and the capability it needs. */
export interface RequestChannels {
  "agentBrowser:answer": { request: AgentBrowserToolAnswer; response: null; capability: "browser" };
  "agentDesktop:answer": { request: AgentDesktopToolAnswer; response: null; capability: "desktop" };
  "agentPlugin:answer": { request: AgentPluginToolAnswer; response: null; capability: null };
  "agentPlugin:offer": { request: AgentPluginServers; response: null; capability: null };
  "agents:addShipped": { request: AgentName; response: AgentChange; capability: null };
  "agents:connectProvider": { request: ConnectProviderRequest; response: ProviderConnect; capability: null };
  "agents:delete": { request: DeleteAgentRequest; response: AgentChange; capability: null };
  "agents:list": { request: null; response: AgentsListing; capability: null };
  "agents:read": { request: AgentName; response: AgentFile; capability: null };
  "agents:render": { request: AgentInstructions; response: RenderedMarkdown; capability: null };
  "agents:restore": { request: AgentName; response: AgentChange; capability: null };
  "agents:write": { request: WriteAgentRequest; response: AgentChange; capability: null };
  "app:info": { request: null; response: AppInfo; capability: null };
  "archive:conversation": { request: HistorySessionRef; response: ArchivedConversation | null; capability: null };
  "archive:stats": { request: null; response: ArchiveStats; capability: null };
  "artifacts:delete": { request: ArtifactDeleteRequest; response: null; capability: null };
  "artifacts:file": { request: ArtifactFileRequest; response: ArtifactFile; capability: null };
  "artifacts:files": { request: ArtifactVersionRequest; response: ArtifactFiles; capability: null };
  "artifacts:picture": { request: ArtifactPictureRequest; response: ArtifactPictureAnswer; capability: null };
  "artifacts:restore": { request: ArtifactRestoreRequest; response: null; capability: null };
  "artifacts:share": { request: ArtifactShareRequest; response: null; capability: null };
  "artifacts:versions": { request: ArtifactVersionsRequest; response: ArtifactVersions; capability: null };
  "carry:conversations": { request: CarriedConversations; response: CarriedConversationsMerged; capability: null };
  "carry:finish": { request: null; response: CarryStatus; capability: null };
  "carry:missing": { request: CarrySessionIds; response: CarrySessionIds; capability: null };
  "carry:names": { request: CarriedSessionNames; response: CarryMerged; capability: null };
  "carry:status": { request: null; response: CarryStatus; capability: null };
  "carry:usage": { request: CarriedUsageRows; response: CarryMerged; capability: null };
  "client:used": { request: null; response: null; capability: null };
  "config:effective": { request: EffectiveViewRequest; response: EffectiveView; capability: null };
  "config:scopes": { request: null; response: Array<ConfigScope>; capability: null };
  "config:tree": { request: ConfigScopeRef; response: ConfigTree; capability: null };
  "content:artifact": { request: ScopedFile; response: ArtifactLink; capability: "files" };
  "content:artifactBytes": { request: ArtifactBytesRequest; response: ArtifactBytes; capability: "files" };
  "content:document": { request: ScopedFile; response: ContentDocument; capability: "files" };
  "content:render": { request: ContentRenderRequest; response: RenderedMarkdown; capability: "files" };
  "content:restore": { request: RestoreSnapshotRequest; response: WriteConfigResult; capability: "files" };
  "content:scopes": { request: null; response: Array<ContentScope>; capability: "files" };
  "content:search": { request: ContentSearchRequest; response: ContentSearchResult; capability: "files" };
  "content:snapshots": { request: ScopedFile; response: Array<ConfigSnapshotMeta>; capability: "files" };
  "content:wikilink": { request: WikilinkRequest; response: WikilinkTarget; capability: "files" };
  "content:write": { request: WriteConfigRequest; response: WriteConfigResult; capability: "files" };
  "conversation:before": { request: ConversationBeforeRequest; response: ConversationPage; capability: null };
  "conversation:picture": { request: ConversationPictureRequest; response: PicturePiece; capability: null };
  "devices:disconnect": { request: DisconnectDevice; response: null; capability: null };
  "discovery:cached": { request: null; response: Array<CachedProject>; capability: null };
  "discovery:scan": { request: ScanRequest; response: DiscoveryResult; capability: null };
  "editor:highlight": { request: SourceToRender; response: EditorHighlight; capability: null };
  "files:dir": { request: FilesDirRequest; response: ContentDirListing; capability: "files" };
  "files:list": { request: FilesRoot; response: FileListing; capability: "files" };
  "files:read": { request: FilesPathRequest; response: FileView; capability: "files" };
  "files:status": { request: FilesRoot; response: FilesStatus; capability: "files" };
  "files:watch": { request: FilesWatchRequest; response: null; capability: "files" };
  "git:refresh": { request: null; response: { [key in string]?: GitState | null }; capability: null };
  "groups:add": { request: GroupAddRequest; response: KeptGroup; capability: null };
  "groups:order": { request: GroupOrderRequest; response: null; capability: null };
  "groups:remove": { request: GroupRequest; response: null; capability: null };
  "groups:rename": { request: GroupRenameRequest; response: null; capability: null };
  "history:projects": { request: null; response: Array<HistoryProject>; capability: null };
  "history:prompts": { request: HistorySessionRef; response: Array<HistoryPrompt>; capability: null };
  "history:refresh": { request: null; response: HistorySummary; capability: null };
  "history:rename": { request: RenameHistorySessionRequest; response: HistorySession | null; capability: null };
  "history:resume": { request: ResumeSessionRequest; response: ResumedSession; capability: null };
  "history:sessions": { request: HistoryQuery; response: HistoryPage; capability: null };
  "history:summary": { request: null; response: HistorySummary; capability: null };
  "host:deviceSessions": { request: null; response: Array<DeviceSession>; capability: null };
  "host:ping": { request: null; response: null; capability: null };
  "host:quit": { request: HostQuitRequest; response: null; capability: null };
  "host:stop": { request: HostStopRequest; response: null; capability: null };
  "localModels:download": { request: null; response: null; capability: null };
  "localModels:look": { request: null; response: null; capability: null };
  "localModels:removeProgram": { request: null; response: null; capability: null };
  "localModels:setOptions": { request: LocalModelSetOptionsRequest; response: null; capability: null };
  "localModels:stopDownload": { request: null; response: null; capability: null };
  "localModels:unload": { request: LocalModelRequest; response: null; capability: null };
  "notices:allowMore": { request: AllowMoreStartsRequest; response: AllowMoreStartsResult; capability: null };
  "notices:dismiss": { request: DismissNoticeRequest; response: null; capability: null };
  "panels:add": { request: PanelAddRequest; response: KeptPanel; capability: null };
  "panels:keep": { request: PanelRequest; response: null; capability: null };
  "panels:order": { request: PanelOrderRequest; response: null; capability: null };
  "panels:remove": { request: PanelRequest; response: null; capability: null };
  "phones:code": { request: null; response: ShownCode; capability: null };
  "phones:codeEnd": { request: null; response: null; capability: null };
  "phones:remove": { request: RemovePhone; response: null; capability: null };
  "piSetup:change": { request: PiSettingsPatch; response: PiSetupWrote; capability: null };
  "piSetup:get": { request: null; response: PiSetup; capability: null };
  "piSetup:probe": { request: PiProbeRequest; response: PiProbed; capability: null };
  "piSetup:providers": { request: null; response: Array<PiProvider>; capability: null };
  "piSetup:removeServer": { request: PiServerNamed; response: PiSetupWrote; capability: null };
  "piSetup:run": { request: PiRunRequest; response: PiRan; capability: null };
  "piSetup:saveServer": { request: PiServerDraft; response: PiSetupWrote; capability: null };
  "piSetup:undo": { request: PiUndo; response: PiSetup; capability: null };
  "plugins:add": { request: PluginAddRequest; response: PluginAddResult; capability: null };
  "plugins:answer": { request: PluginAnswerRequest; response: null; capability: "pluginPages" };
  "plugins:call": { request: PluginCallRequest; response: PluginCallOutcome; capability: "pluginPages" };
  "plugins:cancel": { request: PluginCancelRequest; response: null; capability: "pluginPages" };
  "plugins:command": { request: PluginCommandRequest; response: null; capability: null };
  "plugins:file": { request: PluginFileRequest; response: PluginFile; capability: "pluginPages" };
  "plugins:files": { request: PluginFilesRequest; response: PluginFiles; capability: "pluginPages" };
  "plugins:list": { request: null; response: Array<PluginInfo>; capability: null };
  "plugins:log": { request: PluginPathRequest; response: Array<PluginLogLine>; capability: null };
  "plugins:metrics": { request: null; response: Array<PluginMetrics>; capability: null };
  "plugins:ownSecrets": { request: PluginPathRequest; response: Array<string>; capability: null };
  "plugins:reload": { request: PluginPathRequest; response: Array<PluginInfo>; capability: null };
  "plugins:remove": { request: PluginRemoveRequest; response: Array<PluginInfo>; capability: null };
  "plugins:session": { request: PluginSessionAnswer; response: SessionRecord | null; capability: null };
  "plugins:setEnabled": { request: PluginSwitchRequest; response: Array<PluginInfo>; capability: null };
  "plugins:setSetting": { request: PluginSetSettingRequest; response: Array<PluginInfo>; capability: null };
  "plugins:setTools": { request: PluginSwitchRequest; response: Array<PluginInfo>; capability: null };
  "profile:delete": { request: ProfileRef; response: ProfileDeleted; capability: null };
  "profile:export": { request: ProfileRef; response: ProfileDocument; capability: null };
  "profile:import": { request: ProfileDocument; response: ImportProfileResult; capability: null };
  "profile:launch": { request: LaunchProfileRequest; response: LaunchedProfile; capability: null };
  "profile:list": { request: null; response: Array<Profile>; capability: null };
  "profile:pin": { request: PinProfilesRequest; response: Array<Profile>; capability: null };
  "profile:restore": { request: Profile; response: SaveProfileResult; capability: null };
  "profile:save": { request: SaveProfileRequest; response: SaveProfileResult; capability: null };
  "pterm:checkShell": { request: PtermCheckShellRequest; response: CheckedShell; capability: null };
  "pterm:close": { request: PtermCloseRequest; response: null; capability: "terminal" };
  "pterm:giveSize": { request: PtermGiveSizeRequest; response: null; capability: "terminal" };
  "pterm:open": { request: PtermOpenRequest; response: PtermOpened; capability: "terminal" };
  "pterm:resize": { request: PtermResizeRequest; response: null; capability: "terminal" };
  "pterm:shells": { request: null; response: Array<DetectedShell>; capability: null };
  "pterm:takeSize": { request: PtermTakeSizeRequest; response: null; capability: "terminal" };
  "push:register": { request: PushRegistration; response: null; capability: null };
  "push:unregister": { request: null; response: null; capability: null };
  "roots:accept": { request: RootPath; response: Array<string>; capability: null };
  "roots:remove": { request: RootPath; response: Array<string>; capability: null };
  "roots:suggest": { request: null; response: Array<string>; capability: null };
  "route:newAddress": { request: null; response: RouteState; capability: null };
  "secrets:list": { request: null; response: SecretsState; capability: null };
  "secrets:remove": { request: SecretRemoveRequest; response: SecretsState; capability: null };
  "secrets:save": { request: SecretInput; response: SecretsState; capability: null };
  "session:answerPrompt": { request: AnswerPromptRequest; response: AnsweredPrompt; capability: "terminal" };
  "session:cancelQueued": { request: CancelQueuedRequest; response: CancelledMessage; capability: "terminal" };
  "session:close": { request: CloseSessionRequest; response: CloseSessionResult; capability: null };
  "session:commands": { request: HostSessionKey; response: Array<SessionCommand>; capability: null };
  "session:confirmed": { request: SessionConfirmAnswer; response: null; capability: null };
  "session:crashed": { request: null; response: Array<SessionRecord>; capability: null };
  "session:endings": { request: SessionEndingsRequest; response: Array<SessionEnding>; capability: null };
  "session:enqueue": { request: EnqueueMessageRequest; response: EnqueuedMessage; capability: "terminal" };
  "session:fileEdits": { request: FileEditsRequest; response: FileEditsPage; capability: null };
  "session:focus": { request: SessionFocusRequest; response: null; capability: null };
  "session:giveSize": { request: SessionGiveSizeRequest; response: null; capability: "terminal" };
  "session:interrupt": { request: SessionInterruptRequest; response: InterruptedSession; capability: "terminal" };
  "session:lastLines": { request: SessionLastLinesRequest; response: SessionLastLinesResult; capability: null };
  "session:launch": { request: LaunchSessionRequest; response: LaunchedSession; capability: null };
  "session:list": { request: null; response: Array<SessionRecord>; capability: null };
  "session:notTaken": { request: NotTakenRequest; response: Array<WorkspacePart>; capability: null };
  "session:openBackground": { request: OpenBackgroundRequest; response: SessionRecord; capability: null };
  "session:picture": { request: SessionPictureRequest; response: ReceivedPicture; capability: "terminal" };
  "session:remove": { request: RemoveSessionsRequest; response: RemovedSessions; capability: null };
  "session:rename": { request: RenameSessionRequest; response: SessionRecord; capability: null };
  "session:resize": { request: SessionResizeRequest; response: null; capability: "terminal" };
  "session:restorable": { request: null; response: RestoreOffer | null; capability: null };
  "session:restore": { request: RestoreSessionsRequest; response: RestoreSessionsResult; capability: null };
  "session:sendNow": { request: SendNowRequest; response: SentNow; capability: "terminal" };
  "session:setNotify": { request: SetNotifyRequest; response: SessionRecord; capability: null };
  "session:size": { request: SessionSizeRequest; response: SessionSizeResult; capability: null };
  "session:start": { request: StartSessionRequest; response: SessionRecord; capability: null };
  "session:stopBackground": { request: BackgroundSessionRequest; response: null; capability: null };
  "session:takeLink": { request: TakeLinkRequest; response: null; capability: null };
  "session:takeSize": { request: SessionTakeSizeRequest; response: null; capability: "terminal" };
  "sessions:watch": { request: SessionsWatchRequest; response: null; capability: null };
  "settings:read": { request: null; response: HostSettings; capability: null };
  "settings:write": { request: HostSettingsPatch; response: HostSettings; capability: null };
  "setup:complete": { request: null; response: HostSettings; capability: null };
  "setup:locateBackend": { request: LocateBackendRequest; response: BackendStatus; capability: null };
  "setup:status": { request: null; response: SetupStatus; capability: null };
  "shares:ask": { request: SharesAskRequest; response: null; capability: null };
  "speech:cancel": { request: SpeechTextRequest; response: null; capability: null };
  "speech:finish": { request: SpeechTextRequest; response: SpeechText; capability: null };
  "speech:sound": { request: SpeechSoundRequest; response: null; capability: null };
  "speech:start": { request: SpeechStartRequest; response: SpeechStarted; capability: null };
  "speech:turnOff": { request: SpeechTurnOffRequest; response: null; capability: null };
  "speech:turnOn": { request: SpeechTurnOnRequest; response: null; capability: null };
  "template:create": { request: CreateTemplateRequest; response: TemplateWriteResult; capability: null };
  "template:delete": { request: TemplateRef; response: TemplateDeleteResult; capability: null };
  "template:detail": { request: TemplateRef; response: TemplateDetail; capability: null };
  "template:folderPreview": { request: FolderTemplateRequest; response: FolderTemplatePreview; capability: null };
  "template:fromFolder": { request: SaveFolderAsTemplateRequest; response: SaveFolderAsTemplateResult; capability: null };
  "template:import": { request: ImportIntoTemplateRequest; response: TemplateImportResult; capability: null };
  "template:list": { request: null; response: TemplateListing; capability: null };
  "template:metadata": { request: TemplateMetadataRequest; response: TemplateWriteResult; capability: null };
  "template:preview": { request: TemplatePreviewRequest; response: TemplatePreview; capability: null };
  "template:rename": { request: RenameTemplateRequest; response: TemplateWriteResult; capability: null };
  "template:substitute": { request: TemplateFileRequest; response: TemplateWriteResult; capability: null };
  "timings:add": { request: Array<SentTiming>; response: boolean; capability: null };
  "timings:wanted": { request: null; response: boolean; capability: null };
  "update:appStays": { request: null; response: null; capability: null };
  "update:check": { request: null; response: UpdateState; capability: null };
  "update:install": { request: null; response: null; capability: null };
  "usage:read": { request: null; response: Array<UsageSnapshot>; capability: null };
  "workspace:create": { request: CreateWorkspaceRequest; response: CreateWorkspaceOutcome; capability: null };
  "worktrees:list": { request: WorktreesProject; response: AgentWorktrees; capability: null };
  "worktrees:remove": { request: RemoveWorktreeRequest; response: WorktreeRemoval; capability: null };
  "wsl:keepAwake": { request: WslKeepAwakeRequest; response: null; capability: null };
}

/** Every event channel: its events, its snapshot (null when it carries no state), the key a subscription names on a keyed one, and the capability it needs. */
export interface EventChannels {
  "agentBrowser:call": { event: AgentBrowserToolCall; snapshot: null; capability: "browser" };
  "agentDesktop:call": { event: AgentDesktopToolCall; snapshot: null; capability: "desktop" };
  "agentPlugin:call": { event: AgentPluginToolCall; snapshot: null; capability: null };
  "agentPlugin:cancel": { event: AgentPluginCallCancel; snapshot: null; capability: null };
  "agents:changed": { event: AgentsChange; snapshot: null; capability: null };
  "archive:changed": { event: ArchiveStats; snapshot: ArchiveStats; capability: null };
  "artifacts:list": { event: KeptArtifacts; snapshot: KeptArtifacts; capability: null };
  "devices:attached": { event: AttachedDevices; snapshot: AttachedDevices; capability: null };
  "discovery:updated": { event: DiscoveryResult; snapshot: DiscoveryResult | null; capability: null };
  "files:changed": { event: FilesChange; snapshot: null; capability: "files" };
  "git:updated": { event: { [key in string]?: GitState | null }; snapshot: { [key in string]?: GitState | null }; capability: null };
  "groups:list": { event: KeptGroups; snapshot: KeptGroups; capability: null };
  "history:changed": { event: HistorySummary; snapshot: HistorySummary; capability: null };
  "localModels:status": { event: LocalModelsState; snapshot: LocalModelsState; capability: null };
  "notices:changed": { event: Array<StandingNotice>; snapshot: Array<StandingNotice>; capability: null };
  "panels:list": { event: KeptPanels; snapshot: KeptPanels; capability: null };
  "phones:state": { event: Array<AddedPhone>; snapshot: Array<AddedPhone>; capability: null };
  "piSetup:changed": { event: null; snapshot: null; capability: null };
  "plugins:changed": { event: Array<PluginInfo>; snapshot: Array<PluginInfo>; capability: null };
  "plugins:deliver": { event: PluginDelivery; snapshot: null; capability: "pluginPages" };
  "plugins:ui": { event: PluginUiRequest; snapshot: null; capability: "pluginPages" };
  "profiles:changed": { event: Array<Profile>; snapshot: Array<Profile>; capability: null };
  "pterm:exit": { event: PtermExited; snapshot: null; capability: "terminal" };
  "pterm:list": { event: Array<PlainTerminal>; snapshot: Array<PlainTerminal>; capability: "terminal" };
  "route:state": { event: RouteState; snapshot: RouteState; capability: null };
  "scan:status": { event: ScanStatus; snapshot: ScanStatus; capability: null };
  "secrets:changed": { event: SecretsState; snapshot: SecretsState; capability: null };
  "session:activate": { event: SessionActivation; snapshot: null; capability: null };
  "session:activity": { event: Array<SessionActivityState>; snapshot: Array<SessionActivityState>; capability: null };
  "session:changes": { event: ChangedFilesEvent; snapshot: ChangedFiles; key: HostSessionKey; capability: null };
  "session:confirm": { event: SessionConfirmRequest; snapshot: null; capability: null };
  "session:conversation": { event: ConversationEvent; snapshot: ConversationSnapshot; key: HostSessionKey; capability: null };
  "session:exit": { event: SessionRecord; snapshot: null; capability: null };
  "session:links": { event: PluginLinksEvent; snapshot: PluginLinks; key: HostSessionKey; capability: null };
  "session:messages": { event: Array<ClientMessage>; snapshot: Array<ClientMessage>; key: HostSessionKey; capability: null };
  "session:notify": { event: SessionRecord; snapshot: null; capability: null };
  "session:tasks": { event: BackgroundTasks; snapshot: BackgroundTasks; key: HostSessionKey; capability: null };
  "sessions:overview": { event: SessionsOverview; snapshot: SessionsOverview; capability: null };
  "sessions:resources": { event: Array<SessionResources>; snapshot: Array<SessionResources>; capability: null };
  "settings:changed": { event: HostSettings; snapshot: HostSettings; capability: null };
  "shares:state": { event: SharesState; snapshot: SharesState; capability: null };
  "speech:status": { event: SpeechState; snapshot: SpeechState; capability: null };
  "update:state": { event: UpdateState; snapshot: UpdateState; capability: null };
  "usage:changed": { event: Array<UsageSnapshot>; snapshot: Array<UsageSnapshot>; capability: null };
}

/** Every stream channel: what opening it names and the capability it needs. Its data is bytes. */
export interface StreamChannels {
  "pterm:data": { open: PtermStreamOpen; capability: "terminal" };
  "session:data": { open: SessionStreamOpen; capability: "terminal" };
  "sessions:port": { open: SessionPortOpen; capability: null };
}

/** Every channel, by name. */
export const CHANNELS = [
  { name: "agentBrowser:answer", kind: "request", capability: "browser" },
  { name: "agentBrowser:call", kind: "event", capability: "browser" },
  { name: "agentDesktop:answer", kind: "request", capability: "desktop" },
  { name: "agentDesktop:call", kind: "event", capability: "desktop" },
  { name: "agentPlugin:answer", kind: "request", capability: null },
  { name: "agentPlugin:call", kind: "event", capability: null },
  { name: "agentPlugin:cancel", kind: "event", capability: null },
  { name: "agentPlugin:offer", kind: "request", capability: null },
  { name: "agents:addShipped", kind: "request", capability: null },
  { name: "agents:changed", kind: "event", capability: null },
  { name: "agents:connectProvider", kind: "request", capability: null },
  { name: "agents:delete", kind: "request", capability: null },
  { name: "agents:list", kind: "request", capability: null },
  { name: "agents:read", kind: "request", capability: null },
  { name: "agents:render", kind: "request", capability: null },
  { name: "agents:restore", kind: "request", capability: null },
  { name: "agents:write", kind: "request", capability: null },
  { name: "app:info", kind: "request", capability: null },
  { name: "archive:changed", kind: "event", capability: null },
  { name: "archive:conversation", kind: "request", capability: null },
  { name: "archive:stats", kind: "request", capability: null },
  { name: "artifacts:delete", kind: "request", capability: null },
  { name: "artifacts:file", kind: "request", capability: null },
  { name: "artifacts:files", kind: "request", capability: null },
  { name: "artifacts:list", kind: "event", capability: null },
  { name: "artifacts:picture", kind: "request", capability: null },
  { name: "artifacts:restore", kind: "request", capability: null },
  { name: "artifacts:share", kind: "request", capability: null },
  { name: "artifacts:versions", kind: "request", capability: null },
  { name: "carry:conversations", kind: "request", capability: null },
  { name: "carry:finish", kind: "request", capability: null },
  { name: "carry:missing", kind: "request", capability: null },
  { name: "carry:names", kind: "request", capability: null },
  { name: "carry:status", kind: "request", capability: null },
  { name: "carry:usage", kind: "request", capability: null },
  { name: "client:used", kind: "request", capability: null },
  { name: "config:effective", kind: "request", capability: null },
  { name: "config:scopes", kind: "request", capability: null },
  { name: "config:tree", kind: "request", capability: null },
  { name: "content:artifact", kind: "request", capability: "files" },
  { name: "content:artifactBytes", kind: "request", capability: "files" },
  { name: "content:document", kind: "request", capability: "files" },
  { name: "content:render", kind: "request", capability: "files" },
  { name: "content:restore", kind: "request", capability: "files" },
  { name: "content:scopes", kind: "request", capability: "files" },
  { name: "content:search", kind: "request", capability: "files" },
  { name: "content:snapshots", kind: "request", capability: "files" },
  { name: "content:wikilink", kind: "request", capability: "files" },
  { name: "content:write", kind: "request", capability: "files" },
  { name: "conversation:before", kind: "request", capability: null },
  { name: "conversation:picture", kind: "request", capability: null },
  { name: "devices:attached", kind: "event", capability: null },
  { name: "devices:disconnect", kind: "request", capability: null },
  { name: "discovery:cached", kind: "request", capability: null },
  { name: "discovery:scan", kind: "request", capability: null },
  { name: "discovery:updated", kind: "event", capability: null },
  { name: "editor:highlight", kind: "request", capability: null },
  { name: "files:changed", kind: "event", capability: "files" },
  { name: "files:dir", kind: "request", capability: "files" },
  { name: "files:list", kind: "request", capability: "files" },
  { name: "files:read", kind: "request", capability: "files" },
  { name: "files:status", kind: "request", capability: "files" },
  { name: "files:watch", kind: "request", capability: "files" },
  { name: "git:refresh", kind: "request", capability: null },
  { name: "git:updated", kind: "event", capability: null },
  { name: "groups:add", kind: "request", capability: null },
  { name: "groups:list", kind: "event", capability: null },
  { name: "groups:order", kind: "request", capability: null },
  { name: "groups:remove", kind: "request", capability: null },
  { name: "groups:rename", kind: "request", capability: null },
  { name: "history:changed", kind: "event", capability: null },
  { name: "history:projects", kind: "request", capability: null },
  { name: "history:prompts", kind: "request", capability: null },
  { name: "history:refresh", kind: "request", capability: null },
  { name: "history:rename", kind: "request", capability: null },
  { name: "history:resume", kind: "request", capability: null },
  { name: "history:sessions", kind: "request", capability: null },
  { name: "history:summary", kind: "request", capability: null },
  { name: "host:deviceSessions", kind: "request", capability: null },
  { name: "host:ping", kind: "request", capability: null },
  { name: "host:quit", kind: "request", capability: null },
  { name: "host:stop", kind: "request", capability: null },
  { name: "localModels:download", kind: "request", capability: null },
  { name: "localModels:look", kind: "request", capability: null },
  { name: "localModels:removeProgram", kind: "request", capability: null },
  { name: "localModels:setOptions", kind: "request", capability: null },
  { name: "localModels:status", kind: "event", capability: null },
  { name: "localModels:stopDownload", kind: "request", capability: null },
  { name: "localModels:unload", kind: "request", capability: null },
  { name: "notices:allowMore", kind: "request", capability: null },
  { name: "notices:changed", kind: "event", capability: null },
  { name: "notices:dismiss", kind: "request", capability: null },
  { name: "panels:add", kind: "request", capability: null },
  { name: "panels:keep", kind: "request", capability: null },
  { name: "panels:list", kind: "event", capability: null },
  { name: "panels:order", kind: "request", capability: null },
  { name: "panels:remove", kind: "request", capability: null },
  { name: "phones:code", kind: "request", capability: null },
  { name: "phones:codeEnd", kind: "request", capability: null },
  { name: "phones:remove", kind: "request", capability: null },
  { name: "phones:state", kind: "event", capability: null },
  { name: "piSetup:change", kind: "request", capability: null },
  { name: "piSetup:changed", kind: "event", capability: null },
  { name: "piSetup:get", kind: "request", capability: null },
  { name: "piSetup:probe", kind: "request", capability: null },
  { name: "piSetup:providers", kind: "request", capability: null },
  { name: "piSetup:removeServer", kind: "request", capability: null },
  { name: "piSetup:run", kind: "request", capability: null },
  { name: "piSetup:saveServer", kind: "request", capability: null },
  { name: "piSetup:undo", kind: "request", capability: null },
  { name: "plugins:add", kind: "request", capability: null },
  { name: "plugins:answer", kind: "request", capability: "pluginPages" },
  { name: "plugins:call", kind: "request", capability: "pluginPages" },
  { name: "plugins:cancel", kind: "request", capability: "pluginPages" },
  { name: "plugins:changed", kind: "event", capability: null },
  { name: "plugins:command", kind: "request", capability: null },
  { name: "plugins:deliver", kind: "event", capability: "pluginPages" },
  { name: "plugins:file", kind: "request", capability: "pluginPages" },
  { name: "plugins:files", kind: "request", capability: "pluginPages" },
  { name: "plugins:list", kind: "request", capability: null },
  { name: "plugins:log", kind: "request", capability: null },
  { name: "plugins:metrics", kind: "request", capability: null },
  { name: "plugins:ownSecrets", kind: "request", capability: null },
  { name: "plugins:reload", kind: "request", capability: null },
  { name: "plugins:remove", kind: "request", capability: null },
  { name: "plugins:session", kind: "request", capability: null },
  { name: "plugins:setEnabled", kind: "request", capability: null },
  { name: "plugins:setSetting", kind: "request", capability: null },
  { name: "plugins:setTools", kind: "request", capability: null },
  { name: "plugins:ui", kind: "event", capability: "pluginPages" },
  { name: "profile:delete", kind: "request", capability: null },
  { name: "profile:export", kind: "request", capability: null },
  { name: "profile:import", kind: "request", capability: null },
  { name: "profile:launch", kind: "request", capability: null },
  { name: "profile:list", kind: "request", capability: null },
  { name: "profile:pin", kind: "request", capability: null },
  { name: "profile:restore", kind: "request", capability: null },
  { name: "profile:save", kind: "request", capability: null },
  { name: "profiles:changed", kind: "event", capability: null },
  { name: "pterm:checkShell", kind: "request", capability: null },
  { name: "pterm:close", kind: "request", capability: "terminal" },
  { name: "pterm:data", kind: "stream", capability: "terminal" },
  { name: "pterm:exit", kind: "event", capability: "terminal" },
  { name: "pterm:giveSize", kind: "request", capability: "terminal" },
  { name: "pterm:list", kind: "event", capability: "terminal" },
  { name: "pterm:open", kind: "request", capability: "terminal" },
  { name: "pterm:resize", kind: "request", capability: "terminal" },
  { name: "pterm:shells", kind: "request", capability: null },
  { name: "pterm:takeSize", kind: "request", capability: "terminal" },
  { name: "push:register", kind: "request", capability: null },
  { name: "push:unregister", kind: "request", capability: null },
  { name: "roots:accept", kind: "request", capability: null },
  { name: "roots:remove", kind: "request", capability: null },
  { name: "roots:suggest", kind: "request", capability: null },
  { name: "route:newAddress", kind: "request", capability: null },
  { name: "route:state", kind: "event", capability: null },
  { name: "scan:status", kind: "event", capability: null },
  { name: "secrets:changed", kind: "event", capability: null },
  { name: "secrets:list", kind: "request", capability: null },
  { name: "secrets:remove", kind: "request", capability: null },
  { name: "secrets:save", kind: "request", capability: null },
  { name: "session:activate", kind: "event", capability: null },
  { name: "session:activity", kind: "event", capability: null },
  { name: "session:answerPrompt", kind: "request", capability: "terminal" },
  { name: "session:cancelQueued", kind: "request", capability: "terminal" },
  { name: "session:changes", kind: "event", capability: null },
  { name: "session:close", kind: "request", capability: null },
  { name: "session:commands", kind: "request", capability: null },
  { name: "session:confirm", kind: "event", capability: null },
  { name: "session:confirmed", kind: "request", capability: null },
  { name: "session:conversation", kind: "event", capability: null },
  { name: "session:crashed", kind: "request", capability: null },
  { name: "session:data", kind: "stream", capability: "terminal" },
  { name: "session:endings", kind: "request", capability: null },
  { name: "session:enqueue", kind: "request", capability: "terminal" },
  { name: "session:exit", kind: "event", capability: null },
  { name: "session:fileEdits", kind: "request", capability: null },
  { name: "session:focus", kind: "request", capability: null },
  { name: "session:giveSize", kind: "request", capability: "terminal" },
  { name: "session:interrupt", kind: "request", capability: "terminal" },
  { name: "session:lastLines", kind: "request", capability: null },
  { name: "session:launch", kind: "request", capability: null },
  { name: "session:links", kind: "event", capability: null },
  { name: "session:list", kind: "request", capability: null },
  { name: "session:messages", kind: "event", capability: null },
  { name: "session:notTaken", kind: "request", capability: null },
  { name: "session:notify", kind: "event", capability: null },
  { name: "session:openBackground", kind: "request", capability: null },
  { name: "session:picture", kind: "request", capability: "terminal" },
  { name: "session:remove", kind: "request", capability: null },
  { name: "session:rename", kind: "request", capability: null },
  { name: "session:resize", kind: "request", capability: "terminal" },
  { name: "session:restorable", kind: "request", capability: null },
  { name: "session:restore", kind: "request", capability: null },
  { name: "session:sendNow", kind: "request", capability: "terminal" },
  { name: "session:setNotify", kind: "request", capability: null },
  { name: "session:size", kind: "request", capability: null },
  { name: "session:start", kind: "request", capability: null },
  { name: "session:stopBackground", kind: "request", capability: null },
  { name: "session:takeLink", kind: "request", capability: null },
  { name: "session:takeSize", kind: "request", capability: "terminal" },
  { name: "session:tasks", kind: "event", capability: null },
  { name: "sessions:overview", kind: "event", capability: null },
  { name: "sessions:port", kind: "stream", capability: null },
  { name: "sessions:resources", kind: "event", capability: null },
  { name: "sessions:watch", kind: "request", capability: null },
  { name: "settings:changed", kind: "event", capability: null },
  { name: "settings:read", kind: "request", capability: null },
  { name: "settings:write", kind: "request", capability: null },
  { name: "setup:complete", kind: "request", capability: null },
  { name: "setup:locateBackend", kind: "request", capability: null },
  { name: "setup:status", kind: "request", capability: null },
  { name: "shares:ask", kind: "request", capability: null },
  { name: "shares:state", kind: "event", capability: null },
  { name: "speech:cancel", kind: "request", capability: null },
  { name: "speech:finish", kind: "request", capability: null },
  { name: "speech:sound", kind: "request", capability: null },
  { name: "speech:start", kind: "request", capability: null },
  { name: "speech:status", kind: "event", capability: null },
  { name: "speech:turnOff", kind: "request", capability: null },
  { name: "speech:turnOn", kind: "request", capability: null },
  { name: "template:create", kind: "request", capability: null },
  { name: "template:delete", kind: "request", capability: null },
  { name: "template:detail", kind: "request", capability: null },
  { name: "template:folderPreview", kind: "request", capability: null },
  { name: "template:fromFolder", kind: "request", capability: null },
  { name: "template:import", kind: "request", capability: null },
  { name: "template:list", kind: "request", capability: null },
  { name: "template:metadata", kind: "request", capability: null },
  { name: "template:preview", kind: "request", capability: null },
  { name: "template:rename", kind: "request", capability: null },
  { name: "template:substitute", kind: "request", capability: null },
  { name: "timings:add", kind: "request", capability: null },
  { name: "timings:wanted", kind: "request", capability: null },
  { name: "update:appStays", kind: "request", capability: null },
  { name: "update:check", kind: "request", capability: null },
  { name: "update:install", kind: "request", capability: null },
  { name: "update:state", kind: "event", capability: null },
  { name: "usage:changed", kind: "event", capability: null },
  { name: "usage:read", kind: "request", capability: null },
  { name: "workspace:create", kind: "request", capability: null },
  { name: "worktrees:list", kind: "request", capability: null },
  { name: "worktrees:remove", kind: "request", capability: null },
  { name: "wsl:keepAwake", kind: "request", capability: null },
] as const;

/** A channel, or a family written `family:*`, that stays out of the protocol, with why. */
export interface OutsideEntry {
  readonly channels: string;
  readonly reason: string;
}

/** Channels that belong to the client: they act on its window, its machine or its own diagnostics. */
export const CLIENT_ONLY: readonly OutsideEntry[] = [
  { channels: "browser:*", reason: "the browser pane and its sign-ins live in the client; agent browser tools reach it over agentBrowser:*" },
  { channels: "clipboard:*", reason: "the clipboard of the client's machine" },
  { channels: "shell:*", reason: "opens a file or a link on the client's machine" },
  { channels: "path:*", reason: "native file and folder pickers; the channel that needs the choice takes the path" },
  { channels: "theme:*", reason: "the theme of the client's window" },
  { channels: "themes:*", reason: "theme files the client's window draws with" },
  { channels: "power:resumed", reason: "the client's own computer woke or unlocked its screen, and its window draws its terminals again" },
  { channels: "window:used", reason: "the client's main process telling its window that the user is at it; the window tells each host on client:used" },
  { channels: "window:unsaved", reason: "whether text typed in the client's window is not saved yet, which its main process looks at before it quits for floti update or floti restart" },
  { channels: "window:keysRest", reason: "when the user last pressed a key in the client's windows, which only its main process sees" },
  { channels: "panelKeys:*", reason: "the key for the panels and the ones after it, which the client's main process takes before what has the keyboard in its window sees them" },
  { channels: "speechKey:*", reason: "the key that is held to talk, which the client's main process hears the same way" },
  { channels: "panelWindow:*", reason: "a panel in a window of its own on the client's screens, which the client's main process opens for its window" },
  { channels: "textMenu:*", reason: "a right click on text in the client's own window: its main process hears what is misspelled and which commands apply, and does what the window's menu chose" },
  { channels: "plugins:theme", reason: "the theme plugin pages see is the theme of the window framing them" },
  { channels: "files:editor", reason: "names the editor installed on the client's machine" },
  { channels: "files:openInEditor", reason: "opens a file in the editor on the client's machine" },
  { channels: "roots:add", reason: "opens the client's folder picker; the folder it chose arrives on roots:accept" },
  { channels: "renderer:ready", reason: "the desktop window telling its own main process it has painted" },
  { channels: "term:*", reason: "the desktop's single-terminal spike page, never a hosted session" },
  { channels: "pty:*", reason: "the desktop's single-terminal spike page's input" },
  { channels: "probe:*", reason: "the desktop's terminal fidelity diagnostics" },
  { channels: "content:artifactConsole", reason: "a line from an HTML artifact's frame, which the client renders" },
  { channels: "hostLink:*", reason: "a Floti page's own connection to the host, whose protocol frames the desktop's main process pipes to a bridge and never reads" },
  { channels: "remoteHosts:*", reason: "where each host on another computer stands with this device: connected, retrying, its key changed since the client pinned it, or its transport's last line, which the client's main process learns from its own links to those hosts and tells only its own window; and adding one, which the client's main process does by connecting to it through the user's own ssh or command, after reading the Host names of this computer's ssh config" },
  { channels: "forwards:*", reason: "a port a session on another computer listens on, forwarded to the client's own loopback: the client's main process listens there and carries each connection to that host on a sessions:port stream" },
  { channels: "ownSettings:*", reason: "the settings the client keeps for itself: its window, theme, terminal and browser preferences, the programs it picked, which its main process tells the host, and its panels' places, which are kept per device and never reach the host" },
  { channels: "walkthrough:*", reason: "the client's own guided first run: its main process closes the setup window and opens the shell, or opens the setup window again, and keeps the step in the client's own settings" },
  { channels: "ownApp:info", reason: "the client's own build, data folder and runtime versions" },
  { channels: "ownLog:*", reason: "the client's own log, which its main process writes on its machine beside the host's; a session reads it with desktop_log, which the client's window answers over agentDesktop:*" },
  { channels: "artifactView:*", reason: "a picture of the part of the client's own window that shows an artifact's page, taken by its main process; the window sends the host what it took over artifacts:picture" },
  { channels: "ownArrangements:*", reason: "where the panels of each session stand on this device, which its main process keeps in desktop.db and only the client's window reads" },
  { channels: "ownData:*", reason: "where the copy of the client's own database into the host stands: only the client's main process reads that database, and it sends the rows over carry:*" },
  { channels: "profileDialog:*", reason: "the client's own dialogs for exporting and importing a profile, and the file it writes or reads on its machine; the profile itself is the host's" },
  { channels: "windowSessions:*", reason: "what the client's main process keeps of its sessions for its window: the OS notification for an exit nobody saw, the question before it quits with sessions running, the count before it stops the host, what restarting this PC's host for an update ends and the restart itself, which the client's main process sends in place of a hello through a bridge of its own, and the pane layout its last run saved; every client sees every session, and which have a tab is each device's own" },
];

/** Whether `name` is this entry's channel or in its family. */
export function outsideCovers(entry: OutsideEntry, name: string): boolean {
  return entry.channels.endsWith("*") ? name.startsWith(entry.channels.slice(0, -1)) : name === entry.channels;
}

/** Whether a client-only entry covers `name`. */
export function isClientOnly(name: string): boolean {
  return CLIENT_ONLY.some((entry) => outsideCovers(entry, name));
}
