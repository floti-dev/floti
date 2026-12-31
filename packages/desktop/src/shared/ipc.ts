import type { AgentAuth, AgentSetup } from '@floti/core'
import type {
  ArtifactFile,
  ArtifactFiles,
  ArtifactPicture,
  ArtifactVersion,
  AgentWorktree,
  AgentWorktreeRemoval,
  EffortLevel,
  LaunchAgents,
  AgentChangeResult,
  AgentFileText,
  StandingNotice,
  KeptArrangement,
  AppSettings,
  SettingsPatch,
  LocalHostRestartOffer,
  ArchiveStats,
  ArchivedConversation,
  CachedProject,
  ConfigScope,
  ConfigSnapshotMeta,
  ConfigTree,
  ContentDirListing,
  ContentDocument,
  ContentScope,
  ContentSearchResult,
  FileListing,
  FilesStatus,
  FileView,
  DetectedShell,
  DiscoveryResult,
  EditorHighlight,
  EffectiveView,
  GitState,
  HistoryPage,
  KeptArtifact,
  HistoryProject,
  HistoryPrompt,
  NotifyLevel,
  HistoryQuery,
  HistorySession,
  HistorySummary,
  PermissionMode,
  Profile,
  RestoreOffer,
  ProfileDraft,
  FolderTemplateKind,
  FolderTemplatePreview,
  RenderedMarkdown,
  SaveFolderAsTemplateResult,
  SavedPaneLayout,
  SessionActivityState,
  SessionRecord,
  SharesStatus,
  SessionResources,
  SessionsOverview,
  TemplateDeleteResult,
  TemplateDetail,
  TemplateImportResult,
  TemplateListing,
  TemplatePreview,
  TemplateWriteResult,
  ThemeListing,
  ThemeState,
  WriteConfigRequest,
  WriteConfigResult
} from '@floti/core'
import type {
  FlotiErrorCode,
  FlotiTheme,
  PluginParams,
  SettingValue,
  SurfaceKind
} from '@floti-dev/plugin-sdk'
import type {
  PluginInfo,
  PluginLogLine,
  PluginMetrics,
  SecretInput,
  SecretsState
} from '@floti/core'
import type {
  BrowserSuggestion,
  BrowserSuggestions,
  HostAddOutcome,
  HostAddRequest,
  HostCheck,
  HostCheckTarget,
  InstallOutcome,
  RemoteHostConnection,
  SshConfigHosts,
  WalkthroughStep,
  WslDistroList
} from '@floti/core/types'
import type { KeyKind, PanelKeyHeard, PanelKeysState, PanelKeysUsable } from './panelKeys'
import type { SpeechKeyNow, SpeechKeyTold } from './speechKey'
import type { PanelDragAt, PanelWindowMoved, PanelWindowPlace } from './panelWindows'
import type { TextMenuAct, TextMenuAsk } from './textMenu'

export type { LocalHostRestartOffer }
import type { BrowserCommand } from './browserKeys'
import type * as P from './host/protocol'
import type { ProbeOp, TermCreateOptions } from './protocol'

/**
 * The whole renderer <-> main surface, in one place.
 *
 * Every channel is declared here and nowhere else. The preload builds its API
 * from these maps and the main process registers against them, so a channel
 * that is not in this file cannot be sent, and a handler whose payload has
 * drifted from its caller is a type error rather than an `undefined` at
 * runtime. This is what "all communication goes through the typed contract"
 * means in practice - not a convention, a shape the compiler checks.
 *
 * Three categories, because they have genuinely different semantics:
 *   Requests - renderer asks, main answers  (ipcRenderer.invoke)
 *   Sends    - renderer tells, no answer    (ipcRenderer.send)
 *   Events   - main pushes to the renderer  (webContents.send)
 */

/**
 * `dev-live` is the unpackaged run with **no data directory of its own**, which
 * shares `%LOCALAPPDATA%\Floti\desktop` with the installed app. It is a mode rather than the
 * absence of one because the status bar has to be able to name it: everything
 * that makes it dangerous is invisible from inside the window.
 */
export type AppMode = 'dev' | 'dev-live' | 'portable' | 'installed'

export interface AppInfo {
  version: string
  mode: AppMode
  dataDir: string
  dbFile: string
  /** Migration tags this build applied or found already applied. */
  migrations: string[]
  versions: {
    electron: string
    chrome: string
    node: string
  }
  /**
   * The log file this PC's host writes its standard error and panics to,
   * from the host's own `app:info`; null when the host could not be asked.
   */
  hostLogFile: string | null
  /** Windows build number; xterm uses it to pick ConPTY quirk handling. */
  windowsBuild: number | null
  /**
   * The home directory, so a path with no room for the rest of itself can be
   * written from `~`. Used for showing, never for resolving: every path the desktop
   * acts on stays absolute.
   */
  home: string
  /**
   * The releases page, so Settings > Updates can offer the release notes
   * whatever the host's check last found: up to date, no check yet, or one
   * that could not reach the release. Read once at startup with the rest of
   * the app's identity; opened through `shell:openExternal`, never fetched.
   */
  releasesUrl: string
}

/** Creating a workspace, or turning a folder that holds repos into one. */
export interface CreateWorkspaceOutcome {
  /** The workspace directory, or null when nothing was written. */
  path: string | null
  /** Paths written, relative to `path`. */
  created: string[]
  /**
   * What went wrong, as sentences. With `path` null it is why nothing was
   * written; with `path` set it is a template that was applied *partly* -
   * `created` is what landed, these are the entries that did not, and no
   * rollback is claimed.
   */
  problems: string[]
  /** The scan roots after the new workspace was added to them. */
  roots: string[]
}

/**
 * How a clipboard write ended: on the clipboard, refused after every retry, or
 * replaced by a later write while it was still retrying - which nobody needs
 * telling about.
 */
export type ClipboardWriteOutcome = 'copied' | 'refused' | 'superseded'

/** The clipboard's text, or that it stayed refused after every retry. */
export type ClipboardRead = { text: string } | { refused: true }

export interface ScanRequest {
  /** Read git state during the scan. A first paint skips it and refreshes after. */
  includeGit?: boolean
}

export interface ScanStatus {
  running: boolean
  /** Set when the last scan failed outright rather than returning errors. */
  error?: string
}

export interface TermCreatedInfo {
  rendererKind: 'webgl' | 'dom'
  cols: number
  rows: number
  unicodeVersion: string
}

export interface StartSessionRequest {
  /** Working directory for the session. Claude Code resolves `.claude/` from it. */
  cwd: string
  /** The discovered project this is, when it is one. Recorded, not used to launch. */
  projectPath?: string | null
  /** Basis for the `-n` name. Made unique against the running sessions. */
  name?: string
  /** Initial grid, from the pane that will host it. */
  cols: number
  rows: number
}

/**
 * Launching a profile is a different request from launching a project: the
 * profile supplies the cwd, the overlays and every flag, so the renderer sends
 * an id and a grid and nothing else. Sending the composition from the renderer
 * would put the argv in the window, where it can drift from what was saved.
 */
export interface LaunchProfileRequest {
  profileId: number
  cols: number
  rows: number
}

/** What a launch composed, for the pane to report before the TUI paints. */
export interface LaunchedProfile {
  session: SessionRecord
  profile: Profile
  /** Plugin namespaces the session was given, e.g. `['api', 'web']`. */
  overlays: string[]
  /** Whether composed project instructions were passed. */
  composedInstructions: boolean
  /** Non-fatal problems: a missing overlay directory, an empty `.claude/`. */
  warnings: string[]
}

export interface SaveProfileRequest {
  /** Absent to create; present to update in place. */
  id?: number | null
  draft: ProfileDraft
}

export interface SaveProfileResult {
  profile: Profile | null
  /** Field-level problems. Non-empty means nothing was written. */
  problems: string[]
}

export interface ImportProfileResult {
  profile: Profile | null
  /** Set when the user cancelled the file picker. */
  cancelled: boolean
  /** Set when the file was not a profile. */
  error?: string
  /** The name it had to be given because one was taken. */
  renamedTo?: string
}

export interface ExportProfileResult {
  /** Where it was written, or null if the user cancelled. */
  file: string | null
}

/**
 * Reopening a conversation from the session index.
 *
 * Only an id and a grid: the working directory, the argv and whether it is
 * even possible are all decided in the main process from the indexed row.
 * Sending the cwd from the renderer would let a stale list resume a session
 * into the wrong directory, where `--resume` silently finds nothing.
 */
export interface ResumeSessionRequest {
  sessionId: string
  /**
   * The agent to compose it as again, from its file as it is now: the one
   * the conversation was started as, or absent to resume it without.
   */
  agent?: string | null
  /** The ended session it goes on from, which the host brings back as that one was launched. Absent from History. */
  session?: number
  cols: number
  rows: number
}

export interface ResumedSession {
  /** The session started, or with `alreadyRunning` the one already running this conversation. */
  session: SessionRecord
  /** The indexed row it came from, for the pane to caption before the TUI paints. */
  history: HistorySession
  /** True when a running session already holds this conversation: nothing was started, and `session` is that one, to show instead. */
  alreadyRunning?: boolean
  /** What it came back without, such as a profile deleted since, each a sentence. Absent for nothing. */
  warnings?: string[]
}

/**
 * A session from the new-session launcher: a folder, a saved profile or none,
 * a permission mode, and optionally a conversation to reopen there.
 *
 * The profile goes as an id and is read back in the main process, for the
 * reason `LaunchProfileRequest` gives; a conversation's working directory comes
 * from the history index, for the reason `ResumeSessionRequest` gives. What the
 * window does decide is the folder, and the permission mode - explicitly, so
 * the mode on screen when the session was started is the mode it runs in.
 */
export interface LaunchSessionRequest {
  /** The folder the session runs in. Unused when `resume` is set. */
  cwd: string
  /** The discovered project this is, when it is one. Recorded, not used to launch. */
  projectPath?: string | null | undefined
  /** Basis for the session's name; the folder's name when absent. */
  name?: string | undefined
  /** The saved profile whose composition the session is given, or null for none. */
  profileId: number | null
  /** Null passes no flag, whatever the profile says. */
  permissionMode: PermissionMode | null
  /** A conversation in the history index to reopen, or null to start a new one. */
  resume: string | null
  /** The agent backend to run; absent for Claude Code, or for the agent's own first one. */
  backend?: string | null
  /** The agent to start it as, by name, or absent for none. */
  agent?: string | null
  /**
   * The model and effort the launcher chose, each null for none. Present, the
   * profile, permission mode, model and effort are all the request's own;
   * absent, the agent's fill what the request leaves out.
   */
  chosen?: { model: string | null; effort: EffortLevel | null }
  cols: number
  rows: number
}

/** What a launcher launch composed, for anything worth saying before the TUI paints. */
export interface LaunchedSession {
  session: SessionRecord
  /** Plugin namespaces the session was given, e.g. `['dev', 'ledger']`. */
  overlays: string[]
  /** Whether composed project instructions were passed. */
  composedInstructions: boolean
  /** Non-fatal problems: an overlay or access folder that is not there any more. */
  warnings: string[]
}

/**
 * Which of the sessions a crash took to reopen, each at the grid of the pane
 * it is going back to. None at all is "not now".
 */
export interface RestoreSessionsRequest {
  /**
   * `withoutAgent` reopens one without the agent it was started as, and
   * `withoutProfile` without the profile it was launched from: the person's
   * choice for one whose agent or profile the offer named a problem with.
   */
  sessions: { id: number; cols: number; rows: number; withoutAgent?: boolean; withoutProfile?: boolean }[]
}

/** What came back, and what could not, each with the sentence why. */
export interface RestoreSessionsResult {
  /** `from` is the lost row the session reopened. */
  restored: { from: number; launched: LaunchedSession }[]
  failed: { id: number; name: string; reason: string }[]
  /** Those not reopened because a running session already holds their conversation: `from` is the lost row, `session` the one to show instead. */
  running?: { from: number; session: SessionRecord }[]
}

export interface CloseSessionRequest {
  id: number
  /**
   * Skip the "this session is still running" confirmation. Set when the caller
   * has already asked - closing the window, for one, where the user answered
   * about all of them at once.
   */
  force?: boolean
  /**
   * Ends the session and keeps its record in the window, so the surface that
   * ended it still shows it: a panel, which then says how it ended (`session:exit` brings the ended row).
   * Without it a close also lets the window forget the session. Read by the
   * window's connection to a host only.
   */
  keep?: boolean
}

export interface CloseSessionResult {
  /** False when the user declined the confirmation. */
  closed: boolean
}

/** A background session, by the backend whose record lists it and its job id. */
export interface BackgroundSessionRequest {
  backend: string
  jobId: string
}

/** A background session to show in a new panel, with the grid of the pane it lands in. */
export interface OpenBackgroundRequest extends BackgroundSessionRequest {
  cols: number
  rows: number
}

/**
 * Renaming a session's panel.
 *
 * The label goes to main rather than being held in the window because it has to
 * outlive the window: a renderer reload adopts the sessions back from main
 * (`session:list`), and a rename that lived in React state would be forgotten by
 * the reload while the session it named carried on running. It is written to
 * `sessions.label` and nothing touches `sessions.name` - see that column's
 * comment in `schema.ts` for why the divergence from `/resume` is on purpose.
 *
 * Null, or a string that is only whitespace, clears the label and the panel goes
 * back to reading the name the CLI was given.
 */
export interface RenameSessionRequest {
  id: number
  label: string | null
}

/** What the user's phones are told of a session from now on; null follows the host's default. */
export interface SetNotifyRequest {
  session: number
  level: NotifyLevel | null
}

/**
 * Naming a session in the history pane.
 *
 * Deliberately a second request type rather than a widened `RenameSessionRequest`:
 * that one names a **running** session by its row id in `sessions`, this one
 * names a record of one that has already ended, keyed by the id Claude Code
 * gave it. The two tables have nothing to do with each other, and one shape
 * covering both would be a shape that has to be read twice to know which.
 */
export interface RenameHistorySessionRequest {
  sessionId: string
  /** Null, or whitespace, restores the title derived from the prompts. */
  name: string | null
}

export interface EffectiveViewRequest {
  /** Computed for a saved profile - its root and its overlays. */
  profileId?: number | null
  /** Or for a plain directory, with whatever overlays are passed alongside. */
  cwd?: string | null
  overlays?: string[]
  /** The agent CLI whose config it is read through; the host's first with config files when absent. */
  backend?: string | null
}

/**
 * A live session is about to be ended, and the user has to agree first.
 *
 * Main asks and the *renderer* answers, so the question is a desktop island
 * rather than a Win32 message box - see `IpcEvents['session:confirm']` for why
 * the direction is what it is.
 */
export interface SessionConfirmRequest {
  /** Correlates the answer with the question; see `session:confirmed`. */
  id: number
  kind: 'close-session' | 'quit'
  message: string
  detail: string
  /**
   * The folder `detail` names, as it appears there, so the dialog can set it
   * as machine data. Absent where the question names none.
   */
  folder?: string
  /** What the agreeing button says. Plural when quitting ends several. */
  confirmLabel: string
  /**
   * The quit question's third answer: quit and leave the sessions running
   * in the host. Absent where there is none.
   */
  keepLabel?: string
  /** Names of the sessions this ends, for the dialog to list. */
  sessionNames: string[]
  /**
   * For closing a parent: the rows of the running children that end with it.
   * Absent where the question is about a session with none.
   */
  endingIds?: number[]
  /** For closing a parent: the rows of the running children started to outlive it. */
  outlivingIds?: number[]
}

/** What the OS notification for a child that needs a person says, and which child a click on it shows. */
export interface NeedsYouNotification {
  /** The host the child runs on: `LOCAL_HOST_KEY` for this PC's, otherwise a host's id. */
  host: string
  /** The child's row id on that host. */
  id: number
  /** Names the child and says it needs the user. */
  title: string
  /** What it waits on, and the session that started it. */
  body: string
}

/** The answer to the quit question: end the sessions and quit, keep them running and quit, or stay. */
export type QuitAnswer = 'end' | 'keep' | 'cancel'

// ---------------------------------------------------------------------------
// The browser pane
// ---------------------------------------------------------------------------

/**
 * One browser view, as the window sees it.
 *
 * The view itself is a `WebContentsView` living in the main process, like a
 * pty: React paints a placeholder rectangle and this is everything it knows
 * about what is inside it. That split is the whole design - a native view
 * cannot be a React child, its page state must survive the workspace strip's
 * unmounting, and the renderer must never be the authority on what a
 * page is doing.
 */
/**
 * Whether the browser pane runs in this desktop. It runs only inside Chromium's
 * OS sandbox: a Linux desktop started with `--no-sandbox` (which an AppImage's
 * AppRun adds when user namespaces are refused) opens no web page and serves
 * no browser tools (`main/browser-sandbox.ts`). `command` is the one command
 * that gives this AppImage the sandbox, or null when the desktop cannot write one.
 */
export type BrowserAvailability = { available: true } | { available: false; command: string | null }

/** The widths a page is shown at. */
export type BrowserWidth = 'full' | 'tablet' | 'phone'

export interface BrowserState {
  id: number
  /**
   * Where it actually is, which is not always where it was asked to go: the
   * last committed address (`getURL()`). Agent tools read this one.
   */
  url: string
  /**
   * The address being loaded, from the bar or an agent's open or navigate,
   * until that navigation commits, fails, is stopped or is superseded; null
   * otherwise. What the address bar shows meanwhile. Never set by a link, a
   * form or a page navigating itself, so a page cannot put an address in the
   * bar before it is there.
   */
  pendingUrl: string | null
  /**
   * The address this page was asked for and refused, while it has loaded
   * nothing (`url` is empty), or null. The address bar shows it and the page
   * is named after its host; `url` stays empty, because no page is there.
   */
  refusedUrl: string | null
  /** The page's own title, or the host until it has one. Names its panel. */
  title: string
  /** The page's subtitle, and what an address that failed to load still says. */
  host: string
  canGoBack: boolean
  canGoForward: boolean
  loading: boolean
  /**
   * Why the page is not there, as a whole sentence: a reach refusal, a
   * certificate the pane will not click through, a dev server that is not up.
   * Null when the page loaded.
   */
  problem: string | null
  /**
   * When a connection-refused retry gives up, as an epoch millisecond, or null.
   *
   * You open the pane before `pnpm dev` is up. Rather than an error, the view
   * reconnects quietly for about half a minute - and the pane says so, because
   * a viewport that is retrying and one that has given up look identical.
   */
  retryingUntil: number | null
  /** `webContents.getZoomLevel()`, so the pane's zoom control reads the truth. */
  zoomLevel: number
  /** How wide the page is shown: all its panel, or as a tablet's or a phone's. */
  width: BrowserWidth
  /** Entries in the ring buffer at level `error` or `warning`. The chip. */
  errors: number
  /** Whether this view's detached DevTools window is up. */
  devtoolsOpen: boolean
  /** The last `findInPage` and what it found, or null when nothing is being found. */
  find: { query: string; matches: number; active: number } | null
  /** The project this page was opened beside, for the per-project URL memory. */
  project: string | null
  /**
   * The name of the session that opened this page, or null when the user did.
   *
   * The **name**, never the token it is looked up by: attribution is something
   * a page's panel paints, and the bearer token that decides which pages a session
   * may drive stays in the main process. A page with a name here is one an agent
   * opened, it says so in its panel's head, and it is the only kind `browser_close`
   * will close.
   */
  openedBy: string | null
  /** That session's number on this PC's host: its page opens beside it. */
  openerSession: number | null
  /**
   * Whether the session in `openedBy` is still running. Its name stays on the
   * page after it ends - who opened a page is history - but only a running
   * session can drive anything, so only then does the page say it can.
   */
  openerRunning: boolean
  /** Whether it is held to an agent's reach as well, as one that an agent opened is. */
  held: boolean
  /**
   * The session the user has let read and drive this page, or null.
   *
   * Only ever a page the user opened: an agent's own page is already its
   * session's. Taken back when the user says so and when that session ends,
   * which is when its token dies.
   */
  sharedWith: BrowserShare | null
}

/**
 * A session a page is shared with, or could be: its id and what it is called.
 *
 * Never its token. The token is what the tools check a share against, and it
 * stays in the main process; the window names a session by its id.
 */
export interface BrowserShare {
  session: number
  name: string
}

/**
 * A line a page wrote to its console, or a load that failed.
 *
 * The same shape the artifact console already produced, plus the two fields a
 * *panel* needs that a count did not: which view it came from and when. One
 * shape, because the panel is one component used in two places.
 */
export interface BrowserConsoleEntry {
  level: string
  message: string
  source: string
  line: number
  /** Epoch milliseconds. The panel prints a wall clock beside each entry. */
  at: number
}

/**
 * A page's icon for its panel's head: a `data:` URL main fetched through the browser
 * partition (`main/favicons.ts`), or null for none - the page shows the globe.
 * Its own event rather than a field of `BrowserState`, so the state announced
 * on every load, title and console line stays small, and sent only when the
 * icon changes.
 */
export interface BrowserFavicon {
  id: number
  icon: string | null
}

/**
 * Where the placeholder is, in CSS pixels, and whether the view should show.
 *
 * Fire-and-forget for the reason `pty:input` is: a `ResizeObserver` on the
 * placeholder fires per frame during a split drag, and a promise per frame
 * would put an IPC round trip inside the gesture. Main converts to DIPs itself
 * - the zoom factor is the window's, and the window is the side that knows it.
 *
 * `visible` is the *renderer's* answer to "should this be on screen", and it
 * folds together every reason there is: the page is not in front, an overlay is
 * up, the workspace column is collapsed, a panel is being dragged. Main does not
 * reason about any of them; it calls `setVisible`.
 */
/**
 * A browser key pressed with the caret in a page (`shared/browserKeys.ts`).
 * Main swallowed it before the page saw it; the window does what it says.
 */
export interface BrowserCommandEvent {
  id: number
  command: BrowserCommand
}

/**
 * A mouse's back or forward button, pressed anywhere in the window on Windows
 * or Linux, where the window gets it as an `app-command`. Main knows only where
 * the pointer was, in the window's content coordinates; which panel is under
 * it is the window's to say. `at` is null for the keys, pressed in an artifact's
 * page, which the window does not hear: they are for the panel with the keyboard.
 */
export interface BrowserPointerCommandEvent {
  command: BrowserCommand
  at: { x: number; y: number } | null
  /** The panel window it is in, by its name. Absent for Floti's. */
  window?: string
}

export interface BrowserBounds {
  id: number
  x: number
  y: number
  width: number
  height: number
  /** How round the page's corners are. */
  radius: number
  visible: boolean
  /** The panel window it is in, by its name, and the rectangle is in. Floti's window without one. */
  window?: string
}

// ---------------------------------------------------------------------------
// The menu layer (`main/menuLayer.ts`)
// ---------------------------------------------------------------------------

/**
 * One row of a menu drawn in the menu layer: the shared `Menu`'s entry with
 * nothing that cannot cross a process. The window keeps what a row does, by
 * its id.
 */
export type BrowserLayerMenuEntry =
  | {
      kind: 'item'
      id: string
      label: string
      hint?: string | undefined
      checked?: boolean | undefined
      disabled?: boolean | undefined
      title?: string | undefined
      detail?: string | undefined
    }
  | { kind: 'separator'; id: string }
  | { kind: 'heading'; id: string; label: string }

/** A menu for the layer to draw: the `Menu` props that are data. */
export interface BrowserLayerMenu {
  kind: 'menu'
  label: string
  role: 'menu' | 'listbox'
  stayOpen: boolean
  entries: BrowserLayerMenuEntry[]
}

/**
 * The address suggestions for the layer to draw: `BrowserSuggestions`' rows
 * and the row the bar's keys or the pointer are on (-1 for none). The bar
 * keeps the keyboard; the layer never takes it.
 */
export interface BrowserLayerSuggestions {
  kind: 'suggestions'
  rows: BrowserSuggestion[]
  highlighted: number
}

/** The list of the panels' keys for the layer to draw: `PanelKeyList`'s props. The keyboard stays where it is. */
export interface BrowserLayerKeys {
  kind: 'keys'
  panelKey: string
  panel: string | null
  inWindow?: boolean
  tabs?: boolean
}

export type BrowserLayerContent = BrowserLayerMenu | BrowserLayerSuggestions | BrowserLayerKeys

/**
 * The window's theme and shape as painted, for the layer to paint the same:
 * every custom property on the window's `<html>`, its kind and its data
 * attributes (`renderer/src/app/theme.ts`, `lookOfDocument`).
 */
export interface BrowserLayerLook {
  vars: Record<string, string>
  kind: 'light' | 'dark'
  data: Record<string, string>
}

/** A rectangle in the window's CSS pixels. */
export interface BrowserLayerRect {
  x: number
  y: number
  width: number
  height: number
}

/**
 * The window to main: draw this over the page, or stop. `turn` is the
 * window's count of opens; an open with the turn already showing replaces its
 * content and rectangle, and a close for any other turn is stale.
 */
export type BrowserLayerRequest =
  | {
      open: {
        turn: number
        rect: BrowserLayerRect
        content: BrowserLayerContent
        look: BrowserLayerLook
        /** The panel window it hangs in, by its name. Floti's window without one. */
        window?: string
      }
    }
  | { close: { turn: number } }
  /**
   * The address bar lost the keyboard while its suggestions were up. Main
   * closes them (`closed: 'blur'`) unless the press that took the keyboard was
   * on the list, which it has already handed back to the window.
   */
  | { blurred: { turn: number } }

/**
 * Why the layer closed of its own accord. A close the window asked for is
 * not reported. `window` is a press in Floti's own window taking the keyboard
 * from a menu - that press reaches the window after this does - and `blur`
 * the keyboard going anywhere else: the page, another program.
 */
export type BrowserLayerClosed = 'escape' | 'blur' | 'window' | 'pick'

/** Main to the window: what happened in the layer, on the turn it happened in. */
export type BrowserLayerEvent =
  | { turn: number; pick: string }
  | { turn: number; row: number }
  | { turn: number; hover: number }
  | { turn: number; closed: BrowserLayerClosed }

/**
 * Main to the layer page: what to draw now, or (`null`) nothing - the layer
 * is being hidden, and the frame it shows when it is next shown must not be
 * the last menu's.
 */
export type BrowserLayerShow = {
  turn: number
  content: BrowserLayerContent
  look: BrowserLayerLook
} | null

/** The layer page to main: it is listening, or something happened in it. */
export type BrowserLayerReport =
  | { ready: true }
  | { turn: number; pick: string }
  /** A suggestion picked with the pointer, by index. */
  | { turn: number; row: number }
  /** The pointer moved onto a suggestion. */
  | { turn: number; hover: number }
  | { turn: number; closed: 'escape' | 'pick' }

/**
 * A page the window did not ask for, and where it goes in the browser's
 * strip.
 *
 * Placement travels with the page because main is the only side that knows
 * which page opened it: a renderer that appended every page at the end would
 * put a sign-in's page five pages away from the page that is waiting for it.
 */
export interface BrowserOpened {
  state: BrowserState
  /** The page that opened it, or null for an agent's `browser_open`. */
  after: number | null
  /**
   * Whether the keyboard stays where it is: a middle click, and every page an
   * agent opens. A `target="_blank"` or `window.open` takes it.
   */
  background: boolean
}

/** How many web pages may be open at once. `window.open` is capped by it. */
export const BROWSER_TABS_MAX = 10

/** An element of an artifact's page that is scrolled, by its place among all of the page's. */
export interface ScrolledPart {
  at: number
  top: number
  left: number
}

/** How often it is said that Floti is used in the window (`window:used`), and how long that holds for a host that connects. */
export const USED_EVERY_MS = 60_000

/**
 * What opening a desktop page's own connection to a host answered: main started
 * a bridge for the page, whose frames travel on `hostLink:*` under this
 * connection number; or the host could not be reached, saying why.
 * `deviceName` is the computer's name, which the page's `hello` gives as this
 * device's name, as main's does.
 */
export type HostLinkOpened =
  | {
      connection: number
      appVersion: string
      deviceName?: string
    }
  | {
      unreachable: string
      /** The host refused this desktop's `hello`: the versions it named, and the side to update. */
      refused?: RefusedVersions
    }

/** What a host's refusal of a `hello` named: its protocol version, the client's, and which side to update. */
export interface RefusedVersions {
  host: { major: number; minor: number }
  client: { major: number; minor: number }
  update: 'host' | 'client'
}

/**
 * What main's link to this PC's host is doing, as it begins each step of a
 * connect (`main/host/desktop.ts`), published on `hostLink:step` and answered
 * by `hostLink:currentStep`. `since` is main's clock, in milliseconds, when
 * the step began; how a long step is worded is the window's.
 *
 * - `preparing`: putting this run's floti in place (`ensureLocalFloti`).
 * - `connecting`: bridging to a host that may be running.
 * - `starting`: nothing answered; starting `floti host`.
 * - `updating`: restarting a host older than this Floti onto this run's
 *   floti, `from` the side the host's refusal named (`protocol 3.1`, or a
 *   floti version) `to` that floti's version. Its sessions carry over through
 *   the keeper. It lasts until the new host is reached or the update fails.
 * - `ready`: connected.
 * - `refused`: the host refused this Floti and was not, or could not be,
 *   updated: the sentence to show and the versions it named.
 * - `unreachable`: no host could be reached or started, saying why.
 */
export type LocalHostStep =
  | { step: 'preparing'; since: number }
  | { step: 'connecting'; since: number }
  | { step: 'starting'; since: number }
  | { step: 'updating'; since: number; from: string | null; to: string }
  | { step: 'ready'; since: number }
  | { step: 'refused'; since: number; sentence: string; versions: RefusedVersions }
  | { step: 'unreachable'; since: number; reason: string }



/**
 * Where each host on another computer stands with this device, by its id
 * (`RemoteHost.id`). A host nothing has been heard from yet is absent.
 */
export type RemoteHostStates = Record<string, RemoteHostConnection>

/** A port of a session on a host on another computer, forwarded to this PC's loopback. */
export interface ForwardedPort {
  /** The host's id. */
  host: string
  /** The session's id on that host. */
  session: number
  /** The port the session's process tree listens on there. */
  port: number
  /** The port this PC listens on, at 127.0.0.1: the same number when it was free here. */
  local: number
}

/** What the desktop's own build says of itself; `app:info` adds the host's log file. */
export type OwnAppInfo = Omit<AppInfo, 'hostLogFile'>

/** What `ownLog:tail` answers: the log's path and its latest lines, or null while there is none. */
export interface OwnLogTail {
  path: string
  lines: string[] | null
}

/** What `ownArrangements:read` answers. */
export interface OwnArrangements {
  kept: KeptArrangement[]
  tabsBroughtOver: boolean
}

/** How many rows of each kind a copy of the desktop's own data added to the local host. */
export interface OwnDataCopied {
  conversations: number
  messages: number
  usageRows: number
  sessionNames: number
}

/**
 * Where the copy of what only the desktop's own database holds (archived
 * conversations, their usage, History's names) into the
 * local host stands. `idle` until the desktop has reached the host; `finished` once the host says it holds them, whichever
 * start copied them; `unfinished` when a copy stopped part way, which the
 * next start tries again.
 */
export type OwnDataCopyState =
  | { state: 'idle' }
  | { state: 'copying' }
  | { state: 'finished' }
  | { state: 'unfinished'; copied: OwnDataCopied; reason: string }

/** The profile file the user chose to import, read on their own machine. */
export type ProfileFileChosen =
  | { cancelled: true }
  | { cancelled: false; fileName: string; yaml: string }
  | { cancelled: false; error: string }

/** How a host stands with being reached from anywhere. The address itself is a secret and is not here. */
export interface RouteStatus {
  on: boolean
  /** Whether it is joined to its relay now. */
  joined: boolean
  /** Why it cannot be reached, or null. */
  problem: string | null
}

// ---------------------------------------------------------------------------
// Renderer -> main, with a response
// ---------------------------------------------------------------------------

export interface IpcRequests {
  'app:info': { request: void; response: AppInfo }

  /**
   * Opens the asking page's own protocol connection to a host, ending any it
   * had to that host: this PC's when no host is named, or a host on another
   * computer by its id. Main takes it only from the desktop's own pages, and pipes
   * the frames to a bridge without reading them; the device key never leaves
   * the bridge. A remote host's connection opens only while main's own link
   * to it is connected.
   */
  'hostLink:open': { request: { host: string } | undefined; response: HostLinkOpened }
  /**
   * What main's link to this PC's host is doing now (`LocalHostStep`); null
   * before its first connect began. Each step after it arrives on
   * `hostLink:step`.
   */
  'hostLink:currentStep': { request: void; response: LocalHostStep | null }
  /**
   * The window's Try again on this PC's host: while main's link waits to try
   * again, it drops the wait and connects now. Nothing else connects while
   * the host cannot be used, page opens included; they wait on that connect.
   */
  'hostLink:reconnect': { request: void; response: void }

  /** Where each host on another computer stands with this device; changes arrive on `remoteHosts:changed`. */
  'remoteHosts:read': { request: void; response: RemoteHostStates }

  /**
   * What is on a host's computer, through its own transport in batch mode:
   * `floti version` there and, only when floti is missing, one line naming its
   * OS and CPU. Changes nothing on either computer. For a host being added,
   * how it is reached; for one added already, its id. When floti is missing or
   * too old there, the offer, whose id main keeps with what it would run.
   */
  'remoteHosts:check': { request: HostCheckTarget; response: HostCheck }

  /**
   * The user said yes to an offer: main does what that check offered, and only
   * that, through the same transport. `host` is the id the host has, or will
   * have once the window adds it. The window never says what to run.
   */
  'remoteHosts:install': { request: { id: string; host: string }; response: InstallOutcome }

  /** The user cancelled an offer: main forgets it, and nothing is run there. */
  'remoteHosts:cancel': { request: { id: string }; response: void }

  /**
   * The Host names in this PC's `~/.ssh/config` and the files its Include
   * lines name, without patterns, for the add-a-host dialog's pick list. Main
   * opens no other file there, reads nothing but Host and Include lines, and
   * writes nothing.
   */
  'remoteHosts:sshHosts': { request: void; response: SshConfigHosts }

  /**
   * The WSL distros the add-a-host dialog offers: this PC's, from its own
   * `wsl.exe --list --quiet` (Windows only), and each connected Windows
   * host's, from `ssh -o BatchMode=yes <target> wsl.exe --list --quiet`. A PC
   * with none, or no WSL, comes with the line wsl.exe or ssh wrote. Nothing
   * is started or changed on any computer.
   */
  'remoteHosts:wslDistros': { request: void; response: WslDistroList[] }

  /**
   * Adds a host by connecting to it: main mints its id and makes its first
   * connection through the user's own ssh or command, in its own client
   * folder, which pins the host's key once the handshake completes. Only then
   * is the host written into this device's hosts, and that connection is
   * kept for its link. A failure, or `remoteHosts:cancelAdd` before then,
   * stops it, removes the folder and writes nothing. No pairing code,
   * approval or role is asked or kept.
   */
  'remoteHosts:add': { request: HostAddRequest; response: HostAddOutcome }

  /** Stops the check or the first connection of the add-a-host attempt `attempt`, wherever it is. */
  'remoteHosts:cancelAdd': { request: { attempt: string }; response: void }

  /**
   * The user's Reconnect now: main's link to host `id` drops the wait it is
   * in and tries at once. Nothing else is sent to the host, and nothing from
   * before the drop is sent again.
   */
  'remoteHosts:reconnect': { request: { id: string }; response: void }

  /**
   * Forwards a port a session on a host on another computer listens on to
   * this PC's loopback, or answers the forward already open for it. Main
   * listens on 127.0.0.1 only, on the same number when it is free here and
   * on another free one when not, and carries each connection made to it
   * over its own link to that host (`sessions:port`), which connects only
   * to its own loopback, and only for a port that session's process tree
   * listens on. The forward closes when the session ends. Rejects with the
   * sentence to show when the host is not connected.
   */
  'forwards:open': { request: { host: string; session: number; port: number }; response: ForwardedPort }
  /** Every port forwarded now; changes arrive on `forwards:changed`. */
  'forwards:read': { request: void; response: ForwardedPort[] }

  'settings:read': { request: void; response: AppSettings }
  'settings:write': { request: SettingsPatch; response: AppSettings }

  /**
   * The settings the desktop keeps for itself: everything but what a host
   * keeps (`HOST_WORKSPACE_KEYS`), which a write refuses. A write applies the
   * theme and answers the desktop's own settings after.
   */
  'ownSettings:read': { request: void; response: AppSettings }
  'ownSettings:write': { request: Partial<AppSettings>; response: AppSettings }
  /** The desktop's own build, data folder and runtime versions. */
  'ownApp:info': { request: void; response: OwnAppInfo }
  /**
   * The latest lines of the desktop's own log, `main.log` beside the host's
   * `host.log` (`main/mainLog.ts`), for a session's `desktop_log`: at most
   * 500, oldest first, only those holding `word` in any case when one is
   * given, with what is shaped like a secret hidden. `lines` is null while
   * there is no log yet.
   */
  'ownLog:tail': { request: { lines: number; word?: string }; response: OwnLogTail }
  /**
   * The arrangements of panels this device keeps, one for each session, the
   * one changed last first, and whether the tabs of an earlier build were
   * brought over into them.
   */
  'ownArrangements:read': { request: void; response: OwnArrangements }
  /** Keeps one in place of the one its owner had. */
  'ownArrangements:write': { request: KeptArrangement; response: void }
  'ownArrangements:remove': { request: { host: string; owner: string }; response: void }
  /** What `from` owned is owned by `to`: a session known by another id. */
  'ownArrangements:rename': { request: { host: string; from: string; to: string }; response: void }
  /** Keeps what an earlier build's tabs became, once. False when that was done before. */
  'ownArrangements:bringOver': { request: { kept: KeptArrangement[] }; response: boolean }
  /**
   * Where the copy of the desktop's own database into the local host stands, which
   * main runs and keeps; changes arrive on `ownData:changed`.
   */
  'ownData:state': { request: void; response: OwnDataCopyState }

  /** The desktop's save dialog, then the profile's YAML written where it says. */
  'profileDialog:export': { request: { fileName: string; yaml: string }; response: ExportProfileResult }
  /** The desktop's open dialog, then the chosen file read. */
  'profileDialog:import': { request: void; response: ProfileFileChosen }

  /**
   * The pane layout the last run saved, which the host's restore offer is
   * placed by. Main keeps it; the window asks.
   */
  'windowSessions:lostLayout': { request: void; response: SavedPaneLayout | null }
  /**
   * How many sessions are running in this PC's host, whichever device started them: what stopping it ends. Rejects
   * with the link's sentence when the host cannot be reached.
   */
  'windowSessions:hostSessionCount': { request: void; response: number }
  /**
   * Stops this PC's host once the user has agreed: every session in it ends and is recorded as ended, and none is
   * offered back. The desktop connects again on its next request, which starts a
   * fresh host. Main holds the host link, so main sends the stop.
   */
  'windowSessions:stopHost': { request: void; response: void }
  /**
   * What Restart host to update would do to this PC's host, asked through a
   * bridge of main's own in place of a `hello`, so it reaches a host that
   * refuses this desktop: the floti there, its sessions, and how many the restart
   * ends. Changes nothing. Rejects with the sentence saying why when no host
   * answered.
   */
  'windowSessions:restartAsk': { request: void; response: LocalHostRestartOffer }
  /**
   * Restarts this PC's host on the floti this desktop carries, once the user has
   * agreed to what `windowSessions:restartAsk` said it ends: the host leaves
   * its sessions in its keeper and exits, main starts the carried floti and
   * connects, and every page connects again with nothing marked lost. Only
   * ever on the user's click; the desktop never restarts the host on its own.
   */
  'windowSessions:restartHost': { request: void; response: void }

  /** Rows from the last scan, for painting before a fresh one finishes. */
  'discovery:cached': { request: void; response: CachedProject[] }
  'discovery:scan': { request: ScanRequest; response: DiscoveryResult }

  /** Best guesses for a first-run scan root; may be empty. */
  'roots:suggest': { request: void; response: string[] }
  /** Native directory picker. Returns the roots after the addition. */
  'roots:add': { request: void; response: string[] }
  /** Adds a path already in hand - a suggestion accepted, a workspace created. */
  'roots:accept': { request: { path: string }; response: string[] }
  'roots:remove': { request: { path: string }; response: string[] }

  /**
   * First run. Setup is a *state*, not a wizard the app remembers having
   * shown: the pane is on screen whenever there is nothing to scan and no
   * completion stamp, so quitting halfway through leaves it exactly where it
   * was rather than dropping the user into an empty launcher.
   */
  'setup:status': { request: void; response: AgentSetup[] }
  /**
   * Pick an agent's executable by hand, for the machine where it is neither
   * on PATH nor in the usual place. The host runs the picked file for its
   * version before it keeps it, so a mis-click is a sentence rather than a pty
   * that opens and closes. Answers what setup finds of that agent after. With
   * `path` that program is checked and kept, and nothing is picked.
   */
  'setup:locateBackend': { request: { backend: string; path?: string }; response: AgentSetup }
  /** Stamps `firstRunCompletedAt`. The pane closing is a consequence of this. */
  'setup:complete': { request: void; response: AppSettings }

  /**
   * The guided first run's two windows. `openShell` is the setup window's
   * last word, once step 4 is done or setup is skipped: main opens the shell
   * (or brings the open one forward with the settings the setup window
   * wrote) and closes the setup window. `open` puts the walkthrough at a
   * step the setup window shows and opens it beside the shell: step 1 from
   * Settings > Keyboard's Show walkthrough, step 4 from Back on step 5.
   * A step past 4 is read as 1. The step itself is the `walkthrough` setting.
   */
  'walkthrough:openShell': { request: void; response: void }
  'walkthrough:open': { request: { step: WalkthroughStep }; response: void }

  /** A directory chosen by the user, without doing anything with it yet. */
  'path:chooseDirectory': { request: { title?: string }; response: { path: string | null } }
  /**
   * The same for a program. Used by the terminal settings' "Choose…" row, for
   * a shell that is installed somewhere `where.exe` does not look. `any`: any
   * file is meant, as for one a message names.
   */
  'path:chooseFile': { request: { title?: string; any?: boolean }; response: { path: string | null } }

  /**
   * Scaffold a workspace, or turn a folder that already holds repositories into
   * one. The new workspace becomes a scan root in the same call, because a
   * workspace the user cannot see is not one they created.
   *
   * `template` applies in `'new'` mode only. Absent or `starter` writes Starter,
   * the built-in template - `workspace.yaml`, an empty `repos/` and an
   * `AGENTS.md` naming the workspace - and anything else names a directory in
   * the templates directory, whose tree is written into the new workspace.
   * Converting is deliberately template-free: it writes only a manifest into a
   * folder somebody already has, and a layout written into their work is not a
   * scaffold.
   */
  'workspace:create': {
    request: { mode: 'new' | 'convert'; dir: string; name?: string; template?: string }
    response: CreateWorkspaceOutcome
  }

  /**
   * The picker's rows: Starter first and always, then whatever is in the
   * templates directory. A template whose `template.yaml` cannot be read is
   * left out with a sentence in `problems` rather than breaking the list.
   */
  'template:list': { request: void; response: TemplateListing }
  /**
   * What "What gets written" shows. Answered from the same walk that does the
   * writing, so the dialog cannot describe a layout the writer would not
   * produce - which is what the hardcoded three-line list could do.
   */
  'template:preview': {
    request: { template: string; mode?: 'new' | 'convert' }
    response: TemplatePreview
  }

  /**
   * Authoring, which is the half of templates a file explorer cannot do.
   *
   * A template is a plain directory the user can open in any editor, so there
   * is deliberately **no in-app file editor** on this family and no channel
   * that reads or writes an arbitrary file inside one - `shell:showItem` opens
   * the folder and their own editor takes it from there. What is here is what
   * Explorer has no idea about: the metadata the picker reads, the `.tpl`
   * convention, copying in a skill the user already wrote, and freezing a
   * whole workspace into a layout.
   *
   * Every write behind these lands **inside the templates directory and
   * nowhere else** (`assertTemplateWritable`), and `template:import` reads its
   * sources - `~/.claude` among them - without writing a byte back. That is
   * the CLAUDE.md rule about `~/.claude` unchanged, not a second exception to
   * it.
   */

  /** One template's files, with what a workspace would receive each one as. */
  'template:detail': { request: { template: string }; response: TemplateDetail }
  /** Scaffolds a `template.yaml` and an empty tree. No starter files. */
  'template:create': {
    request: { name: string; label?: string; description?: string }
    response: TemplateWriteResult
  }
  /** Moves the directory. The id *is* the folder name, so this is the rename. */
  'template:rename': { request: { template: string; name: string }; response: TemplateWriteResult }
  /**
   * Removes the directory, unlinking any reparse point rather than walking it.
   * Final: a template holds whatever its author put there, including bytes the
   * snapshot table cannot hold, so there is no undo behind this one.
   */
  'template:delete': { request: { template: string }; response: TemplateDeleteResult }
  /** The metadata form: `label` and `description`, not raw YAML. */
  'template:metadata': {
    request: { template: string; label: string; description: string }
    response: TemplateWriteResult
  }
  /** Renames one file to `x.tpl`, which is how it opts in to substitution. */
  'template:substitute': {
    request: { template: string; path: string }
    response: TemplateWriteResult
  }
  /**
   * Copies chosen entries of a `.claude` tree into a template, as plain files.
   *
   * The sources are named by the paths `config:tree` reports for `scopePath`,
   * which is the one seam that can name them - `ClaudeInventory` is counts and
   * carries no names at all. The scope is resolved and the tree re-read in the
   * main process, so what a skill *is* - a directory, not one file - is decided
   * from the disk rather than from a list the renderer sent.
   */
  'template:import': {
    request: { template: string; scopePath: string; paths: string[] }
    response: TemplateImportResult
  }
  /**
   * What "Save as template" would copy, before anything is copied.
   *
   * Top-level entries with the recursive file count and byte size of each, so
   * the dialog states the total before writing - a workspace with repositories in
   * it is gigabytes, and the number is what stops that being a surprise.
   */
  'template:folderPreview': {
    request: { dir: string; kind: FolderTemplateKind }
    response: FolderTemplatePreview
  }
  /** Copies the ticked entries in and writes a `template.yaml` over them. */
  'template:fromFolder': {
    request: {
      dir: string
      kind: FolderTemplateKind
      name: string
      label: string
      description: string
      include: string[]
    }
    response: SaveFolderAsTemplateResult
  }

  /*
   * The network posture, kept beside the channels it governs. The update
   * check it names is the host's (`update:check` in `crates/floti-protocol`).
   *
   * **The host's update check, at most once a day to floti.dev and to the
   * GitHub release it names, is the only request Floti makes on its own
   * initiative, but for one: on Linux, and on Windows where it has no
   * spelling checker for your language, the app downloads that language's
   * dictionary from Google once.
   * Everything else on the network happens because you asked for it: Check
   * now and Update ask the host to check or to update, the browser pane
   * fetches the page you navigate to, a plugin you added reaches the hosts
   * its manifest names, and a host you added on another computer is reached
   * through your own ssh, or the command you gave. With Allow phone access from
   * any network on, which it is not until you turn it on, the host contacts
   * all of iroh's public relays to find the nearest and stays connected to that
   * one, or uses only your own relay if you set one. A relay passes your phone's
   * traffic on and cannot read it. While a phone of yours has notifications on,
   * the host sends each one to Floti's push relay, or to the one you set, which
   * hands it to that phone's push service, Google's or Apple's. Both the relay
   * and the push service see that a message was sent and when, and only the
   * phone can read it. Speech dictation, which is off until you turn it on,
   * downloads its speech model from Hugging Face and its engine from GitHub
   * once, and then writes down what you say on that computer. Improved
   * dictation, off until you turn it on too, downloads a language model and
   * its engine from the same two places once, and runs on that computer.
   * llama.cpp, which runs local models, is downloaded from GitHub once, when you
   * ask for it, and runs the models on that computer. When it looks for local
   * models, Floti asks at ports 11434, 1234 and 8080 of that computer alone
   * whether Ollama, LM Studio or llama.cpp runs there, and asks any model server
   * whose address you added.**
   *
   * **Floti listens only on this machine.** Its windows reach the local host
   * over the host's local socket, which only your OS account can open. The
   * local host listens on `127.0.0.1` for its sessions' agent tools and local
   * models, behind a token minted for each session and revoked when it ends,
   * and holds no port for them while no session can use either. llama.cpp's
   * server listens there too while a model is in use, and answers the host
   * alone. Floti's own process listens on `127.0.0.1` only for a port you
   * forwarded from a session on another computer, and closes it when that
   * session ends. With Allow phone access from any network on, the host also
   * has a UDP port other computers can send to, so that your phone can connect
   * directly: it leads to this computer's own SSH server, only for a phone
   * that has the address the host gave it, and to the host itself, only for a
   * phone you added with a code the host showed. With Share web pages on,
   * which it is not until you turn it on, the Tailscale on that computer opens
   * the web pages your sessions serve there, and any other server of theirs
   * and any artifact that you or an agent shares, to everyone on your tailnet,
   * and the computer's name becomes public in certificate records. While an
   * artifact is shared, the host also listens on `127.0.0.1` to serve the
   * shared artifacts and nothing else. Nothing is public by itself: a public
   * link is made only when you or an agent asks for one, and anyone on the
   * internet who has it can open that server until it ends, or that artifact
   * until the link is stopped.
   *
   * That is the whole network posture, and it is written identically here, in
   * the README, in docs/PACKAGING.md and in SPEC 5. If it moves again, all four
   * move together - CLAUDE.md says so, and the reason is that four copies of a
   * claim about what an app does to the network is four chances to ship a lie.
   * The first sentence replaced "the only outbound connection the app's own
   * process opens" when the browser pane landed, because a browser makes that
   * false.
   *
   * What Floti *contacts* and where it *listens* are stated apart. A listener
   * on loopback contacts nothing, so the agent tools' endpoint (the host's,
   * `crates/host/src/agent_tools`, serving the browser tools, the
   * session-awareness tools, the child-session tools and each plugin's on one
   * port) and a forwarded port
   * (`forwards:open`, `main/host/forwards.ts`, carried over main's own link to
   * a host the user added) are said in the second paragraph and leave the
   * first alone.
   *
   * Plugins did move the first sentence, by its last clause: a plugin's
   * background can fetch with nobody pressing anything, so the sentence says
   * whose initiative that is - the plugin the user added - and how far it
   * reaches: the origins in its manifest, through `floti.fetch` (the host's
   * `plugins/net`), every redirect hop checked again. A plugin's programs and
   * service run with the user's rights and are not confined, and a service
   * listens on loopback for its own plugin; the four places say both.
   *
   * The update check is the host's: while its `updateCheck` setting is on, a
   * host running floti installed on its own reads floti.dev's signed
   * `update.json` at most once a day and installs a newer floti
   * (`crates/host/src/update/background.rs`). The app asks nothing: it hears
   * of a newer release on the host's `update:state`, and Check now and Update
   * are requests to that host (`update:check`, `update:install`), which
   * contacts the release. A dev or check run's host checks nothing and says
   * so there.
   *
   * The relay is the host's too (`crates/host/src/route`): while its
   * `reachAnywhere` setting is on it contacts all of iroh's public relays to
   * find the nearest and joins that one, or only the one in `reachRelay`. Off,
   * there is no socket and no lookup. Asking for a code that adds a phone
   * (`phones:code`) turns it on.
   *
   * Sharing is the host's too (`crates/host/src/server/features/shares`):
   * while its `sharePages` setting is on it runs the user's own `tailscale`,
   * and Floti itself still listens nowhere but on loopback. Off, no command is
   * run.
   *
   * Phones' notifications are the host's as well (`crates/host/src/push`):
   * while a phone is registered over `push:register`, each is posted to the
   * relay in `pushRelay`, sealed for that phone. With none registered there is
   * no client, connection or lookup.
   *
   * Check now keeps no throttle. It is a person pressing something, and a
   * deliberate act that silently did nothing would be worse than no button.
   * It works with `updateCheck` off: the setting governs whether anything
   * asks by itself, not whether the user may.
   */

  /** What `theme: 'system'` currently resolves to on this machine. */
  'theme:resolved': { request: void; response: ResolvedTheme }
  /**
   * The theme on screen, every token resolved. The renderer asks for it before
   * its first paint, so a window opening in Daylight never shows a frame of
   * Nocturne; after that, `theme:changed` carries the same shape.
   */
  'theme:current': { request: void; response: ThemeState }
  /** Built-in and user themes, and the files that could not be read as one. */
  'themes:list': { request: void; response: ThemeListing }
  /**
   * Opens the themes directory in the file manager, creating it (and its
   * README) first if somebody deleted it.
   */
  'themes:openFolder': { request: void; response: void }
  /**
   * Writes a complete copy of a theme into the themes directory and shows it
   * in the file manager. The answer is the new file's path.
   */
  'themes:duplicate': { request: { id: string }; response: { file: string } }

  /** Open a path in the OS file manager. */
  'shell:showItem': { request: { path: string }; response: void }

  /**
   * Spawn a hosted `claude`. Rejects with a readable message when the CLI
   * cannot be found or the pty will not open - the renderer has nowhere else to
   * learn that, and a panel holding a terminal that never started is worse than
   * no panel.
   */
  'session:start': { request: StartSessionRequest; response: SessionRecord }
  /**
   * The new-session launcher's one call: a folder, a profile, a permission
   * mode, or a conversation to reopen. Rejects with a sentence for the reasons
   * `session:start` and `history:resume` do.
   */
  'session:launch': { request: LaunchSessionRequest; response: LaunchedSession }
  /**
   * Gives a session its next turn as the user wrote it here, with the pictures
   * brought on `session:picture`. The host types it in once the session can take
   * one, never over what a person is typing. This channel and those below are
   * what a session's chat asks, in the protocol's own shapes.
   */
  'session:enqueue': { request: P.EnqueueMessageRequest; response: P.EnqueuedMessage }
  /** Takes back a queued text that was not typed in yet. */
  'session:cancelQueued': { request: P.CancelQueuedRequest; response: P.CancelledMessage }
  /** Gives the agent a queued text during the turn it waits for. */
  'session:sendNow': { request: P.SendNowRequest; response: P.SentNow }
  /** A piece of a picture that goes with a session's next turn. */
  'session:picture': { request: P.SessionPictureRequest; response: P.ReceivedPicture }
  /** Answers the prompt a session waits on with one of the answers the host says it has. */
  'session:answerPrompt': { request: P.AnswerPromptRequest; response: P.AnsweredPrompt }
  /** Stops the turn a session's agent is in. */
  'session:interrupt': { request: P.SessionInterruptRequest; response: P.InterruptedSession }
  /** The commands and skills a session takes. */
  'session:commands': { request: P.HostSessionKey; response: P.SessionCommand[] }
  /** The blocks of a session's conversation before one the window has. */
  'conversation:before': { request: P.ConversationBeforeRequest; response: P.ConversationPage }
  'session:fileEdits': { request: P.FileEditsRequest; response: P.FileEditsPage }
  /** Takes the link to a plugin's page away from one session's list. */
  'session:takeLink': { request: P.TakeLinkRequest; response: null }
  /** One picture of a conversation's block, a piece at a time. */
  'conversation:picture': { request: P.ConversationPictureRequest; response: P.PicturePiece }
  /**
   * The sessions the last run was hosting when it stopped without shutting
   * down, or null when there are none or they have been answered for.
   */
  'session:restorable': { request: void; response: RestoreOffer | null }
  /**
   * Reopens the ones asked for and answers the offer; asking for none is "not
   * now". Rejects only when it was already answered - a session that could not
   * be reopened is in `failed`, with its reason.
   */
  'session:restore': { request: RestoreSessionsRequest; response: RestoreSessionsResult }
  /** Terminate and forget. Confirms first if the process is still alive. */
  'session:close': { request: CloseSessionRequest; response: CloseSessionResult }
  /** Sessions this main process is currently hosting, for a renderer reload. */
  'session:list': { request: void; response: SessionRecord[] }
  /**
   * What every hosted session is doing, out of Claude Code's own registry.
   *
   * A request as well as an event, for the reason `session:list` is one: a
   * renderer reload adopts main's sessions back, and a strip that adopted the
   * panels without their dots would sit blank until the next transition - which
   * for an idle session is however long until somebody types.
   */
  'session:activity': { request: void; response: SessionActivityState[] }
  /**
   * Every live Claude Code session on this machine, the desktop's own marked.
   *
   * **Machine-wide on purpose**, and the reason is the one the whole surface
   * exists for: a `claude` started in Windows Terminal collides with a working
   * tree exactly as hard as a panel does. It is read out of the registry the CLI
   * keeps for its own purposes and joined to the desktop's rows here in main, where
   * the pty pids live.
   *
   * A request as well as an event, for the reason `session:list` is one: a
   * renderer that has just mounted needs the answer without waiting out a poll.
   */
  'sessions:overview': { request: void; response: SessionsOverview }
  /**
   * What each hosted session is holding: its process tree and its ports.
   *
   * Hosted only, and that is not a limitation to be fixed. The desktop spawned the
   * pty, so the tree under it is the desktop's own process tree; for a session it did
   * not spawn there is no such claim to make, and asking the machine about
   * somebody else's process tree would be a different thing entirely.
   *
   * Answers with whatever the last pass produced. The pass runs only while
   * something is watching (`sessions:watch`), so this is empty rather than
   * stale before the first one.
   *
   * The host runs the pass over its sessions and this answers the host's
   * last set: it waits for the desktop's first
   * connect rather than answering empty, and rejects with the sentence saying
   * the host could not be reached, so the pane paints Unknown, never
   * "nothing there".
   */
  'sessions:resources': { request: void; response: SessionResources[] }
  /**
   * Rename a session's panel. Answers with the row as main now holds it, which is
   * what the window adopts - the same shape `settings:write` uses, so a label a
   * validator normalised cannot drift from what was stored.
   */
  'session:rename': { request: RenameSessionRequest; response: SessionRecord }
  /**
   * Chooses what the user's phones are told of a session. The host keeps it
   * for every device and answers with the row as it now is; rejects with its
   * sentence when it was not kept.
   */
  'session:setNotify': { request: SetNotifyRequest; response: SessionRecord }
  /**
   * Shows a session its agent runs in the background in a new panel, in the
   * session's folder: the panel runs the agent's own attach (`claude attach
   * <job>`) and draws nothing of its own. Rejects with a sentence when the
   * session is no longer running or its backend has no background sessions.
   */
  'session:openBackground': { request: OpenBackgroundRequest; response: SessionRecord }
  /**
   * Ends a background session through the agent's own stop (`claude stop
   * <job>`), which keeps its conversation, with no window. Rejects with the
   * agent's own words when the stop failed.
   */
  'session:stopBackground': { request: BackgroundSessionRequest; response: void }

  /**
   * A plain terminal's shell, opened in the folder it is given. Not a session: no row, no history, no
   * notification (see main/pterm.ts). Opening an already-open path reattaches
   * to the shell it has, unless it is `separate`.
   */
  'pterm:open': {
    request: {
      path: string
      cols: number
      rows: number
      /**
       * Open this pane under a specific executable. Absent means the host's
       * `terminalShell` setting, and failing that the first shell the host finds.
       */
      shell?: string
      /** A shell of its own, for a terminal panel, rather than the folder's one. */
      separate?: boolean
      /**
       * A terminal that is open on the host already, whichever device opened
       * it: it is drawn here too, and none is opened. Rejects when it has ended.
       * Known by its number and when it started, as the host lists it: a host
       * that starts anew uses its numbers again.
       */
      join?: { id: number; startedAtMs: number | null }
    }
    response: {
      id: number
      /** The executable actually running, which its panel's head shows. */
      shell: string
      /** What was asked for when that is not what runs; null when they agree. */
      requested: string | null
      problem: string | null
    }
  }
  /**
   * Kill the shell. Called when the project's page closes, not when it hides.
   * With `keep` this window only lets go of it, and it runs on. `startedAtMs`
   * names one that need not be drawn here, as its host lists it: one its host no
   * longer has is closed already. Rejects where the host would not end it.
   */
  'pterm:close': { request: { id: number; keep?: boolean; startedAtMs?: number | null }; response: void }
  /**
   * Shells this machine has, for the picker in Settings that sets the default. Probed once per process - the
   * answer is a property of the installation, not of the desktop's state.
   */
  'pterm:shells': { request: void; response: DetectedShell[] }
  /**
   * Whether a path the user typed is a shell the host can run, checked the
   * way the shells it finds are: there is a file there, looked at without
   * following it, so an app execution alias the system file dialog refuses
   * passes. The answer has the shell or a sentence saying why not.
   */
  'pterm:checkShell': {
    request: { path: string }
    response: { shell: DetectedShell | null; problem: string | null }
  }

  'profile:list': { request: void; response: Profile[] }
  /** Create or update. Returns the problems instead of throwing for a draft
   * the form should show errors against rather than a dialog. */
  'profile:save': { request: SaveProfileRequest; response: SaveProfileResult }
  'profile:delete': { request: { id: number }; response: { deleted: boolean } }
  /** Puts a deleted profile back under its own id. Returns the problems, as a save does. */
  'profile:restore': { request: Profile; response: SaveProfileResult }
  /** Rewrites the pin order from the given ids; anything omitted is unpinned. */
  'profile:pin': { request: { ids: number[] }; response: Profile[] }
  /** Native save dialog, then the YAML. */
  'profile:export': { request: { id: number }; response: ExportProfileResult }
  'profile:import': { request: void; response: ImportProfileResult }
  /**
   * Synthesise the overlays and spawn. Rejects with a readable message for the
   * same reason `session:start` does.
   */
  'profile:launch': { request: LaunchProfileRequest; response: LaunchedProfile }

  /**
   * The session index over `~/.claude/history.jsonl`. Read-only: the desktop
   * mirrors that file and never writes to it.
   */
  'history:summary': { request: void; response: HistorySummary }
  'history:sessions': { request: HistoryQuery; response: HistoryPage }
  'history:prompts': { request: { sessionId: string }; response: HistoryPrompt[] }
  'history:projects': { request: void; response: HistoryProject[] }
  /** Forces a pass now. The index also keeps itself current; this is the button. */
  'history:refresh': { request: void; response: HistorySummary }
  /**
   * Names one session by hand, or clears the name it was given.
   *
   * The one write on this family of channels, and it goes nowhere near
   * `history.jsonl` - it lands in `history_names`, a table of the desktop's own that
   * the index never rebuilds. Null, or whitespace, clears it and the row goes
   * back to the title derived from its prompts. Resolves null for a session id
   * the index does not have, rather than writing a name nothing joins to.
   */
  'history:rename': {
    request: RenameHistorySessionRequest
    response: HistorySession | null
  }
  /**
   * Reopens the conversation on the backend that ran it, with its own resume
   * command (`claude --resume <id>`), in the directory history recorded. Rejects
   * with a readable sentence when the transcript or the directory has gone,
   * rather than opening a panel that prints "No conversation found" and exits.
   */
  'history:resume': { request: ResumeSessionRequest; response: ResumedSession }

  /**
   * The transcript archive: the conversations the desktop kept after Claude Code
   * deleted them.
   *
   * Read-only in both directions, and in two senses. The desktop never writes to
   * `~/.claude` to build this - `main/archive.ts` only ever reads - and the
   * window can only read it back: there is no channel here that captures,
   * deletes or re-runs anything, because none of those is the window's to
   * decide. What the window may change is the ceiling, and that is an ordinary
   * `settings:write`.
   *
   * This is what CLAUDE.md's Scope paragraph was amended for. The desktop still
   * renders nothing for a **live** session; an archived transcript is a record
   * on disk that Claude Code is about to remove, and nothing on this channel is
   * ever in the path of a running session.
   */
  'archive:conversation': {
    request: { sessionId: string }
    response: ArchivedConversation | null
  }
  /** Sessions, messages and bytes against the ceiling. What Settings states. */
  'archive:stats': { request: void; response: ArchiveStats }

  /** Gives the host another address to be reached by from anywhere; the one before ends for every phone that came by it. */
  'route:newAddress': { request: void; response: void }

  /**
   * Shares the server a session runs on `port`, whatever it serves, or stops:
   * by its `public` link, or the one on the tailnet. Rejects with why it was not.
   */
  'shares:ask': { request: { session: number; port: number; share: boolean; public: boolean }; response: void }
  /** Looks at the host's computer and in its model folders again. What it finds is in `localModels:status`. */
  'localModels:look': { request: void; response: void }
  /** Downloads llama.cpp there, going on where a stopped or failed download broke off. */
  'localModels:download': { request: void; response: void }
  'localModels:stopDownload': { request: void; response: void }
  /** Deletes the llama.cpp the host downloaded. Refused while a model answers. */
  'localModels:removeProgram': { request: void; response: void }
  /** Takes a model out of memory. Refused while it answers. */
  'localModels:unload': { request: P.LocalModelRequest; response: void }
  'localModels:setOptions': { request: P.LocalModelSetOptionsRequest; response: void }

  /**
   * The pages agents made that a host keeps (`crates/host/src/server/features/artifacts`): one's versions, the newest
   * first, what a version is made of, one of its files a piece at a time, and its picture. A version never changes.
   * Each rejects with a sentence for an artifact or a version that is not there, but `artifacts:file`, which answers 404.
   */
  'artifacts:versions': { request: { artifact: string }; response: readonly ArtifactVersion[] }
  'artifacts:files': { request: { artifact: string; version: number }; response: ArtifactFiles }
  'artifacts:file': {
    request: { artifact: string; version: number; path: string; offset: number }
    response: ArtifactFile
  }
  /** With `draw`, gives the version a picture, which is kept unless it has one, and answers null. */
  'artifacts:picture': {
    request: { artifact: string; version: number; draw?: Uint8Array }
    response: ArtifactPicture | null
  }
  'artifacts:delete': { request: { artifact: string }; response: void }
  /** Brings back one an agent deleted, with its versions and links, while its host still holds it. */
  'artifacts:restore': { request: { artifact: string }; response: void }
  /** Shares it by a link, `public` for anybody or on the tailnet, or stops. What came of it is in `shares:state`. */
  'artifacts:share': { request: { artifact: string; share: boolean; public?: boolean }; response: void }
  /**
   * What the window shows in a part of itself, in its own pixels, as a JPEG
   * for an artifact's picture; null when it is drawing nothing, as minimized.
   * `window` names a panel window to take it of instead.
   */
  'artifactView:capture': {
    request: { x: number; y: number; width: number; height: number; window?: string }
    response: Uint8Array | null
  }
  /** How many ms ago somebody pressed a button in the window, its frames included; null when nobody has. */
  'artifactView:pressedAgo': { request: void; response: number | null }
  /**
   * Where the page of an artifact's frame is scrolled to, which its window cannot read, or puts it at `to`. Null when there is no such frame.
   * With `follow` that page, or a plugin's, tells its window by itself from now on (`shared/frameScroll.ts`).
   */
  'artifactView:scroll': { request: { url: string; to?: ScrolledPart[]; follow?: boolean }; response: ScrolledPart[] | null }

  /**
   * A draft, tokenised for an editor's underlay.
   *
   * One channel for both editors, because there is one editor component and one
   * highlighter. It takes the source rather than a path to read: what is being
   * coloured is what is in the box, which is not on disk and may never be.
   *
   * Read-only in the strongest sense: it opens no file and writes none.
   *
   * The window debounces this and drops stale answers against a revision
   * counter; nothing here is on the path between a keystroke and a glyph.
   */
  'editor:highlight': {
    request: { path: string; source: string }
    response: EditorHighlight
  }

  /**
   * What composition reads of an agent's config, and nothing writes: the
   * scopes and their trees a template imports from, and the effective view of
   * what a profile composes. Every agent's config directory is read-only to
   * Floti; the agent's own commands edit it.
   */
  'config:scopes': { request: void; response: ConfigScope[] }
  'config:tree': { request: { scopePath: string }; response: ConfigTree }
  'config:effective': { request: EffectiveViewRequest; response: EffectiveView }

  /**
   * Notes and artifacts opened from the Files view, and Ctrl+P's text search.
   * Rendering happens here rather than in the window:
   * shiki's grammars are megabytes the browser bundle must not carry, and a
   * live preview that re-parsed a 21 KB note on the UI thread per keystroke
   * would be the one place in the app that stutters.
   */
  'content:scopes': { request: void; response: ContentScope[] }
  /** A file, its bytes, and - for markdown - the HTML it renders to. */
  'content:document': {
    request: { scopePath: string; path: string }
    response: ContentDocument
  }
  /** The same render for text that is not on disk yet: the split preview. */
  'content:render': {
    request: { scopePath: string; path: string; source: string }
    response: RenderedMarkdown
  }
  'content:search': {
    request: { scopePath: string; query: string }
    response: ContentSearchResult
  }
  /**
   * Saving a note: snapshotted first, and refused as a conflict when the file
   * on disk is not the one the editor opened.
   */
  'content:write': { request: WriteConfigRequest; response: WriteConfigResult }
  'content:snapshots': {
    request: { scopePath: string; path: string }
    response: ConfigSnapshotMeta[]
  }
  'content:restore': { request: { id: number; path: string }; response: WriteConfigResult }
  /**
   * Mints the URL a sandboxed frame may load an HTML artifact from. The
   * renderer never builds this URL itself: a frame can only reach a directory
   * the main process pinned to a token it issued for a file the user opened.
   */
  'content:artifact': {
    request: { scopePath: string; path: string }
    response: { url: string; token: string }
  }
  /**
   * Resolves a `[[wikilink]]` a *frame* clicked.
   *
   * The one caller that cannot resolve its own links. A rendered note has its
   * links resolved before the HTML reaches the window; an HTML artifact runs in
   * a sandbox with an opaque origin that is deliberately told no paths, so it
   * posts the target's name out and this answers with the file. `from` is the
   * artifact, which is how `[[index]]` prefers the one in its own directory.
   */
  'content:wikilink': {
    request: { scopePath: string; target: string; from: string }
    response: { path: string | null }
  }

  /**
   * Hands a link in a rendered note, or one Ctrl+clicked in a terminal, to the
   * OS browser.
   *
   * Needed because the alternative is nothing: `will-navigate` is prevented and
   * `setWindowOpenHandler` denies, so an `https://` link in a note is inert
   * without this. Restricted to http, https and mailto in the handler - a note
   * and a terminal's output are content, and `shell.openExternal` on an
   * arbitrary scheme is a way to run a program.
   */
  'shell:openExternal': { request: { url: string }; response: { opened: boolean } }

  /**
   * The Files view: a project's tree with git's letters on it, one file read
   * beside the session changing it, and every file for Ctrl+P. Every request
   * names a `root`, which main checks is a folder it knows before listing or
   * reading anything under it.
   *
   * Read-only, all of it. The file view is for reading; VS Code is one click
   * away for editing, and is not racing an agent's writes.
   */
  'files:dir': { request: { root: string; relPath: string }; response: ContentDirListing }
  'files:status': { request: { root: string }; response: FilesStatus }
  'files:read': { request: { root: string; path: string }; response: FileView }
  'files:list': { request: { root: string }; response: FileListing }
  /**
   * The roots the window has on screen, all of them, each time the set
   * changes. Main watches those and lets go of any other, so a reloaded window
   * cannot leave watches behind it.
   */
  'files:watch': { request: { roots: string[] }; response: void }
  /**
   * The git worktrees Floti made for a project's agents: each folder under
   * `<repo>/.floti/worktrees`, and no other worktree of the repository, with
   * the session that last worked there and whether it has uncommitted changes.
   * The host answers; a project it does not know is refused with a sentence,
   * and one outside a repository has none.
   */
  'worktrees:list': { request: { project: string }; response: AgentWorktree[] }
  /**
   * The host's agents as a launcher offers them, the files it could not load,
   * and its installed agent backends: what the Agent and Backend pickers list.
   * The host answers from its agents folder as it reads now.
   */
  'agents:list': { request: void; response: LaunchAgents }
  /** One agent's file on the host: its whole text and hash, and its problems. */
  'agents:read': { request: { name: string }; response: AgentFileText }
  /**
   * Writes a whole text under an agent's name, or renames one to it, once the
   * host parses it as an agent and the file is the one read at `expectedHash`
   * (null for an agent the window believes has no file).
   */
  'agents:write': {
    request: { name: string; text: string; expectedHash: string | null; renameFrom: string | null }
    response: AgentChangeResult
  }
  /** Removes an agent's file, keeping its text on the host for `agents:restore`. */
  'agents:delete': { request: { name: string; expectedHash: string | null }; response: AgentChangeResult }
  /** Undoes the newest change the host kept for an agent: a toast's Undo. */
  'agents:restore': { request: { name: string }; response: AgentChangeResult }
  /** Writes a shipped agent the folder lacks. */
  'agents:addShipped': { request: { name: string }; response: AgentChangeResult }
  /**
   * Removes one agent worktree with git, keeping its `agent/<name>` branch and
   * the work on it. One a running session works in, one with uncommitted
   * changes and a folder that is none of the project's agent worktrees are
   * refused in a sentence and left as they are.
   */
  'worktrees:remove': { request: { project: string; folder: string }; response: AgentWorktreeRemoval }
  /** Adds a panel to a group on its host, for every device. One that is there already is answered as it is. */
  'panels:add': { request: P.PanelAddRequest; response: P.KeptPanel }
  /** Keeps a panel, so that nothing opened later takes its place on any device. */
  'panels:keep': { request: P.PanelRequest; response: void }
  /** Takes a panel away on every device. It ends nothing. */
  'panels:remove': { request: P.PanelRequest; response: void }
  /** Makes a group with these sessions, each by its `thread`. */
  'groups:add': { request: P.GroupAddRequest; response: P.KeptGroup }
  'groups:rename': { request: P.GroupRenameRequest; response: void }
  /** Removes a group with its panels. It ends no session and no terminal. */
  'groups:remove': { request: P.GroupRequest; response: void }
  /** Puts the groups in an order. Those it does not name follow in the order they had. */
  'groups:order': { request: P.GroupOrderRequest; response: void }
  /**
   * Dismisses a limit or error notice standing on the host, for every window.
   * A needs-you notice goes by itself when its child stops waiting, and one
   * already gone is left as it is.
   */
  'notices:dismiss': { request: { id: string }; response: void }
  /**
   * Lets one parent start more children after its starts limit refused it: as
   * many more as the starts setting says (`added`), for that parent alone. Its
   * starts notice goes.
   */
  'notices:allowMore': { request: { parentId: number }; response: { added: number } }
  /** VS Code's name here, or null where nothing on this machine opens `vscode://`. */
  'files:editor': { request: void; response: { name: string | null } }
  /**
   * Opens a file in VS Code, at a line when there is one, through its own
   * `vscode://` handler - no process spawned by the desktop, no `code` on the PATH
   * needed.
   */
  'files:openInEditor': {
    request: { path: string; line: number | null }
    response: { opened: boolean }
  }

  /** The terminal pane's clipboard, routed through Electron rather than the
   * async DOM Clipboard API, which needs a permission prompt and a focused
   * document - neither of which a hosted TUI can rely on.
   *
   * Both say whether the clipboard let them through (`main/clipboard.ts`): on
   * Windows a program holding it open refuses everyone else, and the surface
   * that copied or pasted says it could not. */
  'clipboard:read': { request: void; response: ClipboardRead }
  'clipboard:write': { request: string; response: { outcome: ClipboardWriteOutcome } }

  /**
   * The browser pane.
   *
   * Every one of these addresses a view by id, because the view is main's and
   * the window holds nothing but a rectangle and a number - the same shape the
   * session channels have, for the same reason. What is deliberately *not* here
   * is a channel that hands main a URL to fetch on its own: every navigation
   * behind these is a page the user asked for, in a view they opened.
   *
   * The whole family goes through `browserReachAllows`, in `@floti/core`, and
   * nothing here re-implements any part of it - see `main/browser.ts`.
   */

  /**
   * Make a view. `url` is optional: a new page with no address is an empty pane
   * with the caret in the address bar, which is what a new page should have.
   * `project` is the project the page was opened beside, and it is what the
   * remembered per-project URL is keyed on.
   */
  'browser:open': {
    /**
     * `forAgent` for one an agent asked for, or that was held so before it was closed: it is the user’s page, held to an agent's reach too until the user sends it somewhere.
     * `was` is the number of the page that was closed at this address, whose scroll place this one takes up.
     */
    request: { url?: string; project?: string | null; forAgent?: boolean; was?: number }
    response: { state: BrowserState | null; problem: string | null }
  }
  /**
   * Go somewhere. Takes what was **typed**, not a URL: turning `3000` into
   * `http://localhost:3000/` and refusing a word rather than searching for it
   * are decisions about the address bar, and they are made in one place
   * (`resolveBrowserAddress`) so the pane and an agent cannot disagree.
   */
  'browser:navigate': { request: { id: number; input: string }; response: BrowserState | null }
  'browser:back': { request: { id: number }; response: BrowserState | null }
  'browser:forward': { request: { id: number }; response: BrowserState | null }
  /** `hard` reloads ignoring the cache - what a stale dev server asset wants. */
  'browser:reload': { request: { id: number; hard?: boolean }; response: BrowserState | null }
  /** Destroys the view. The page closing is what calls this, like `disposeShell`. */
  'browser:close': { request: { id: number }; response: void }
  /**
   * Every view, or one of them.
   *
   * With no id it is the adopt list, and it is here for the reason
   * `session:list` is: a renderer reload (dev HMR, a crashed render process)
   * leaves main holding views the new window has never heard of, and a strip
   * that forgot them would leave live pages painting over the app with no page
   * to close.
   */
  'browser:state': { request: { id?: number }; response: BrowserState[] }
  /**
   * Run an expression in the page and answer with what it evaluated to.
   *
   * The console panel's input line, and the same plumbing M17's
   * `browser_evaluate` needs - built once here so that milestone exposes it
   * rather than writing a second one. The answer is a **string**: whatever a
   * page returns has to cross a process boundary, and "it did not serialise" is
   * a thing the panel should print rather than a rejected promise.
   */
  'browser:eval': {
    request: { id: number; source: string }
    response: { ok: boolean; value: string; error: string | null }
  }
  /**
   * The first DevTools in the desktop, scoped to one view's own web contents and
   * opened detached - docked would put a second, Chromium-owned rectangle
   * inside the window and join the bounds problem this pane already has.
   */
  'browser:devtools': { request: { id: number }; response: BrowserState | null }
  /** `webContents.findInPage`. What it found arrives on `browser:changed`. */
  'browser:find': {
    request: { id: number; query: string; forward?: boolean }
    response: void
  }
  'browser:stopFind': { request: { id: number }; response: void }
  'browser:zoom': { request: { id: number; level: number }; response: BrowserState | null }
  'browser:width': { request: { id: number; width: BrowserWidth }; response: BrowserState | null }
  /**
   * `session.clearStorageData()` for this view's partition, so an auth flow can
   * be tested twice. It clears the **shared** browser profile, because there is
   * one - see `main/browser.ts` - so the pane asks first.
   */
  'browser:clearStorage': { request: { id: number }; response: BrowserState | null }
  /** The ring buffer, for a panel that has just been opened on an old page. */
  'browser:console': { request: { id: number }; response: BrowserConsoleEntry[] }
  /**
   * The page as a picture (PNG data URL), or null. Painted where the view is
   * while the view stands down for a menu or a dialog, so the page does not
   * vanish from under it.
   */
  'browser:snapshot': { request: { id: number }; response: string | null }
  /**
   * The sessions a page can be shared with: running, and given the desktop's browser
   * tools when they started. Empty while the tools are switched off.
   */
  'browser:shareTargets': { request: void; response: BrowserShare[] }
  /**
   * Let one session read and drive a page the user opened, or (`session:
   * null`) take it back. A page holds one share at a time; a new one replaces
   * it. Refused, answering the page as it is, for a page an agent opened and
   * for a session that is not one of `browser:shareTargets`.
   */
  'browser:share': { request: { id: number; session: number | null }; response: BrowserState | null }
  /** Whether the pane runs here, decided once at start (`BrowserAvailability`). */
  'browser:availability': { request: void; response: BrowserAvailability }
  /**
   * The address bar's suggestions for what is typed: ranked in main over its
   * copy of the history (`suggestBrowserAddresses`), with the inline
   * completion. Nothing leaves the machine while typing; the answer names the
   * text it is for, so a bar that has moved on drops it.
   */
  'browser:suggest': { request: { text: string }; response: BrowserSuggestions }

  /**
   * The next key pressed that can be the one of `kind`, or null once it is given up (`panelKeys:leave`, Escape). What is
   * pressed until then is told on `panelKeys:heard`.
   */
  'panelKeys:record': { request: { kind: KeyKind }; response: string | null }
  /**
   * A name to open a panel's window by, once, with `window.open('about:blank', name)`
   * (`main/panelWindows.ts`). Null for any page but Floti's window.
   */
  'panelWindow:open': { request: PanelWindowPlace; response: string | null }
  /** Whether the drag that just ended was cancelled with Escape, outside the window (`main/panelDrag.ts`). */
  'panelWindow:dragCancelled': { request: void; response: boolean }
  /**
   * Answers once no key was pressed in any of Floti's windows for three seconds, or false when that has not come
   * after thirty (`main/lastUse.ts`): what an agent shows the user waits for it.
   */
  'window:keysRest': { request: void; response: boolean }

  /**
   * Plugins (`main/plugins/host.ts`). The list is all the window draws plugins
   * from, and it is pushed again on `plugins:changed` whenever any of it moves:
   * a folder added, a plugin reloaded, a status item or badge set.
   */
  'plugins:list': { request: void; response: PluginInfo[] }
  /**
   * Settings > Plugins, "Add plugin folder": the native picker, then the folder
   * registered and read. A folder with no `floti-plugin.json` is refused; one
   * whose manifest is wrong is registered and shown with what is wrong, so it
   * can be fixed in place and reloaded. With `path`, that folder and no
   * picker: a folder on a host on another computer is typed, as the picker
   * browses this PC only.
   */
  'plugins:add': { request: { path?: string; enabled?: boolean; toolsEnabled?: boolean }; response: PluginAddResult }
  /** `deleteSecrets`: keys only this plugin could use, which the user chose to delete with it. */
  'plugins:remove': { request: { path: string; deleteSecrets: string[] }; response: PluginInfo[] }
  'plugins:setEnabled': { request: { path: string; enabled: boolean }; response: PluginInfo[] }
  /**
   * Whether the sessions the desktop starts are offered the plugin's tools. Off takes
   * them from running sessions too; on reaches the sessions started after it.
   */
  'plugins:setTools': { request: { path: string; enabled: boolean }; response: PluginInfo[] }
  /** Reads the folder again. Every page of the plugin reloads and its service restarts. */
  'plugins:reload': { request: { path: string }; response: PluginInfo[] }
  /** One value on a plugin's settings page, or null to go back to the manifest's default. */
  'plugins:setSetting': { request: { plugin: string; key: string; value: SettingValue }; response: PluginInfo[] }
  /**
   * A bridge call from a plugin page, relayed by the desktop page framing it.
   * `plugin` is what that page established from the message's origin and
   * source (`pluginFrames.ts`); nothing the plugin wrote decides it.
   */
  'plugins:call': { request: PluginCallRequest; response: PluginCallOutcome }
  /**
   * The answer to a plugin's `sessions.start`: the user started the session or
   * cancelled. Main holds what the plugin asked for and composes the launch
   * from that, never from this request; a started one answers with its row,
   * for the window to give a panel. Rejects with a sentence when the request has
   * gone or the session could not start.
   */
  'plugins:session': { request: { requestId: string; start: boolean; cols: number; rows: number }; response: SessionRecord | null }
  /** A Quick Open command that opens no page, for the plugin's background. */
  'plugins:command': { request: { plugin: string; id: string }; response: void }
  /** Memory and CPU per plugin. Asked while a plugin's settings page is open, never polled otherwise. */
  'plugins:metrics': { request: void; response: PluginMetrics[] }
  /** What the plugin's service printed and what the desktop noted about it, oldest first. */
  'plugins:log': { request: { path: string }; response: PluginLogLine[] }
  /** The stored keys no other plugin may use - what removing this one offers to delete. */
  'plugins:ownSecrets': { request: { path: string }; response: string[] }

  /**
   * Settings > Plugins > Secrets. Values cross this boundary in one direction only: in,
   * on `secrets:save`. Nothing here, or anywhere, sends one back.
   */
  'secrets:list': { request: void; response: SecretsState }
  /** Throws with the sentence the form shows - an unreadable origin, no encryption. */
  'secrets:save': { request: SecretInput; response: SecretsState }
  'secrets:remove': { request: { key: string }; response: SecretsState }
}

/**
 * The scheme a plugin's pages are served on: `floti-plugin://<id>/<path>`
 * for This PC's, `floti-plugin://<id>.<host label>/<path>` for a remote
 * host's, an origin per host and plugin (`shared/plugins/origin.ts`). Such a
 * page gets `window.floti`.
 */
export const PLUGIN_SCHEME = 'floti-plugin'

/** The scheme an artifact's page is shown on, an origin per host and artifact (`shared/artifacts/origin.ts`). */
export const ARTIFACT_PAGE_SCHEME = 'floti-page'

// What the window draws of a plugin, and of the secrets: in core so the ui
// package's Settings pages can be typed by them (`core/plugins/info.ts`).
export type {
  PluginAgentInfo,
  PluginBackgroundInfo,
  PluginBackgroundState,
  PluginInfo,
  PluginLogLine,
  PluginMetrics,
  PluginPanelInfo,
  PluginSecretState,
  PluginServiceInfo,
  PluginServiceState,
  PluginTabInfo,
  SecretInfo,
  SecretInput,
  SecretsState
} from '@floti/core'

export interface PluginAddResult {
  /** The folder picked, or null when the picker was cancelled. */
  path: string | null
  /** Why it was not added, as a sentence. */
  error: string | null
  plugins: PluginInfo[]
}

export interface PluginCallRequest {
  plugin: string
  surface: SurfaceKind
  method: string
  args: unknown[]
  /** Chosen by the relay, so `plugins:cancel` can name the call. */
  callId: string
}

export type PluginCallOutcome = { ok: true; value: unknown } | { ok: false; code: FlotiErrorCode; message: string }

/** What `floti.fetch` sends across: a `Request`, taken apart. */
export interface PluginFetchRequest {
  url: string
  method: string
  headers: Array<[string, string]>
  body: Uint8Array | null
  redirect: 'follow' | 'manual' | 'error'
}

/** And what comes back, for the bridge to make a `Response` of. */
export interface PluginFetchResponse {
  status: number
  statusText: string
  headers: Array<[string, string]>
  body: Uint8Array
  url: string
  redirected: boolean
}

/** Main asking the window to do something a plugin asked for. */
export type PluginUiRequest =
  | {
      kind: 'openTab'
      plugin: string
      tab: string
      params: PluginParams
      title: string | null
      /** Opened as the preview, which the next one opened that way replaces. */
      preview: boolean
    }
  | {
      kind: 'secret'
      /** Answered on `plugins:answer` when the dialog closes. */
      requestId: string
      plugin: string
      key: string
      /** The plugin's own origins, offered as the hosts the value may go to. */
      hosts: string[]
    }
  | {
      kind: 'session'
      /** Answered on `plugins:session` when the user starts it or cancels. */
      requestId: string
      plugin: string
      /** Checked by main: an absolute path to a folder that exists. */
      cwd: string
      /** One line, said as the session's first message. */
      prompt: string
      /** What the session is called, before it is made unique among the running ones. */
      name: string
      /**
       * The agent CLI it runs on, its name on screen and its program as a
       * person types it. A host before protocol 4.8 sends none: it runs
       * Claude Code.
       */
      backend?: string
      backendName?: string
      program?: string
    }
  /** The request went away before it was answered: its page closed, or the plugin was turned off. */
  | { kind: 'sessionWithdrawn'; requestId: string }
  /**
   * An address to open in the browser, from a click in the plugin's page.
   * Main has checked it is an `https` address; `browser:open` holds it to the
   * reach rule like any other.
   */
  | { kind: 'link'; plugin: string; url: string }

/**
 * An event for a plugin's pages, which the window delivers to the ones
 * it frames. One `to` the background is for the host's own engine.
 */
export interface PluginDelivery {
  plugin: string
  /** `channel` is a `BroadcastChannel` message, relayed by the local host to every page of the plugin. */
  event: 'settings' | 'secrets' | 'command' | 'sessions' | 'channel'
  data: unknown
  to: 'all' | 'background'
}

/** The kind of theme on screen - what `.dark` on `<html>` says. */
export type ResolvedTheme = 'light' | 'dark'

// ---------------------------------------------------------------------------
// Renderer -> main, fire and forget
// ---------------------------------------------------------------------------

export interface IpcSends {
  /** The renderer has mounted and can receive events. */
  'renderer:ready': void
  /**
   * Whether the window holds text that is not saved, each time that changes. Main does not quit for `floti update` or
   * `floti restart` while it does (`main/update.ts`).
   */
  'window:unsaved': boolean

  /** Terminal surface. High frequency, so one-way by design - a promise per
   * keystroke would put an IPC round trip in the echo path Spike C measured. */
  'pty:input': string
  'pty:resize': { cols: number; rows: number }
  'term:created': TermCreatedInfo
  'term:resized': void

  /** The app's equivalents, addressed to one session. Same reasoning. */
  'session:input': { id: number; data: string }
  'session:resize': { id: number; cols: number; rows: number }
  /** The user takes the size back from the device that has it, until another one takes it or the panel closes. */
  'session:takeSize': { id: number; cols: number; rows: number }

  /** A plain terminal's wire, one-way for the same echo-path reason. */
  'pterm:input': { id: number; data: string }
  'pterm:resize': { id: number; cols: number; rows: number }
  /** `session:takeSize`, for a plain terminal. */
  'pterm:takeSize': { id: number; cols: number; rows: number }
  /**
   * Which sessions the user can actually see - the panels on show that
   * is showing a session, so none, one or two. Only the renderer knows this,
   * and the main process needs it to decide whether an exit is worth a
   * notification.
   */
  'session:focus': { ids: number[] }
  /**
   * Whether anything is looking at the resource pass. Renderer to main.
   *
   * A process enumeration costs 400ms of a child process where the registry
   * poll beside it costs 0.15ms, so it is **off unless somebody is watching** -
   * this is the switch, and `false` means no timer and no child process at all.
   * Reference-counted in `resources.ts`, so two watchers cannot switch each
   * other off.
   */
  'sessions:watch': { watching: boolean }

  /**
   * The answer to a `session:confirm`. One-way rather than a request, because
   * the question travelled the other way: main is the side waiting, and it
   * matches the reply to the question by `id`.
   */
  'session:confirmed': {
    id: number
    agreed: boolean
    /** The quit question's "Quit and keep sessions running": not agreed to end, but quit all the same. */
    keep?: boolean
  }

  /**
   * A session a person started, whose program exited by itself, ended where the host judged nobody saw it, from what
   * the window told it was on screen. The host sends none for a stopped session or a child's end. Main shows the OS
   * notification, which only main can.
   */
  'windowSessions:notify': SessionRecord
  /**
   * A child began to need a person while the window is not in front: the window says what the notification names, and
   * main shows it. A click on it brings the window forward and comes back as `windowSessions:showChild`.
   */
  'windowSessions:needsYou': NeedsYouNotification
  /** The window's answer to main's `windowSessions:quitConfirm`. */
  'windowSessions:quitConfirmed': { id: number; answer: QuitAnswer }

  /** Spike harness: the renderer's answer to a `probe:req`. */
  'probe:res': { id: number; value: unknown }

  /**
   * Where the browser view's placeholder is now, and whether it should paint.
   *
   * One-way and debounced by the sender, for the reason the terminal wires are:
   * a `ResizeObserver` and a split drag both fire per frame, and a round trip
   * per frame is a round trip inside a gesture. Nothing waits on the answer -
   * the next frame's bounds supersede this one's.
   */
  'browser:bounds': BrowserBounds
  /**
   * A panel divider of Floti's window was pressed, or its drag is over. While
   * one is held main passes the mouse over a page on to the window, so the drag
   * goes on across the page and the page is not told of it.
   */
  'browser:dividerHeld': { held: boolean }
  /** Stop the page's load, and any quiet reconnect. Main announces the state. */
  'browser:stop': { id: number }
  /** Gives a page on show the keyboard. */
  'browser:focus': { id: number }
  /** A new key for the panels is no longer asked for. */
  'panelKeys:leave': void
  /** Whether there is a panel for the panels' keys to act on: while there is none, they go to whatever has the keyboard. */
  'panelKeys:usable': PanelKeysUsable
  /** Where a press of the key to talk is Floti's, and whether Escape is (`main/speechKey.ts`). */
  'speechKey:now': SpeechKeyNow
  /**
   * The panel is drawn in its window, which comes on screen, and to the front when it is there already.
   * Null brings Floti's own. A `quiet` one leaves the keyboard where it is.
   */
  'panelWindow:show': { name: string | null; quiet?: boolean }
  /** The panel is out of its window, which can go. */
  'panelWindow:close': { name: string }
  /** Where the pointer of a panel's drag is. */
  'panelWindow:drag': { at: PanelDragAt }
  /** What was chosen in the menu of a right click on text, in the panel's window it names or the one that sends it. */
  'textMenu:act': { window?: string; act: TextMenuAct }
  /** Forget one page from the browser's history: Shift+Delete on a suggestion. */
  'browser:forget': { url: string }
  /** Forget the browser's whole history: the More menu's Clear browsing history. */
  'browser:clearHistory': void
  /**
   * The window asks main to draw a menu over the page, or to stop
   * (`main/menuLayer.ts`). Taken from the window's own web contents only.
   */
  'browser:layer': BrowserLayerRequest
  /** The menu layer's page says it is listening, or what happened in it. Taken from the layer only. */
  'browser:layer-report': BrowserLayerReport

  /** A plugin page aborted a call it made - a fetch's `AbortSignal`, a page that went away. */
  'plugins:cancel': { callId: string }
  /** The secret dialog a plugin asked for has closed; main answers the plugin's call. */
  'plugins:answer': { requestId: string }

  /** A desktop page's protocol bytes, for its bridge to the host. One-way: frames have their own replies. */
  'hostLink:send': { connection: number; bytes: Uint8Array }
  /** The page closes its connection; main ends the bridge. */
  'hostLink:close': { connection: number }
}

// ---------------------------------------------------------------------------
// Main -> renderer
// ---------------------------------------------------------------------------

export interface IpcEvents {
  'discovery:updated': DiscoveryResult
  /**
   * Git state only, keyed by project path. Pushed when the window regains
   * focus: the renderer cannot detect that reliably (a window raised behind the
   * app never fires a DOM `focus`, and `visibilitychange` does not fire for a
   * merely-obscured window), but the main process is told directly.
   */
  'git:updated': Record<string, GitState | null>
  'scan:status': ScanStatus
  'settings:changed': AppSettings
  /** The desktop's own settings after any change to them. */
  'ownSettings:changed': AppSettings
  /**
   * Main's question before the desktop quits with sessions running, asked in the window; answered on `windowSessions:quitConfirmed`.
   */
  'windowSessions:quitConfirm': SessionConfirmRequest
  /** A click on a session's notification: show it. */
  'windowSessions:activate': { id: number }
  /**
   * A click on the notification for a child that needs a person: the window shows the child as a panel,
   * as a press on its row in the Sessions tree does.
   */
  'windowSessions:showChild': { host: string; id: number }
  /** Where the copy of the desktop's own database into the local host stands, after each change. */
  'ownData:changed': OwnDataCopyState
  /**
   * Where each host on another computer stands with this device, whole,
   * after each change: connected, retrying, its key changed since this
   * device pinned it, or what its transport last said.
   */
  'remoteHosts:changed': RemoteHostStates
  /** The last line a `floti update` on a host's computer said, for the offer `id` it runs. */
  'remoteHosts:installProgress': { id: string; line: string }
  /** Every port forwarded to this PC now, whole, after each change. */
  'forwards:changed': ForwardedPort[]
  /** The host's agents folder changed: the names whose files came, went or changed. Watched only while listened to. */
  'agents:changed': { names: string[] }
  /** The whole list after any write, so every surface showing profiles agrees
   * without each of them refetching. */
  'profiles:changed': Profile[]
  'theme:changed': ThemeState
  /** A user theme file was added, changed or removed. The whole listing. */
  'themes:changed': ThemeListing
  /**
   * This computer woke from sleep or its screen was unlocked (Electron's
   * `powerMonitor`). The window draws its terminals again with a fresh glyph
   * atlas, which the GPU can spoil across either without losing the context.
   */
  'power:resumed': null
  /**
   * Somebody is using Floti in this window: a key, a press or the wheel, while it is in front. At most once a minute,
   * and at once when it came to the front (`main/lastUse.ts`). The window tells every host it is connected to, and one
   * that connects within `USED_EVERY_MS`.
   */
  'window:used': null
  /** The panels' key was pressed, or one after it (`main/panelKeys.ts`). */
  'panelKeys:state': PanelKeysState
  /** What is down, or was just refused, while a new key for the panels is asked for. */
  'panelKeys:heard': PanelKeyHeard
  /** What the key to talk does. */
  'speechKey:did': SpeechKeyTold
  /** Somebody closed a panel's window. It goes once its panel is out of it (`panelWindow:close`), or after two seconds. */
  'panelWindow:closing': { name: string }
  /** A panel's window is gone. */
  'panelWindow:closed': { name: string }
  /** A panel's window came to rest somewhere else, or fills its screen or no longer does. */
  'panelWindow:moved': PanelWindowMoved
  /** A right click on text in a field, or on selected text, in this window or a panel's (`main/textMenu.ts`). */
  'textMenu:asked': TextMenuAsk
  /**
   * The session index moved. Pushed rather than polled: the file is shared
   * with every `claude` on the machine, so the change that matters most is the
   * one the desktop did not cause.
   */
  'history:changed': HistorySummary

  /**
   * The transcript archive moved: a conversation was captured, or the ceiling
   * dropped one. Pushed for the reason `history:changed` is - the writes that
   * matter are the ones the desktop did not cause, and a settings pane that reported a
   * figure only while somebody was looking at it would be reporting nothing.
   */
  'archive:changed': ArchiveStats

  /** How the host stands with being reached from anywhere, told at once and on every change; null while it does not say. */
  'route:state': RouteStatus | null

  /** What the host shares of its sessions' servers, told at once and on every change; null while it does not say. */
  /** The groups the host keeps, in the person's order; null from one that keeps none, or is not connected. */
  'groups:list': P.KeptGroups | null
  /** The panels of every group and running session; null as `groups:list` is. */
  'panels:list': P.KeptPanels | null
  'shares:state': SharesStatus | null

  /**
   * The host's local models, the computer and llama.cpp, whole on every change;
   * null while it does not say, as a host before protocol 4.48 never does.
   */
  'localModels:status': P.LocalModelsState | null

  /** Every artifact the host keeps, the one changed last first, told at once and on every change; null while it does not say. */
  'artifacts:list': readonly KeptArtifact[] | null

  /**
   * "This session is still running" - asked by main, answered by the renderer
   * on `session:confirmed`.
   *
   * The question belongs to main: it owns process lifetime, and `before-quit`
   * is raised there with no renderer involvement. But a `dialog.showMessageBox`
   * is a Win32 window with no styling surface at all - wrong typeface, wrong
   * ground, wrong everything - so the *asking* is delegated to the renderer and
   * main waits for the reply. `nativeConfirm` remains the fallback for when
   * there is no window to ask, which is the case this indirection has to keep
   * working: a desktop that cannot be quit because its renderer is wedged is worse
   * than an ugly dialog.
   */
  'session:confirm': SessionConfirmRequest
  /**
   * The notices standing on a host, the whole list on every change: a child
   * that needs a person, a start a limit refused, a child that ended in error.
   * The host keeps them, so a window that connects is sent whatever still
   * stands, as a state channel's first snapshot.
   */
  'notices:changed': StandingNotice[]

  /**
   * A line an HTML artifact wrote to its console. Pushed from main because the
   * frame's origin is opaque: the window hosting it cannot read its console,
   * and the process that owns both of them can.
   */
  'content:artifactConsole': {
    level: string
    message: string
    source: string
    line: number
  }

  'term:create': TermCreateOptions
  'term:write': string
  'term:resize': { cols: number; rows: number }

  /** Process output, addressed to the pane hosting that session. */
  'session:data': { id: number; data: string }
  /** Project-shell output and death, addressed to the pane hosting it. */
  'pterm:data': { id: number; data: string }
  /**
   * A shell that went with the host it ran in (the host stopped without a stop
   * or a quit) is `lost`, with no exit code: nobody saw it exit.
   */
  'pterm:exit': { id: number; exitCode: number | null; lost?: boolean }
  /** The finished row, exit code and measured duration included. */
  'session:exit': SessionRecord
  /**
   * Every hosted session's activity, pushed when any of them moves.
   *
   * The whole set rather than the one that changed, and that is the cheap fix
   * for a class of bug rather than laziness: a renderer that missed one event -
   * mounted late, backgrounded, reloaded - corrects itself on the next push
   * instead of carrying a wrong dot until that session happens to transition
   * again. Four short fields per session, only sent when something actually
   * differs.
   */
  'session:activity': SessionActivityState[]
  /** Every live session on the machine, pushed when the listing changes. */
  'sessions:overview': SessionsOverview
  /** Each hosted session's tree and ports, pushed when one of them moves. */
  'sessions:resources': SessionResources[]
  /** Bring a session's panel forward - sent when its exit notification is clicked. */
  'session:activate': { id: number }

  /** Spike harness: main asks the renderer to inspect the live terminal. */
  'probe:req': { id: number; req: ProbeOp }

  /**
   * A browser view moved, loaded, failed or finished finding.
   *
   * Pushed rather than polled because a page is the one thing in the app that
   * changes without anybody in the desktop having done something: a dev server
   * restarts, a redirect lands somewhere else, a retry finally connects. The
   * page's title and the address bar are both made of this.
   */
  'browser:changed': BrowserState

  /**
   * A page the desktop made that the window did not ask for: a page's `window.open`,
   * `target="_blank"` or middle click, or one an agent opened. The window opens
   * a panel for it, and the cap is enforced in main - a page that opens
   * eleven windows gets ten pages and a console line, not eleven.
   */
  'browser:opened': BrowserOpened

  /**
   * A view is gone. Sent when main destroyed it for a reason the window did not
   * cause - the cap, a render process that crashed, `before-quit` - so a page
   * pointing at nothing closes itself instead of sitting there.
   */
  'browser:closed': { id: number }

  /** A line a page wrote, or a load that failed. Feeds the console panel. */
  'browser:logged': { id: number; entry: BrowserConsoleEntry }

  /** A page's icon changed: it reported a new one, or went to another site. */
  'browser:favicon': BrowserFavicon

  /** A browser key pressed inside a page. Keyboard focus is already back in the window when it needs to be. */
  'browser:command': BrowserCommandEvent

  /** Somebody pressed in a page, which the window does not see: its panel takes the focus. */
  'browser:pressed': { id: number }

  /** The mouse's back or forward button, with where the pointer was. Windows and Linux only; macOS reads the buttons in the window. */
  'browser:pointerCommand': BrowserPointerCommandEvent

  /** A pick or a close in the menu layer, for the window that opened it. */
  'browser:layer-event': BrowserLayerEvent
  /** What the menu layer's page draws now. Sent to the layer only. */
  'browser:layer-show': BrowserLayerShow

  /**
   * Files changed under a root the window is watching - project-relative and
   * forward-slashed, `.git` standing for "the status moved" - or null when
   * there were too many to name. Gathered for a quarter of a second from the
   * first change, so a session writing steadily still shows up as it works.
   */
  'files:changed': { root: string; paths: string[] | null }

  /** Every plugin folder, after anything about any of them moved. */
  'plugins:changed': PluginInfo[]
  /** A plugin asked for something only the window can do: open a page, ask for a secret. */
  'plugins:ui': PluginUiRequest
  /** An event for a plugin's pages; see `PluginDelivery`. */
  'plugins:deliver': PluginDelivery
  /** The secrets list moved - a save, a removal - from any window. No values, ever. */
  'secrets:changed': SecretsState
  /**
   * The theme as plugin pages see it, after any change to the colours or the
   * shape settings. To both the desktop pages that frame plugins, which pass it on.
   */
  'plugins:theme': FlotiTheme

  /** The host's protocol bytes on a page's own connection, as its bridge wrote them. */
  'hostLink:data': { connection: number; bytes: Uint8Array }
  /** Main's link to this PC's host began a step of its connect (`LocalHostStep`). */
  'hostLink:step': LocalHostStep
  /**
   * A page's connection ended on the bridge's side: null when it closed, or
   * the sentence saying why. `planned` when main's link ended the host on
   * purpose (Stop host, or a quit), which is no crash; `restarts` when the desktop
   * starts a new host in place of one that is gone, rather than waiting for
   * it to answer again; `restarting` when the end is the user's Restart host
   * to update, after which the page connects again at once and nothing is
   * lost.
   */
  'hostLink:ended': {
    connection: number
    why: string | null
    planned: boolean
    restarts: boolean
    restarting?: boolean
  }
}

/** What a host's setup found of one agent backend, for the setup step, Settings and the version banner. */
export type { AgentAuth, AgentSetup }

// ---------------------------------------------------------------------------
// Derived helpers
// ---------------------------------------------------------------------------

export type RequestChannel = keyof IpcRequests
export type RequestPayload<K extends RequestChannel> = IpcRequests[K]['request']
export type RequestResult<K extends RequestChannel> = IpcRequests[K]['response']

export type SendChannel = keyof IpcSends
export type SendPayload<K extends SendChannel> = IpcSends[K]

/**
 * What the window follows for one session at a time: its conversation, the
 * messages that wait for it, what its agent runs in the background, what it
 * and the sessions below it changed in files, and the plugin pages they are about. `on`
 * names no session, so these are followed by `hostSessionFollow` in
 * `renderer/src/app/bridge.ts`, on the window's own connection to the host.
 */
export type FollowedChannel = 'session:conversation' | 'session:messages' | 'session:tasks' | 'session:changes' | 'session:links'

export type EventChannel = keyof IpcEvents
export type EventPayload<K extends EventChannel> = IpcEvents[K]

/** The object the preload exposes. The renderer sees exactly this and nothing
 * else - no `ipcRenderer`, no `require`, no Node globals. */
export interface DesktopBridge {
  invoke<K extends RequestChannel>(
    channel: K,
    ...args: RequestPayload<K> extends void ? [] : [payload: RequestPayload<K>]
  ): Promise<RequestResult<K>>

  send<K extends SendChannel>(
    channel: K,
    ...args: SendPayload<K> extends void ? [] : [payload: SendPayload<K>]
  ): void

  /** Returns an unsubscribe function. */
  on<K extends EventChannel>(channel: K, listener: (payload: EventPayload<K>) => void): () => void
}

/**
 * Channel name lists, used by the preload to build the bridge.
 *
 * Written as `Record<Channel, true>` rather than an array so the compiler
 * enforces both directions: a channel added to the types but not listed here is
 * a missing property, and a name listed here that is not a channel is an excess
 * property. An array with `satisfies` would only catch the second.
 */
export const REQUEST_CHANNELS = Object.keys({
  'app:info': true,
  'hostLink:open': true,
  'hostLink:currentStep': true,
  'hostLink:reconnect': true,
  'remoteHosts:read': true,
  'remoteHosts:check': true,
  'remoteHosts:install': true,
  'remoteHosts:cancel': true,
  'remoteHosts:sshHosts': true,
  'remoteHosts:wslDistros': true,
  'remoteHosts:add': true,
  'remoteHosts:cancelAdd': true,
  'remoteHosts:reconnect': true,
  'forwards:open': true,
  'forwards:read': true,
  'settings:read': true,
  'settings:write': true,
  'ownSettings:read': true,
  'ownSettings:write': true,
  'ownApp:info': true,
  'ownLog:tail': true,
  'ownArrangements:read': true,
  'ownArrangements:write': true,
  'ownArrangements:remove': true,
  'ownArrangements:rename': true,
  'ownArrangements:bringOver': true,
  'ownData:state': true,
  'profileDialog:export': true,
  'profileDialog:import': true,
  'windowSessions:lostLayout': true,
  'windowSessions:hostSessionCount': true,
  'windowSessions:stopHost': true,
  'windowSessions:restartAsk': true,
  'windowSessions:restartHost': true,
  'discovery:cached': true,
  'discovery:scan': true,
  'roots:suggest': true,
  'roots:add': true,
  'roots:accept': true,
  'roots:remove': true,
  'setup:status': true,
  'setup:locateBackend': true,
  'setup:complete': true,
  'walkthrough:openShell': true,
  'walkthrough:open': true,
  'path:chooseDirectory': true,
  'path:chooseFile': true,
  'workspace:create': true,
  'template:list': true,
  'template:preview': true,
  'template:detail': true,
  'template:create': true,
  'template:rename': true,
  'template:delete': true,
  'template:metadata': true,
  'template:substitute': true,
  'template:import': true,
  'template:folderPreview': true,
  'template:fromFolder': true,
  'theme:resolved': true,
  'theme:current': true,
  'themes:list': true,
  'themes:openFolder': true,
  'themes:duplicate': true,
  'shell:showItem': true,
  'session:start': true,
  'session:launch': true,
  'session:enqueue': true,
  'session:cancelQueued': true,
  'session:sendNow': true,
  'session:picture': true,
  'session:answerPrompt': true,
  'session:interrupt': true,
  'session:commands': true,
  'conversation:before': true,
  'session:fileEdits': true,
  'session:takeLink': true,
  'conversation:picture': true,
  'session:restorable': true,
  'session:restore': true,
  'session:close': true,
  'session:list': true,
  'session:activity': true,
  'sessions:overview': true,
  'sessions:resources': true,
  'session:rename': true,
  'session:setNotify': true,
  'session:openBackground': true,
  'session:stopBackground': true,
  'pterm:open': true,
  'pterm:close': true,
  'pterm:shells': true,
  'pterm:checkShell': true,
  'profile:list': true,
  'profile:save': true,
  'profile:delete': true,
  'profile:restore': true,
  'profile:pin': true,
  'profile:export': true,
  'profile:import': true,
  'profile:launch': true,
  'history:summary': true,
  'history:sessions': true,
  'history:prompts': true,
  'history:projects': true,
  'history:refresh': true,
  'history:rename': true,
  'history:resume': true,
  'archive:conversation': true,
  'archive:stats': true,
  'route:newAddress': true,
  'shares:ask': true,
  'localModels:look': true,
  'localModels:download': true,
  'localModels:stopDownload': true,
  'localModels:removeProgram': true,
  'localModels:unload': true,
  'localModels:setOptions': true,
  'artifacts:versions': true,
  'artifacts:files': true,
  'artifacts:file': true,
  'artifacts:picture': true,
  'artifacts:delete': true,
  'artifacts:restore': true,
  'artifacts:share': true,
  'artifactView:capture': true,
  'artifactView:pressedAgo': true,
  'artifactView:scroll': true,
  'editor:highlight': true,
  'config:scopes': true,
  'config:tree': true,
  'config:effective': true,
  'content:scopes': true,
  'content:document': true,
  'content:render': true,
  'content:search': true,
  'content:write': true,
  'content:snapshots': true,
  'content:restore': true,
  'content:artifact': true,
  'content:wikilink': true,
  'shell:openExternal': true,
  'files:dir': true,
  'files:status': true,
  'files:read': true,
  'files:list': true,
  'files:watch': true,
  'worktrees:list': true,
  'worktrees:remove': true,
  'agents:list': true,
  'agents:read': true,
  'agents:write': true,
  'agents:delete': true,
  'agents:restore': true,
  'agents:addShipped': true,
  'panels:add': true,
  'panels:keep': true,
  'panels:remove': true,
  'groups:add': true,
  'groups:rename': true,
  'groups:remove': true,
  'groups:order': true,
  'notices:dismiss': true,
  'notices:allowMore': true,
  'files:editor': true,
  'files:openInEditor': true,
  'clipboard:read': true,
  'clipboard:write': true,
  'browser:open': true,
  'browser:navigate': true,
  'browser:back': true,
  'browser:forward': true,
  'browser:reload': true,
  'browser:close': true,
  'browser:state': true,
  'browser:eval': true,
  'browser:devtools': true,
  'browser:find': true,
  'browser:stopFind': true,
  'browser:zoom': true,
  'browser:width': true,
  'browser:clearStorage': true,
  'browser:console': true,
  'browser:snapshot': true,
  'browser:shareTargets': true,
  'browser:share': true,
  'browser:availability': true,
  'browser:suggest': true,
  'panelKeys:record': true,
  'panelWindow:open': true,
  'panelWindow:dragCancelled': true,
  'window:keysRest': true,
  'plugins:list': true,
  'plugins:add': true,
  'plugins:remove': true,
  'plugins:setEnabled': true,
  'plugins:setTools': true,
  'plugins:reload': true,
  'plugins:setSetting': true,
  'plugins:call': true,
  'plugins:session': true,
  'plugins:command': true,
  'plugins:metrics': true,
  'plugins:log': true,
  'plugins:ownSecrets': true,
  'secrets:list': true,
  'secrets:save': true,
  'secrets:remove': true
} satisfies Record<RequestChannel, true>) as RequestChannel[]

export const SEND_CHANNELS = Object.keys({
  'renderer:ready': true,
  'window:unsaved': true,
  'pty:input': true,
  'pty:resize': true,
  'term:created': true,
  'term:resized': true,
  'session:input': true,
  'session:resize': true,
  'session:takeSize': true,
  'session:focus': true,
  'sessions:watch': true,
  'pterm:input': true,
  'pterm:resize': true,
  'pterm:takeSize': true,
  'session:confirmed': true,
  'windowSessions:notify': true,
  'windowSessions:needsYou': true,
  'windowSessions:quitConfirmed': true,
  'probe:res': true,
  'browser:bounds': true,
  'browser:dividerHeld': true,
  'browser:stop': true,
  'browser:focus': true,
  'panelKeys:leave': true,
  'panelKeys:usable': true,
  'speechKey:now': true,
  'panelWindow:show': true,
  'panelWindow:close': true,
  'panelWindow:drag': true,
  'textMenu:act': true,
  'browser:forget': true,
  'browser:clearHistory': true,
  'browser:layer': true,
  'browser:layer-report': true,
  'plugins:cancel': true,
  'plugins:answer': true,
  'hostLink:send': true,
  'hostLink:close': true
} satisfies Record<SendChannel, true>) as SendChannel[]

export const EVENT_CHANNELS = Object.keys({
  'discovery:updated': true,
  'git:updated': true,
  'scan:status': true,
  'settings:changed': true,
  'ownSettings:changed': true,
  'windowSessions:quitConfirm': true,
  'windowSessions:activate': true,
  'windowSessions:showChild': true,
  'ownData:changed': true,
  'remoteHosts:changed': true,
  'remoteHosts:installProgress': true,
  'forwards:changed': true,
  'agents:changed': true,
  'profiles:changed': true,
  'theme:changed': true,
  'themes:changed': true,
  'power:resumed': true,
  'window:used': true,
  'panelKeys:state': true,
  'panelKeys:heard': true,
  'speechKey:did': true,
  'panelWindow:closing': true,
  'panelWindow:closed': true,
  'panelWindow:moved': true,
  'textMenu:asked': true,
  'history:changed': true,
  'archive:changed': true,
  'route:state': true,
  'groups:list': true,
  'panels:list': true,
  'shares:state': true,
  'localModels:status': true,
  'artifacts:list': true,
  'content:artifactConsole': true,
  'term:create': true,
  'term:write': true,
  'term:resize': true,
  'session:data': true,
  'session:exit': true,
  'session:activity': true,
  'sessions:overview': true,
  'sessions:resources': true,
  'session:activate': true,
  'session:confirm': true,
  'notices:changed': true,
  'pterm:data': true,
  'pterm:exit': true,
  'probe:req': true,
  'browser:changed': true,
  'browser:opened': true,
  'browser:closed': true,
  'browser:logged': true,
  'browser:favicon': true,
  'browser:command': true,
  'browser:pressed': true,
  'browser:pointerCommand': true,
  'browser:layer-event': true,
  'browser:layer-show': true,
  'files:changed': true,
  'plugins:changed': true,
  'plugins:ui': true,
  'plugins:deliver': true,
  'secrets:changed': true,
  'plugins:theme': true,
  'hostLink:data': true,
  'hostLink:step': true,
  'hostLink:ended': true
} satisfies Record<EventChannel, true>) as EventChannel[]
