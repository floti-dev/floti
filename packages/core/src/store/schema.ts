import { sql } from 'drizzle-orm'
import {
  type AnySQLiteColumn,
  blob,
  index,
  integer,
  primaryKey,
  sqliteTable,
  text,
  uniqueIndex
} from 'drizzle-orm/sqlite-core'
import type { PiOptions } from '../piOptions'

/**
 * `profiles` and `config_snapshots` are not read by any surface yet - they exist
 * so that profiles and the versions taken later start from a
 * migrated schema rather than a schema change on a database that already holds
 * a user's data.
 */

const now = sql`(strftime('%Y-%m-%dT%H:%M:%fZ','now'))`

/**
 * A saved launch composition: cwd, overlays, access dirs, model flags. Stored
 * as JSON columns rather than join tables - a profile is edited and launched
 * whole, never queried by its parts, and YAML export (SPEC 3) is a straight
 * serialisation of this row.
 */
export const profiles = sqliteTable(
  'profiles',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    name: text('name').notNull(),
    root: text('root').notNull(),
    /** JSON array of project paths composed via `--plugin-dir`. */
    overlays: text('overlays', { mode: 'json' }).$type<string[]>().notNull().default([]),
    /** JSON array of paths passed to `--add-dir`. */
    access: text('access', { mode: 'json' }).$type<string[]>().notNull().default([]),
    /**
     * JSON object of the model each backend runs it with, by backend id
     * (`{"codex":"gpt-6.3"}`). A launch takes its own backend's entry only.
     */
    models: text('models', { mode: 'json' }).$type<Record<string, string>>().notNull().default({}),
    /** JSON object of the effort each backend runs it with, by backend id. */
    efforts: text('efforts', { mode: 'json' }).$type<Record<string, string>>().notNull().default({}),
    permissionMode: text('permission_mode'),
    agent: text('agent'),
    /** JSON array of MCP server names. */
    mcp: text('mcp', { mode: 'json' }).$type<string[]>().notNull().default([]),
    openingPrompt: text('opening_prompt'),
    /** Launcher ordering; null means unpinned. */
    pinnedOrder: integer('pinned_order'),
    /**
     * Whether this profile's sessions can start agents of their own. Null
     * follows the host's "Let sessions start agents" setting; 0 turns the
     * agents tools off for the sessions started from this profile. There is no
     * 1: a profile cannot turn them on against the setting, so the column
     * holds only the one choice a profile makes.
     */
    sessionAgents: integer('session_agents', { mode: 'boolean' }),
    /**
     * Whether this profile's sessions run with Remote Control under their own
     * names. Null is off; 1 is on, and a session started from it gives its
     * children Remote Control too.
     */
    remoteControl: integer('remote_control', { mode: 'boolean' }),
    /**
     * The agent backend its sessions run on, by the host's id
     * (`claude-code`). Null is the launcher's default, Claude Code.
     */
    backend: text('backend'),
    /** JSON object of Pi's own options for its launches (`PiOptions`). Null is none. */
    pi: text('pi', { mode: 'json' }).$type<PiOptions>(),
    createdAt: text('created_at').notNull().default(now),
    updatedAt: text('updated_at').notNull().default(now)
  },
  (t) => [uniqueIndex('profiles_name_unique').on(t.name)]
)

/**
 * Every project discovery has ever seen. Cached so the launcher paints before
 * the first scan finishes, and so a project that has gone missing can be shown
 * as missing rather than silently vanishing.
 */
export const projects = sqliteTable(
  'projects',
  {
    path: text('path').primaryKey(),
    name: text('name').notNull(),
    kind: text('kind', { enum: ['workspace', 'repo', 'folder'] }).notNull(),
    workspacePath: text('workspace_path'),
    /**
     * `template:` from the workspace manifest, for a `kind: 'workspace'` row only.
     *
     * Provenance rather than behaviour: nothing reads it back to decide
     * anything, and a workspace is free to stop resembling the template it came
     * from the moment it exists. It is here because the launcher paints from
     * this cache before the first scan lands, and a fact that the cache drops
     * is a fact that flickers on every start.
     */
    template: text('template'),
    hasClaudeDir: integer('has_claude_dir', { mode: 'boolean' }).notNull().default(false),
    /** JSON `ClaudeInventory`. */
    inventory: text('inventory', { mode: 'json' }).notNull(),
    /** JSON `GitState`, or null for a directory that is not a repo. */
    git: text('git', { mode: 'json' }),
    lastSeenAt: text('last_seen_at').notNull().default(now)
  },
  (t) => [index('projects_workspace_idx').on(t.workspacePath)]
)

/**
 * A copy of a config file taken immediately before Floti overwrites it.
 * Content is stored inline: `.claude` files are small, and a snapshot that
 * depends on the file still being on disk is not a snapshot.
 */
export const configSnapshots = sqliteTable(
  'config_snapshots',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    /** Project the file belongs to; not a foreign key, so a snapshot outlives
     * the project row if the directory is removed. */
    projectPath: text('project_path').notNull(),
    /** Path relative to the project root, e.g. `.claude/settings.json`. */
    filePath: text('file_path').notNull(),
    content: text('content').notNull(),
    /** sha256 of `content`, so an unchanged write can skip a row. */
    contentHash: text('content_hash').notNull(),
    /** What caused the snapshot: `edit`, `import`, `revert`. */
    reason: text('reason').notNull(),
    createdAt: text('created_at').notNull().default(now)
  },
  (t) => [index('config_snapshots_file_idx').on(t.projectPath, t.filePath, t.createdAt)]
)

/**
 * Every hosted `claude` process Floti has spawned, with how it ended.
 *
 * Written on spawn rather than on exit: a row that exists only once a process
 * has terminated cannot answer "what is running right now", and it loses the
 * session entirely if the app dies first. The cost is that a crash leaves rows
 * claiming to be running, which the next launch reconciles to `lost`.
 */
export const sessions = sqliteTable(
  'sessions',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    /** Passed to the CLI as `-n`; what `/resume` shows later. */
    name: text('name').notNull(),
    /**
     * What Floti calls this session on screen. Null means "no label, use `name`".
     *
     * A SECOND COLUMN, AND THE DIVERGENCE IS THE POINT. `name` was handed to a
     * process that is already running - it is in that session's argv, it is what
     * Claude Code's own `/resume` list prints, and rewriting it here would make
     * this table disagree with a fact about a spawned process that nothing can
     * go back and change. So a rename writes here and `name` is never touched.
     *
     * The consequence is deliberate and one-directional: a session the user
     * renamed to "PR review" is still `dev 2` in `/resume`. That is the honest
     * shape. Floti's label is Floti's own name for a conversation, `/resume`'s row
     * is Claude Code's, and the alternative - passing a rename back to the CLI -
     * is not available for a process that was spawned an hour ago, so the only
     * way to keep the two identical would be to refuse to rename at all.
     *
     * Nothing derives this from what the session printed (CLAUDE.md "Floti
     * renders nothing for a live session"): it is null until a person types
     * a name.
     */
    label: text('label'),
    /**
     * What the session is doing, in its agent's own words: one line of at most
     * 60 characters the agent set with the host's `session_title` tool (or
     * `floti session title`), shown beside the name. Only the Floti host
     * writes it. A label wins over it on screen, and a session that resumes a
     * conversation starts with the title its last row had.
     */
    title: text('title'),
    /**
     * What the user's phones are told of the session (`NotifyLevel`), or null
     * while nobody chose that and it follows the host's `notifyDefault`. Only
     * the Floti host writes it, and a session that resumes a conversation
     * starts with what its last row had.
     */
    notifyLevel: text('notify_level'),
    cwd: text('cwd').notNull(),
    /**
     * The git branch `cwd` was on **when this session was spawned**, or null for
     * a cwd that is not a repository, is on a detached HEAD, or could not be
     * read.
     *
     * A column rather than a lookup through `project_path`, because a working
     * tree has one branch at a time and the whole question this answers is how
     * two sessions *in that same tree* differ. Deriving it live would paint the
     * same subtitle on both of them the moment the branch moved, which is the
     * case the subtitle exists for. See `readGitBranch`'s call site in
     * `main/sessions.ts` for why it is captured and not followed.
     */
    branch: text('branch'),
    /** Path of the discovered project, or null for a cwd chosen another way. */
    projectPath: text('project_path'),
    /** The profile this was launched from. Deliberately not a foreign key - a
     * session row is history, and deleting a profile does not unmake it. */
    profileId: integer('profile_id'),
    /** JSON array of the argv after the executable. */
    argv: text('argv', { mode: 'json' }).$type<string[]>().notNull().default([]),
    /**
     * The Claude Code conversation id, **assigned by Floti at launch** through
     * `--session-id` rather than discovered afterwards.
     *
     * A column rather than something derived from `argv`, which already carries
     * the flag: parsing a string this repository wrote, to recover a value it
     * had in hand at the moment it wrote it, is a second parser with a second
     * way to be wrong.
     *
     * Nullable, and null is a real answer in three cases - a row from before
     * this column existed, a CLI with no `--session-id` flag, and a resume of a
     * conversation whose id the history index did not have. All three mean "no
     * durable join to the conversation", which the reader treats as a fact
     * rather than an error.
     *
     * **Not unique, deliberately.** `/clear` gives a live process a new
     * conversation id under the same pid, so this records the id a session
     * *started* as; two rows sharing one is not a state to refuse at the
     * database. What is never reused is the id passed at launch - the CLI
     * refuses a uuid that already exists outright.
     */
    claudeSessionId: text('claude_session_id'),
    /**
     * The conversation the registry last reported this session having, when
     * that is not the one it started as.
     *
     * `claudeSessionId` is what the session was launched into and stays that:
     * a `/clear` gives the same process a new conversation id, measured on
     * 2.1.238, and the old one is a different conversation. Restoring after a
     * crash has to reopen the one somebody was in, so the activity poller writes
     * the live id here as it moves. Null means it never moved.
     */
    lastClaudeSessionId: text('last_claude_session_id'),
    /**
     * The `--permission-mode` it was launched with, or null for none.
     *
     * A column for the reason `claudeSessionId` is one: the launch had the value
     * in hand, and recovering it from `argv` would be a second parser of a
     * string this repository wrote. Restoring after a crash reopens a
     * conversation in the mode it had, which the launcher may have chosen
     * against its profile's. A row from before this column reads null, which
     * reopens it asking first - the safe direction to be wrong in.
     */
    permissionMode: text('permission_mode'),
    /**
     * The agent backend the session ran on (`claude-code`, `shell`), as the
     * Floti host records it on spawn, so a restore reopens the conversation
     * through the backend that holds it.
     *
     * Null for a row this app wrote, or one written before the column existed.
     * This app runs only Claude Code, and before the column only Claude Code
     * recorded a conversation id, so a reader takes null as Claude Code.
     */
    backend: text('backend'),
    /**
     * The agent tools the Floti host gave this launch, as JSON: the loopback
     * port it was told, the SHA-256 of its token (never the token) and the
     * families granted. A host that starts while the session keeper still
     * runs the session binds that port again and accepts the token by its
     * hash, so a session that outlived a crashed host keeps its tools.
     *
     * Null for a launch given none, and for every row this app writes.
     */
    agentTools: text('agent_tools'),
    /**
     * The session that started this one with an agent tool, or null for a
     * session a person started. The row stays when the parent's does not: a
     * child that outlives its parent keeps naming it, and a row deleted from
     * history leaves its children as top-level sessions.
     */
    parentSessionId: integer('parent_session_id').references((): AnySQLiteColumn => sessions.id, {
      onDelete: 'set null'
    }),
    /**
     * The agent's conversation id of the parent when this was started, so a
     * child that outlived its parent is found again when that conversation is
     * resumed: the resumed session is a new row, and the conversation is what
     * names it. Null when the parent had no conversation id or this has no
     * parent.
     */
    parentConversationId: text('parent_conversation_id'),
    /**
     * What the parent calls this child: unique among the parent's children,
     * taken from the agent by default (`reviewer`, `reviewer-2`). Null for a
     * session with no parent.
     */
    childName: text('child_name'),
    /**
     * The agent it was started as (`reviewer`, `worker`, `lead`), or null for
     * none. The column was `role` before agents were called agents; the
     * migration that renamed it kept every row's value.
     */
    agent: text('agent'),
    /**
     * The command line a command child runs, as its parent gave it after `--`,
     * or null for every other session. The child's exit code is the row's
     * `exit_code`.
     */
    command: text('command'),
    /** Whether it keeps running when its parent ends. */
    outlive: integer('outlive', { mode: 'boolean' }).notNull().default(false),
    /** Whether it may start children of its own (the second generation). */
    canStart: integer('can_start', { mode: 'boolean' }).notNull().default(false),
    /** Whether the agent it was started as asks for a worktree of its own. */
    childWorktree: integer('child_worktree', { mode: 'boolean' }).notNull().default(false),
    /**
     * Whether the host ended the session itself - Stop or End, an agent's stop,
     * its parent ending, a quit that ends it - and not the program: marked
     * before the process exits, so a session whose program exited on its own
     * is never marked. A finished child's header reads "Stopped" for one and
     * "Done" for the other.
     */
    stopped: integer('stopped', { mode: 'boolean' }).notNull().default(false),
    /**
     * Who ended a session `stopped` marks: `parent` (the session that started
     * it stopped it), `person` (a person, from any device) or `floti` (its
     * parent ended, or the host was stopped). Written while the session still
     * runs, before it is ended, and the first to say wins. Null for a session
     * that exited by itself; a stopped row with none was a person's stop.
     */
    stoppedBy: text('stopped_by', { enum: ['parent', 'person', 'floti'] }),
    /**
     * Whether a stopped child stays under its parent as a stopped row: its
     * parent stopped it with `keep`, or a person stopped it. Written with
     * `stopped_by`, by the same first stop, and only on a child's row. Cleared
     * when the child is resumed and when a person removes it; a child that
     * ended any other way is never kept, and leaves the Sessions tree.
     */
    kept: integer('kept', { mode: 'boolean' }).notNull().default(false),
    /**
     * The name this session runs with Remote Control under, or null when it
     * runs without. A child of a session with a name is launched with
     * "<that name> › <child name>".
     */
    remoteControlName: text('remote_control_name'),
    /**
     * How many starts this session may make beyond the starts setting: what a
     * client's Allow more added for this parent alone. Only the Floti host
     * writes it.
     */
    extraStarts: integer('extra_starts').notNull().default(0),
    /**
     * What the session was launched with beyond its agent, profile and
     * permission mode, as JSON in the protocol's `LaunchedAs` shape: the agent
     * file, model and effort, tool rules, tool families and whether it works
     * in an agent worktree. Null for a plain command line and a row written
     * before it. Only the Floti host writes it.
     */
    launchedAs: text('launched_as'),
    status: text('status', { enum: ['running', 'exited', 'lost'] })
      .notNull()
      .default('running'),
    startedAt: text('started_at').notNull().default(now),
    endedAt: text('ended_at'),
    durationMs: integer('duration_ms'),
    exitCode: integer('exit_code'),
    /**
     * The session's lasting id, minted at a first launch and copied to the row
     * a crash's restore or a resume goes on in, so it outlives a row and a
     * cleared conversation. What belongs to a session (`panels`) is kept under
     * it. No two rows that run have the same. Null for a command child. Only
     * the Floti host writes it.
     */
    thread: text('thread'),
    /**
     * The session whose agent started or resumed this one for the user, or
     * null. It is not this one's parent and reaches it no more than any
     * other session does: the row is kept only so that the agent limits count
     * it. Only the Floti host writes it.
     */
    startedBy: integer('started_by')
  },
  // The launcher lists sessions newest-first across every project, which is
  // the one query
  // this table is going to be asked for at any size. A parent's children are
  // looked up by their parent's row.
  (t) => [
    index('sessions_started_idx').on(t.startedAt),
    index('sessions_status_idx').on(t.status),
    index('sessions_parent_idx').on(t.parentSessionId),
    index('sessions_thread_idx').on(t.thread)
  ]
)

/**
 * What an agent's children have told it, kept until a wait returns it: one
 * row per event, in the order they happened (`id`). Only the Floti host writes
 * it. It is keyed by the parent's row and by the conversation the parent was
 * in, the way the children's own rows are, so a host restart keeps it and a
 * parent resumed in its conversation gets the news back.
 *
 * No row holds any part of a conversation: the text of a report an agent child
 * made on purpose, a program's own message, a kind of prompt or an exit code.
 * The parent's row is not a foreign key: news outlives a history row that was
 * deleted, and is read by the conversation then.
 */
export const agentInbox = sqliteTable(
  'agent_inbox',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    /** The parent's row when the event happened. */
    parentSessionId: integer('parent_session_id').notNull(),
    /** The parent's conversation then, when it had one. */
    parentConversationId: text('parent_conversation_id'),
    /** The child's row, or null for a launch that failed. */
    childSessionId: integer('child_session_id'),
    /** What the parent calls the child. */
    childName: text('child_name').notNull(),
    event: text('event', {
      enum: ['report', 'needs_you', 'turn_ended', 'ended', 'error', 'delivered']
    }).notNull(),
    /**
     * A report's state (`done`, `stuck`, `note`), or for `ended` whether the
     * child `exited` or was `stopped`. Null for the others.
     */
    state: text('state'),
    /**
     * A report's text, the kind a child needs a person for, who stopped it, or
     * the reason for an error. Null for `turn_ended` and a plain exit.
     */
    detail: text('detail'),
    /** The exit code of an `ended` event. */
    exitCode: integer('exit_code'),
    at: text('at').notNull().default(now),
    /** When a wait handed it to its caller in full, or null while unseen. */
    seenAt: text('seen_at')
  },
  (t) => [
    index('agent_inbox_parent_idx').on(t.parentSessionId, t.seenAt),
    index('agent_inbox_conversation_idx').on(t.parentConversationId, t.seenAt)
  ]
)

/**
 * What a session has been sent that it has not been given yet: one row per
 * message, delivered in the order they were sent (`id`) at the first moment
 * the session can take one with nothing typed over a person. A parent sends
 * its child a turn (`agents_send`); any session sends another on the same
 * host a peer message (`sessions_send`, `peer`); a client sends any session
 * its user's next turn (`session:enqueue`, no sender's row). Only the Floti
 * host writes it. It is keyed by the recipient's row, which a host restart keeps, so a
 * message queued before a restart is delivered after it.
 *
 * The text is what is typed: a parent's own words to its child, or a peer's
 * under the line that says who sent it. A message is done once it was typed
 * (`delivered_at`), its recipient ended before it could be (`dropped_at`) or a
 * client took back what a client sent (`cancelled_at`).
 * The rows are not foreign keys, as with the inbox.
 */
export const agentMessages = sqliteTable(
  'agent_messages',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    /** The recipient's row: the session the message is for. */
    childSessionId: integer('child_session_id').notNull(),
    /**
     * The sender's row: the parent when it sent its child a turn. Null when a
     * client sent it.
     */
    parentSessionId: integer('parent_session_id'),
    /**
     * Sent by a peer, a session that is not the recipient's parent: its
     * delivery is news to nobody's inbox.
     */
    peer: integer('peer', { mode: 'boolean' }).notNull().default(false),
    text: text('text').notNull(),
    /** Whether the child's turn in progress is stopped first. */
    interrupt: integer('interrupt', { mode: 'boolean' }).notNull().default(false),
    at: text('at').notNull().default(now),
    /** When it was typed into the child, or null while it waits. */
    deliveredAt: text('delivered_at'),
    /** When its child ended before it could be delivered. */
    droppedAt: text('dropped_at'),
    /** When a client took it back before it was typed. */
    cancelledAt: text('cancelled_at'),
    /**
     * The pictures a client sent with it, as JSON: a list of `{id, file}`, the
     * client's id for each and the name of the host's file of it. Null when it
     * has none.
     */
    pictures: text('pictures'),
    /**
     * When the first part of a message with pictures was about to be typed.
     * One that still waits with it is never typed again.
     */
    typingBeganAt: text('typing_began_at'),
    /**
     * When its typing was broken off: a person typed, a prompt opened, or the
     * session or the host ended between two of its parts. It is dropped too.
     */
    brokenOffAt: text('broken_off_at'),
    /**
     * What a client that may send one message twice made for it: 32 hex digits.
     * A session is queued one message for each. Null when it sent none.
     */
    once: text('once')
  },
  (t) => [
    index('agent_messages_child_idx').on(t.childSessionId, t.deliveredAt, t.droppedAt),
    uniqueIndex('agent_messages_once_idx').on(t.childSessionId, t.once)
  ]
)

/**
 * The texts the Floti host kept of its agent files before changing them: one
 * row per change a client made with `agents:write`, `agents:delete` or
 * `agents:addShipped`, which `agents:restore` undoes newest first. Only the
 * Floti host writes it, and it keeps the newest 20 rows per agent. The agent
 * files are in the host's config folder; what they were is kept here, in its
 * data folder, never beside them.
 *
 * A row undoes only while its files are as the change left them
 * (`after_hash`, `renamed_hash`), so an undo never discards an edit made
 * since.
 */
export const agentVersions = sqliteTable(
  'agent_versions',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    /** The agents folder the files are in. */
    folder: text('folder').notNull(),
    /** The agent the change was made to; for a rename, the one renamed. */
    name: text('name').notNull(),
    /** Its file, such as `reviewer.md`. */
    file: text('file').notNull(),
    /** The file's text before the change, or null when there was no file. */
    text: text('text'),
    /** The hash of what the change left in the file, or null when it left none. */
    afterHash: text('after_hash'),
    /** For a rename: the agent it became, its file and the hash of what was written there. */
    renamedTo: text('renamed_to'),
    renamedFile: text('renamed_file'),
    renamedHash: text('renamed_hash'),
    /** `create`, `replace`, `rename`, `delete` or `add-shipped`. */
    reason: text('reason', {
      enum: ['create', 'replace', 'rename', 'delete', 'add-shipped']
    }).notNull(),
    at: text('at').notNull().default(now)
  },
  (t) => [
    index('agent_versions_name_idx').on(t.folder, t.name),
    index('agent_versions_renamed_idx').on(t.folder, t.renamedTo)
  ]
)

/**
 * What the host keeps standing for a person who is not looking: a start a
 * limit refused and an agent child's error, until a client dismisses them, the
 * parent ends or the error's cause goes. Only the Floti host writes it. A child that needs
 * a person is a notice too, but it follows the child's activity and is not
 * kept here: it goes when the child stops waiting, and a restart reads it
 * afresh.
 *
 * The parent's row is not a foreign key: a notice names it and is removed
 * with it by the host, and a row deleted from history leaves nothing here to
 * dangle.
 */
export const notices = sqliteTable(
  'notices',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    kind: text('kind', { enum: ['limit', 'error'] }).notNull(),
    /** The parent's row. */
    parentSessionId: integer('parent_session_id').notNull(),
    /** What the parent was called when the notice began. */
    parentName: text('parent_name').notNull(),
    /** The child's row for an error, or null for a refused start. */
    childSessionId: integer('child_session_id'),
    childName: text('child_name'),
    /** The sentence the notice says. */
    text: text('text').notNull(),
    /** For a limit, which one refused: children, sessions, depth or starts. */
    limitKind: text('limit_kind', { enum: ['children', 'sessions', 'depth', 'starts'] }),
    /** For the starts limit, how many more starts Allow adds. */
    allowMore: integer('allow_more'),
    /**
     * For an error, what it is about: an exit in error, a launch that failed,
     * or an error the child reported while it ran on. Null on a row written
     * before it was kept: one with a child ended in error, one without could
     * not start.
     */
    cause: text('cause', { enum: ['ended', 'launch', 'report'] }),
    since: text('since').notNull().default(now)
  },
  (t) => [index('notices_parent_idx').on(t.parentSessionId)]
)

/**
 * Every prompt `~/.claude/history.jsonl` has ever recorded, on any project.
 *
 * A mirror of a file Floti does not own, kept in SQLite so it can be searched
 * and grouped rather than re-parsed per keystroke. `seq` is submission order,
 * assigned by the indexer as lines arrive - the file has no id of its own, and
 * the timestamp is not unique enough to order by on its own.
 */
export const historyPrompts = sqliteTable(
  'history_prompts',
  {
    seq: integer('seq').primaryKey(),
    sessionId: text('session_id').notNull(),
    /**
     * The agent backend whose history this prompt came from, by the host's id. A
     * row from before the column is Claude Code's, the only backend that kept
     * one then.
     */
    backend: text('backend').notNull().default('claude-code'),
    /** Working directory as recorded, casing and all. */
    project: text('project').notNull(),
    /** Epoch milliseconds. */
    at: integer('at').notNull(),
    text: text('text').notNull(),
    /**
     * How usable this prompt is as the session's title: 0 says something, 1 is
     * legible but subjectless, 2 is nothing at all. `titleRank` in
     * `discovery/title.ts` is the authority and the only thing that writes it.
     *
     * Stored rather than computed on read so the aggregate can pick a session's
     * title prompt with a `MIN(seq)` per rank instead of pulling 284 KB of
     * prompt text into JavaScript on every pass.
     *
     * **Nullable, and that is the upgrade path.** A database written before
     * this column existed has 4,000 rows with no rank, and a migration cannot
     * compute one - the rule is a function, not SQL. So null means "not ranked
     * yet" and the next index pass backfills it; see `rankUnranked`.
     */
    titleRank: integer('title_rank')
  },
  // The search is a substring match, which no index can serve - so the index
  // that matters is the one that turns a matched session back into its
  // prompts, and the one that finds a session's opening prompt.
  (t) => [index('history_prompts_session_idx').on(t.sessionId, t.seq)]
)

/**
 * One row per session in `history_prompts`, aggregated, plus what the disk
 * currently says about resuming it.
 *
 * Derived rather than authoritative: everything except the transcript columns
 * is recomputed from `history_prompts`, and the transcript columns are
 * recomputed from `projects/*`. The table exists because the launcher's default
 * view is 799 sessions ordered by recency, and doing that as a GROUP BY on
 * every repaint is work with a known answer.
 */
export const historySessions = sqliteTable(
  'history_sessions',
  {
    sessionId: text('session_id').primaryKey(),
    /**
     * The agent backend whose history this session came from, by the host's id. A
     * row from before the column is Claude Code's, the only backend that kept
     * one then.
     */
    backend: text('backend').notNull().default('claude-code'),
    project: text('project').notNull(),
    /** Lowercased `project`. The same folder gets recorded under more than one
     * casing, and grouping by the raw string splits it in two. */
    projectKey: text('project_key').notNull(),
    promptCount: integer('prompt_count').notNull(),
    firstAt: integer('first_at').notNull(),
    lastAt: integer('last_at').notNull(),
    firstPrompt: text('first_prompt').notNull(),
    /**
     * The prompt the title is derived from: the earliest one with the best
     * `title_rank`, which is the opener only when the opener says something.
     * Raw text, cleaned and truncated on the way out by `deriveSessionTitle` -
     * a stored title would be a second copy of a rule that can change.
     */
    titlePrompt: text('title_prompt'),
    /** Null once Claude Code has reaped it; the session is then history-only. */
    transcriptFile: text('transcript_file'),
    transcriptBytes: integer('transcript_bytes'),
    projectExists: integer('project_exists', { mode: 'boolean' }).notNull().default(false)
  },
  (t) => [
    index('history_sessions_last_idx').on(t.lastAt),
    index('history_sessions_project_idx').on(t.projectKey, t.lastAt)
  ]
)

/**
 * A name somebody gave a session by hand.
 *
 * **Its own table, and that is the whole design.** Every other `history_*`
 * table is derived: `indexHistory` empties `history_sessions` on a reset and
 * rebuilds it in full from the prompts, deliberately, so its arithmetic cannot
 * drift. A `label` column on that table would therefore last exactly until the
 * next re-index. This one is the only thing in the family that is authored
 * rather than computed, so it is the only one nothing rebuilds - the rebuild
 * does not know it exists, and the read joins it back on.
 *
 * Lower-cased, like `transcript_sessions`: `history.jsonl` and the transcript
 * file names disagree on the casing of a session id, and a rename keyed on the
 * raw string would come back attached to nothing.
 */
export const historyNames = sqliteTable('history_names', {
  sessionId: text('session_id').primaryKey(),
  /** Never empty - clearing a name deletes the row, it does not blank it. */
  name: text('name').notNull(),
  renamedAt: text('renamed_at').notNull().default(now)
})

/**
 * How much of the history file has been consumed, so the next pass reads only
 * what has appeared since. Keyed by path: pointing `CLAUDE_CONFIG_DIR` at a
 * different tree is a different cursor, not a corrupt one.
 */
export const historyIndex = sqliteTable('history_index', {
  file: text('file').primaryKey(),
  bytes: integer('bytes').notNull(),
  /**
   * The agent backend whose history this record came from, by the host's id. A
   * row from before the column is Claude Code's, the only backend that kept
   * one then.
   */
  backend: text('backend').notNull().default('claude-code'),
  indexedAt: text('indexed_at').notNull().default(now)
})

/**
 * One assistant message's token usage, out of a transcript under `projects/`.
 *
 * Rows rather than pre-summed buckets. The windows this answers - the 5-hour
 * one aligned with the plan's own reset time, local midnight to now, a rolling
 * 7 days - all slide, and none of them land on an hour boundary, so a bucketed
 * table would be wrong by up to a bucket at every edge. 22,180 rows over the
 * surviving 26 days is small enough that a SUM over an index on `at` is not
 * worth optimising away.
 *
 * The primary key is the transcript row's own uuid, which is what makes the
 * index idempotent: a forked conversation copies its parent's history into a
 * new file, and re-reading a file from zero re-offers rows already counted.
 */
export const usageMessages = sqliteTable(
  'usage_messages',
  {
    uuid: text('uuid').primaryKey(),
    /** Epoch ms. */
    at: integer('at').notNull(),
    model: text('model').notNull(),
    inputTokens: integer('input_tokens').notNull().default(0),
    outputTokens: integer('output_tokens').notNull().default(0),
    /** Split by TTL: a 5-minute write is 1.25x base input, an hour is 2x. */
    cacheWrite5mTokens: integer('cache_write_5m_tokens').notNull().default(0),
    cacheWrite1hTokens: integer('cache_write_1h_tokens').notNull().default(0),
    cacheReadTokens: integer('cache_read_tokens').notNull().default(0)
  },
  // Every query this table serves is a range over `at`, grouped by model.
  (t) => [index('usage_messages_at_idx').on(t.at, t.model)]
)

/**
 * How much of each transcript has been consumed. Keyed by path, like
 * `history_index`, so pointing at a different tree is a different cursor rather
 * than a corrupt one.
 */
export const usageIndex = sqliteTable('usage_index', {
  file: text('file').primaryKey(),
  bytes: integer('bytes').notNull(),
  /** Rows taken from this file. Lets a pass report progress without a COUNT. */
  rows: integer('rows').notNull().default(0),
  indexedAt: text('indexed_at').notNull().default(now)
})

/**
 * One archived conversation, keyed by the session id `history_sessions` uses so
 * the two join.
 *
 * The row outlives the transcript it was read from, which is the entire point:
 * Claude Code reaps transcripts on its own schedule and 91% of the
 * conversations behind `history.jsonl` were already gone when this was measured
 * (744 sessions recorded, 68 transcripts surviving, 2026-08-08).
 *
 * `state` is what makes "we had this and dropped it to stay under your limit" a
 * different sentence from "this was reaped before Floti ever saw it". An evicted
 * row keeps every figure it had - the message count, the bytes, when it was
 * captured - and loses only its messages, so the surface can say which happened
 * and the archive cannot re-capture what the ceiling just threw away.
 */
export const transcriptSessions = sqliteTable(
  'transcript_sessions',
  {
    /** Lower-cased, because `history.jsonl` and the file names disagree on case. */
    sessionId: text('session_id').primaryKey(),
    /** The transcript this was read from. May no longer exist; that is expected. */
    sourceFile: text('source_file').notNull(),
    /** `archived` while the messages are here, `evicted` once the ceiling took them. */
    state: text('state', { enum: ['archived', 'evicted'] })
      .notNull()
      .default('archived'),
    /** Epoch ms of the first and last message captured. */
    firstAt: integer('first_at'),
    lastAt: integer('last_at'),
    messageCount: integer('message_count').notNull().default(0),
    /** Message text as it was read, in bytes, before compression. */
    rawBytes: integer('raw_bytes').notNull().default(0),
    /** What is actually in this database for it. The ceiling is enforced on this. */
    storedBytes: integer('stored_bytes').notNull().default(0),
    capturedAt: text('captured_at').notNull().default(now),
    /** When the ceiling dropped it. Null while `state` is `archived`. */
    evictedAt: text('evicted_at')
  },
  // Eviction asks one question - which archived session is oldest - and the
  // settings pane asks the other, which is how much is stored.
  (t) => [index('transcript_sessions_oldest_idx').on(t.state, t.lastAt)]
)

/**
 * The messages, one row each.
 *
 * `uuid` is the dedup key for the reason `usage_messages` gives: a forked
 * conversation copies its parent's history into a new file, so the same message
 * genuinely is on disk twice, and re-reading a file from zero re-offers every
 * row it has ever had. It is a UNIQUE column rather than the primary key
 * because the FTS index below is keyed by rowid, and an integer `id` is the
 * rowid rather than an alias for a 36-character string.
 *
 * `body` is compressed (`node:zlib` raw deflate) unless compressing it made it
 * bigger, which happens for the short ones - hence `compressed`, and hence
 * `stored_bytes` being recorded rather than derived. The ceiling is enforced
 * against what is on disk, so what is on disk is what gets counted.
 */
export const transcriptMessages = sqliteTable(
  'transcript_messages',
  {
    id: integer('id').primaryKey({ autoIncrement: true }),
    uuid: text('uuid').notNull(),
    sessionId: text('session_id').notNull(),
    /** `user` or `assistant`. Stored as text; a transcript has two speakers. */
    role: text('role', { enum: ['user', 'assistant'] }).notNull(),
    /** Epoch ms. Ordering within a session, and the archive's own time axis. */
    at: integer('at').notNull(),
    body: blob('body').notNull(),
    compressed: integer('compressed', { mode: 'boolean' }).notNull().default(false),
    rawBytes: integer('raw_bytes').notNull().default(0),
    storedBytes: integer('stored_bytes').notNull().default(0)
  },
  (t) => [
    uniqueIndex('transcript_messages_uuid_unique').on(t.uuid),
    index('transcript_messages_session_idx').on(t.sessionId, t.at, t.id)
  ]
)

/**
 * How much of each transcript has been archived. Keyed by path, like
 * `usage_index` and `history_index`, so pointing `CLAUDE_CONFIG_DIR` at a
 * different tree is a different cursor rather than a corrupt one.
 *
 * Separate from `usage_index` deliberately, even though both are cursors into
 * the same files: that one records bytes whose *tokens* have been counted, and
 * a database that already has it at EOF would otherwise mean the archive could
 * only ever capture what was appended after this feature shipped.
 */
export const transcriptIndex = sqliteTable('transcript_index', {
  file: text('file').primaryKey(),
  bytes: integer('bytes').notNull(),
  /**
   * The agent backend whose history this transcript came from, by the host's id. A
   * row from before the column is Claude Code's, the only backend that kept
   * one then.
   */
  backend: text('backend').notNull().default('claude-code'),
  /** Messages taken from this file. Lets a pass report progress without a COUNT. */
  messages: integer('messages').notNull().default(0),
  indexedAt: text('indexed_at').notNull().default(now)
})

/*
 * THERE IS A FOURTH ARCHIVE TABLE AND IT IS NOT IN THIS FILE.
 *
 * `transcript_fts` is an FTS5 virtual table, and drizzle-kit does not model
 * virtual tables at all - it cannot generate one and it cannot see one that
 * exists. So the table, its trigger and its `PRAGMA` live as hand-written SQL
 * appended to the end of the generated migration that created the three tables
 * above (`drizzle/0007_*.sql`). `pnpm db:generate` re-runs
 * `scripts/embed-migrations.mjs` over whatever is in that folder, so a
 * hand-edited migration survives regeneration; a *new* migration that needs to
 * touch the FTS table has to carry its own hand-written SQL the same way.
 *
 * Two things about it will trip up the next schema change here:
 *
 *   It is **contentless** (`content=''`). The message text is not in it - the
 *   text lives compressed in `transcript_messages.body`, and there is no column
 *   a trigger could read it out of. So an INSERT into the index is done in code,
 *   beside the INSERT into `transcript_messages` and inside the same
 *   transaction (`store/archive.ts`). A search returns rowids and the text is
 *   decompressed to show it.
 *
 *   The DELETE *is* a trigger (`AFTER DELETE ON transcript_messages`), because
 *   it needs only `old.id`, and because eviction is the path that would
 *   otherwise silently leak index entries for messages that no longer exist.
 *   That needs `contentless_delete=1`, which is SQLite 3.43+; better-sqlite3 13
 *   bundles 3.53.
 */

/** Single-row-per-key JSON blobs. See `AppSettings` for the key space. */
export const appSettings = sqliteTable('app_settings', {
  key: text('key').primaryKey(),
  /** JSON-encoded value. */
  value: text('value').notNull(),
  updatedAt: text('updated_at').notNull().default(now)
})

/**
 * The plugin folders Floti loads, registered by path (Settings > Plugins).
 *
 * Only the folder and its switches. Everything a plugin *is* - its id, its
 * surfaces, what it may reach - is read from its `floti-plugin.json` at every
 * start and every reload, so a plugin developed in place is never described by
 * a stale copy of its own manifest. The path is the key because it is what the
 * user chose; the id belongs to the folder's contents and can change under it.
 *
 * `toolsEnabled` is whether the sessions Floti starts are offered the tools the
 * manifest declares. On by default: adding a plugin that declares them is
 * asking for them, and Settings is where they are turned off.
 */
export const plugins = sqliteTable('plugins', {
  path: text('path').primaryKey(),
  enabled: integer('enabled', { mode: 'boolean' }).notNull().default(true),
  toolsEnabled: integer('tools_enabled', { mode: 'boolean' }).notNull().default(true),
  addedAt: text('added_at').notNull().default(now)
})

/**
 * The values a user gave a plugin's settings page, by plugin **id** rather
 * than by folder: moving a plugin's checkout, or adding it again after
 * removing it, keeps what was set. Only values the user changed are stored;
 * the manifest's defaults are applied on read.
 */
export const pluginSettings = sqliteTable(
  'plugin_settings',
  {
    plugin: text('plugin').notNull(),
    key: text('key').notNull(),
    /** JSON: a string, number or boolean. */
    value: text('value', { mode: 'json' }).$type<string | number | boolean>().notNull(),
    updatedAt: text('updated_at').notNull().default(now)
  },
  (t) => [primaryKey({ columns: [t.plugin, t.key] })]
)

/**
 * Secrets the user stored for plugins (Settings > Plugins > Secrets), Postman-style:
 * a key a plugin references as `{{key}}`, and the value Floti puts there.
 *
 * `value` is ciphertext from Electron's `safeStorage` - DPAPI, bound to the
 * Windows user - and nothing else is ever written to it: when encryption is
 * not available the store refuses, rather than keeping a plaintext copy. It is
 * decrypted only in the main process, at the moment a request or a program
 * needs it, and never leaves it.
 *
 * `hosts` and `plugins` are what the user allowed: the origins the value may
 * be sent to, and the plugin ids that may ask for it. Both have to agree, and
 * the plugin has to declare the key, before a value is used.
 */
export const secrets = sqliteTable('secrets', {
  key: text('key').primaryKey(),
  value: blob('value', { mode: 'buffer' }).notNull(),
  /** JSON array of canonical origins (`https://api.example.com`, `https://*.example.com`). */
  hosts: text('hosts', { mode: 'json' }).$type<string[]>().notNull().default([]),
  /** JSON array of plugin ids. */
  plugins: text('plugins', { mode: 'json' }).$type<string[]>().notNull().default([]),
  createdAt: text('created_at').notNull().default(now),
  updatedAt: text('updated_at').notNull().default(now)
})

/**
 * The pages the browser pane has been to, for the address bar's suggestions.
 *
 * Owned by main, which records a visit when a page the user has (never one an
 * agent opened) commits a navigation, and keeps the newest
 * `BROWSER_HISTORY_MAX` by `last_visit`. Read once at start into memory: the
 * bar asks on every keystroke, and the answer is ranked there
 * (`browser/suggest.ts`), so nothing is read from disk or sent anywhere while
 * typing.
 *
 * Migration 0034 seeded it from the `browserRecentUrls` setting it replaces
 * and removed that setting.
 */
export const browserHistory = sqliteTable(
  'browser_history',
  {
    url: text('url').primaryKey(),
    /** The page's title, or '' until it has said one. */
    title: text('title').notNull().default(''),
    visits: integer('visits').notNull().default(1),
    /** Milliseconds since the epoch. */
    lastVisit: integer('last_visit').notNull()
  },
  (t) => [index('browser_history_last_visit_idx').on(t.lastVisit)]
)

/**
 * The pages agents made that the host keeps, one row each, whatever became of
 * the session. The row says what is said of it now; `artifact_versions` holds
 * what was published.
 */
export const artifacts = sqliteTable('artifacts', {
  id: text('id').primaryKey(),
  title: text('title').notNull(),
  /** One line saying what it is, or ''. */
  summary: text('summary').notNull().default(''),
  /** The newest version's number. */
  version: integer('version').notNull(),
  createdAt: text('created_at').notNull(),
  /** When the newest version was made. */
  updatedAt: text('updated_at').notNull()
})

/**
 * Every version published of an artifact, which never changes but for the
 * picture a client drew of it. Its files are in `artifacts/<artifact>/<number>/`
 * under the host's data folder.
 */
export const artifactVersions = sqliteTable(
  'artifact_versions',
  {
    artifact: text('artifact')
      .notNull()
      .references(() => artifacts.id, { onDelete: 'cascade' }),
    number: integer('number').notNull(),
    /** `html` or `markdown`: what it was written as. */
    kind: text('kind').notNull(),
    /** The file a viewer opens, always HTML. */
    entry: text('entry').notNull(),
    /** The file it was written as: the entry, or the Markdown it was made from. */
    source: text('source').notNull(),
    /** JSON array of `{ path, bytes, sha256 }`. */
    files: text('files').notNull(),
    /** JSON array of the text's sections, by where each starts and ends in `text`. */
    outline: text('outline').notNull(),
    /** The row id of the session that made it. It outlives the session's row. */
    sessionId: integer('session_id'),
    sessionTitle: text('session_title'),
    backend: text('backend').notNull(),
    madeAt: text('made_at').notNull(),
    /** What `picture` is, as `image/png`. Null while no client has drawn it. */
    pictureType: text('picture_type'),
    /** What the page says, as text. After the short columns, which the list reads. */
    text: text('text').notNull(),
    picture: blob('picture', { mode: 'buffer' })
  },
  (t) => [primaryKey({ columns: [t.artifact, t.number] })]
)

/**
 * The links artifacts are shared by, at most one for each audience, from when
 * it is asked for until it is stopped. One stopped is gone: shared again, the
 * artifact gets another.
 */
export const artifactLinks = sqliteTable(
  'artifact_links',
  {
    artifact: text('artifact')
      .notNull()
      .references(() => artifacts.id, { onDelete: 'cascade' }),
    reach: text('reach', { enum: ['tailnet', 'public'] }).notNull(),
    /** What its address names it by, which nobody can guess. */
    id: text('id').notNull(),
    /** The port of its address, which it keeps through a restart. */
    port: integer('port').notNull(),
    askedBy: text('asked_by', { enum: ['user', 'agent'] }).notNull(),
    madeAt: text('made_at').notNull()
  },
  (t) => [primaryKey({ columns: [t.artifact, t.reach] }), uniqueIndex('artifact_links_id_idx').on(t.id)]
)

/**
 * What each conversation changed in files, as its agent's record said when it
 * was last read, so that a record is read once. Only the Floti host writes it.
 */
export const sessionChanges = sqliteTable(
  'session_changes',
  {
    /** The agent that keeps the record, and its id for the conversation. */
    backend: text('backend').notNull(),
    conversation: text('conversation').notNull(),
    /** What the host read it by. One of another number is read again. */
    format: integer('format').notNull(),
    /** The record's file, or null once the agent has none. The row holds while the file has this length and time. */
    record: text('record'),
    length: integer('length').notNull(),
    /** Nanoseconds since the epoch. */
    modified: integer('modified'),
    /** JSON of each edit's file and line counts, without its lines. */
    edits: text('edits').notNull()
  },
  (t) => [primaryKey({ columns: [t.backend, t.conversation] })]
)

/**
 * The pages of plugins that sessions are about, as each plugin linked them in
 * a session. Only the Floti host writes it.
 */
export const sessionLinks = sqliteTable(
  'session_links',
  {
    /** The session's `thread`. */
    thread: text('thread').notNull(),
    plugin: text('plugin').notNull(),
    tab: text('tab').notNull(),
    /** JSON of the tab's parameters, in one spelling. */
    params: text('params').notNull(),
    title: text('title').notNull(),
    note: text('note'),
    /** What links to the page in the session's chat. */
    text: text('text'),
    /** When it was linked last, in epoch milliseconds. No two rows have the same. */
    linkedAt: integer('linked_at').notNull()
  },
  (t) => [
    primaryKey({ columns: [t.thread, t.plugin, t.tab, t.params] }),
    index('session_links_page_idx').on(t.plugin, t.tab, t.params),
    index('session_links_linked_idx').on(t.linkedAt)
  ]
)

/**
 * The links the user took away from the list of a session, its own and those
 * of the sessions below it. One stays away until its page is linked after
 * `until`. Only the Floti host writes it.
 */
export const sessionLinksTaken = sqliteTable(
  'session_links_taken',
  {
    thread: text('thread').notNull(),
    plugin: text('plugin').notNull(),
    tab: text('tab').notNull(),
    params: text('params').notNull(),
    /** The `linked_at` it had. */
    until: integer('until').notNull()
  },
  (t) => [primaryKey({ columns: [t.thread, t.plugin, t.tab, t.params] })]
)

/**
 * How the panels of each session and group are laid out on this device, one
 * row for each. `desktop.db` alone uses it: what belongs to a session or group
 * is its host's to keep, and where it stands is this device's.
 */
export const arrangements = sqliteTable(
  'arrangements',
  {
    /** The session or group, as the window names it. Nothing reads it apart. */
    owner: text('owner').notNull(),
    /** The host the owner is on, by its id in the `hosts` setting, or this PC's key. */
    host: text('host').notNull(),
    /** JSON of a `SavedArrangement`, its form numbered in `format`. */
    layout: text('layout').notNull(),
    updatedAt: text('updated_at').notNull()
  },
  (t) => [primaryKey({ columns: [t.host, t.owner] })]
)

/**
 * What is open beside a session or in a group, on every device: files, web
 * pages, terminals and other sessions. Only the Floti host writes it. The
 * sessions and commands a session started and the artifacts it made are read
 * from their own rows and never kept here, and where a panel stands is each
 * device's (`arrangements`).
 */
export const panels = sqliteTable(
  'panels',
  {
    /** Never used again for another panel. */
    id: integer('id').primaryKey({ autoIncrement: true }),
    ownerKind: text('owner_kind', { enum: ['session', 'group'] }).notNull(),
    /** A session's `thread`, or a group's id. */
    owner: text('owner').notNull(),
    kind: text('kind', { enum: ['file', 'page', 'terminal', 'session'] }).notNull(),
    /**
     * A file's path, a page's address, a session's `thread`, or a terminal's
     * number and start time as `<number>@<epoch ms>`: a host that starts anew
     * uses its numbers again.
     */
    ref: text('ref').notNull(),
    /** The `thread` of the session it was opened by or for, or null. */
    maker: text('maker'),
    /** Whether it was kept; one that was not gives its place to the next. */
    kept: integer('kept', { mode: 'boolean' }).notNull().default(false),
    /** Lowest first within its owner. */
    position: integer('position').notNull(),
    openedAt: text('opened_at').notNull().default(now)
  },
  (t) => [uniqueIndex('panels_shown_idx').on(t.ownerKind, t.owner, t.kind, t.ref)]
)

/** The groups a person made. The sessions in one are its rows in `panels`. */
export const groups = sqliteTable('groups', {
  id: text('id').primaryKey(),
  name: text('name').notNull(),
  position: integer('position').notNull(),
  createdAt: text('created_at').notNull().default(now)
})
