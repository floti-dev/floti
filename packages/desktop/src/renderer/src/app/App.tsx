import type { JSX, ReactNode } from "react";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import type { Workspace } from "@floti/core";
import {
  activateTab,
  agentState,
  activeRef,
  besideOf,
  browserSearchName,
  childMark,
  childPlace,
  closeGroup,
  closedChildTab,
  closeFamilyPeek,
  crumbChips,
  closeTab,
  cycleTab,
  DEFAULT_SETTINGS,
  familiesHere,
  familyOf,
  historyTitle,
  findTab,
  focusGroup,
  fromSaved,
  groupById,
  hostOf,
  isChild,
  isCommandChild,
  isReportedState,
  isLoopbackUrl,
  isSessionOn,
  isProjectPinned,
  isScanRoot,
  liveSessionId,
  liveSessionsIn,
  moveTab,
  notOpenHere,
  openBesideAsPreview,
  openFile,
  openTab,
  openTabWithPreview,
  paneId,
  paneRects,
  placeBeside,
  placeIn,
  placeRestored,
  replaceSessionTabs,
  reconcile,
  resizeSplit,
  returnsToFamily,
  savedGroups,
  sendBeside,
  sessionGivenName,
  sessionLabel,
  sessionRef,
  showClosedFamilyChild,
  sessionTabIds,
  splitWith,
  showTerminal,
  toSaved,
  withProjectPinned,
  isPluginRailId,
  pluginRailId,
  retitleTab,
  activatePluginPage,
  closePluginPage,
  frontPluginPage,
  isPluginPageId,
  movePluginPage,
  openPluginPageIds,
  placePluginPage,
  pluginPageId,
  pluginPagesId,
  retitlePluginSurface,
  RAIL_DESTINATIONS,
  LOCAL_HOST_KEY,
  walkthroughInShell,
  LOCAL_HOST_LABEL,
  failedLastLine,
  hostFlotiVerdict,
  lineToTryByHand,
  localHostVersions,
  restartHostDetail,
  restartHostConfirmTone,
  restartHostQuestion,
  quitChoice,
  quitEndsSessions,
  withoutRemoteHost,
  type RemoteHost,
  type PluginParams,
  type PluginPagesRef,
  type EditorHighlight,
  type FileRef,
  type ArtifactRef,
  type ConversationRef,
  type HistoryMatchLine,
  type HistorySession,
  type KeptArtifact,
  type LiveSession,
  type RestorableSession,
  type SessionActivityState,
  type PaneGroup as PaneGroupState,
  type PaneLayout,
  type PaneRef,
  type TerminalRef,
  type Profile,
  type ProfileDraft,
  type Project,
  type RailItemId,
  type RestoreOffer,
  type SavedPaneLayout,
  type ServerShare,
  type SessionRecord,
  backendName,
  pendingSessions,
} from "@floti/core/types";
import {
  AppShell,
  BROWSER_ZOOM,
  BrowserEmpty,
  BrowserOff,
  BrowserPages,
  BrowserPane,
  browserPageBlank,
  AwayList,
  ChildPeek,
  type TreeNoticeActions,
  NeedsYouToast,
  AgentCardIcon,
  WarnIcon,
  AgentList,
  HostSwitch,
  NewAgentButton,
  UndoToast,
  cn,
  CodeIcon,
  CommandPalette,
  EyeIcon,
  ExternalIcon,
  LinkIcon,
  ListIcon,
  PencilIcon,
  PinIcon,
  PluginIcon,
  PluginPage,
  PluginPages,
  PluginsPage,
  SearchIcon,
  PluginSessionDialog,
  SecretDialog,
  SecretsPage,
  TrashIcon,
  pluginSection,
  type PaletteCommand,
  type StatusPluginItem,
  ConfirmSessionDialog,
  DeleteProfileDialog,
  type ConsoleEntry,
  DocIcon,
  FileActions,
  FileCrumb,
  FilesEmpty,
  FilesRootPicker,
  FilesStatusNote,
  FilesTree,
  FileView,
  FolderIcon,
  CloseIcon,
  FolderPlusIcon,
  IconButton,
  GearIcon,
  GlobeIcon,
  WorkspaceIcon,
  ArtifactIcon,
  HistoryIcon,
  ImportIcon,
  NewWorkspaceDialog,
  NewSessionDialog,
  NewTabMenu,
  fileManagerName,
  hasPrimaryModifier,
  hostOs,
  isMac,
  overlayMounted,
  overlayOpen,
  PaneActions,
  PaneCrumb,
  PaneDrop,
  PaneGrid,
  PaneGroup,
  PlusIcon,
  ProfileEditor,
  ProfileList,
  ProjectPane,
  QuickOpenDialog,
  Rail,
  RAIL_ICON,
  RefreshIcon,
  RepoIcon,
  RestorePane,
  RestoreUnreadPane,
  RestoreWaitingPane,
  SaveAsTemplateDialog,
  HistoryPalette,
  SessionsPane,
  SessionTree,
  sessionTreeHostProps,
  SettingsPane,
  SettingsSections,
  Sidebar,
  shortcutLabel,
  SidebarAction,
  StartupSteps,
  StartupWaiting,
  startupView,
  startupTreeStep,
  StatusBar,
  TabBar,
  TemplateManager,
  TerminalIcon,
  ConsoleIcon,
  VersionBanner,
  agentBanner,
  OwnDataBanner,
  HostNotice,
  WelcomePane,
  type LaunchChoice,
  type PaneDropZone,
  type ProfilePrediction,
  type QuickOpenAt,
  type QuickOpenMode,
  type CrumbChip,
  type RailItem,
  type RestorePick,
  type HistoryRunning,
  type SettingsSectionId,
  type Tab,
  type TabIndicator,
  type MenuEntry,
  type TreeReveal,
  type TreeSession,
  type TreeHost,
  type LauncherHost,
  type HostChoice,
  type HostChoiceHost,
  type HostSharing,
  AddHostDialog,
} from "@floti/ui";
import { sidebarOnTabClick, type SidebarView } from "./sidebarFor";
import { viewRailItems } from "./railViews";
import { AgentTab } from "./agents/AgentTab";
import { forgetAgentDraft } from "./agents/useAgentDraft";
import { useAgentToast } from "./agents/useAgentToast";
import { agentOutcomeIn, agentRefOn } from "./agents/agentOutcome";
import { useAgentList } from "./agents/useAgentList";
import {
  backendRow,
  commandRow,
  peeksOnPress,
  pressTreeSession,
  treeEntries,
} from "./treeFamilies";
import { openChildTab, usePeek } from "./peek";
import { PeekTerminal } from "./PeekTerminal";
import {
  chipKey,
  commandFacts,
  markLabel,
  peekAnchorFor,
  peekFacts,
  peekPlace,
} from "./peekView";
import { useNeedsYou, type HostAttention } from "./needsYou";
import { hostNoticesSource } from "./noticesSource";
import { useStackWidth } from "./attentionReach";
import {
  awayRows,
  limitNoticesByParent,
  toastDetail,
} from "./attentionView";
import { useHostNotices } from "./useNotices";
import type { NoticesView } from "./host/notices";
import type { PanelActionIcon } from "@floti-dev/plugin-sdk";
import type {
  AppMode,
  PluginInfo,
  PluginUiRequest,
} from "../../../shared/ipc";
import {
  browserKeyCommand,
  mouseButtonBrowserCommand,
  COMMANDS_FOR_THE_PAGE_ONLY,
  COMMANDS_THAT_REPEAT,
  type BrowserCommand,
} from "../../../shared/browserKeys";
import { hostFrameKey, hostLabel } from "../../../shared/plugins/origin";
import {
  bridgeFor,
  devices,
  eachHostBridge,
  desktop,
  desktopTools,
  hostSessionLastLines,
  hostSessionPeek,
  hostSessionTabs,
  hostState,
  seenHostVersion,
  localHostConnection,
  localHostStep,
  localHostUsable,
  reconnectLocalHost,
  remoteHosts as remoteHostLinks,
  updates,
  phones,
  openTerminals,
} from "./bridge";
import { useDevicesSettings } from "./useDevicesSettings";
import { useLocalHostStep } from "./host/localHostStep";
import { localHostNotice, useLocalHostUsable } from "./host/localHostUsable";
import { useForwardedPorts } from "./useForwardedPorts";
import { useLearnStarts } from "./useLearnStarts";
import { LOCAL_HOST_NAME } from "./host/sessions";
import { ProjectColumn } from "./ProjectColumn";
import type { PlainTerminal } from "../../../shared/host/protocol";
import {
  END_TERMINAL,
  hasTerminal,
  openedHere,
  tabOfRow,
  terminalName,
  terminalOfRow,
  terminalHint,
  terminalOfTab,
  terminalRows,
  terminalTabMenu,
  terminalState,
  terminalStatus,
  terminalTab,
  terminalTabs,
  waitingTerminals,
} from "./plainTerminals";
import {
  disposeShell,
  holdsShell,
  openedByWindow,
  shellRuns,
  terminalShellKey,
} from "./pterms";
import { disposeTerminal, estimateGrid } from "./terminals";
import { readable } from "./errors";
import { TerminalPane, type HostLost } from "./TerminalPane";
import { TerminalTabPane } from "./TerminalTabPane";
import {
  findInFocusedTerminal,
  repaintTerminals,
  terminalFontStack,
} from "../terminal";
import { SessionCrumb } from "./SessionCrumb";
import {
  agentRow,
  childCrumb,
  childTab,
  indicatorOf,
  sessionNote,
  statusCounts as countSessionStates,
  waitedFor,
  statusHint,
  useNow,
} from "./sessionView";
import {
  KEEP_RUNNING,
  notifyChoice,
  serverChoice,
  sessionTabMenu,
} from "./sessionTabMenu";
import {
  DocumentModeSwitch,
  DocumentTab,
  documentKind,
  type DocumentMode,
} from "./DocumentTab";
import { fileKey, joinRoot, relativeTo, useFiles } from "./useFiles";
import { openForAgent, type DesktopOpenWindow } from "./desktopOpen";
import {
  listSettings,
  setSettings,
  type DesktopSettingsWindow,
} from "./desktopSettings";
import type { DesktopToolHandlers } from "./host/desktopTools";
import {
  localHost,
  logForAgent,
  remoteHost,
  statusForAgent,
  type DesktopDiagnosisWindow,
} from "./desktopDiagnosis";
import { HOST_WORKSPACE_KEYS } from "../../../shared/host/records";
import { focusByHost, stillTold } from "./focusByHost";
import { useHistoryPalette } from "./useHistoryPalette";
import { useStoppedGroup } from "./useStoppedGroup";
import {
  endedConversation,
  type EndedConversation,
  goOnInPlace,
} from "./resumeEnded";
import { useConversationResume } from "./useConversationResume";
import { useArchiveStats } from "./useArchiveStats";
import { secretChoicesOn, settingsHostFor } from "./settingsHost";
import { useAgentsOn } from "./useAgentsOn";
import { ConversationPane } from "./ConversationPane";
import { useLauncher } from "./useLauncher";
import { useProfiles } from "./useProfiles";
import { useInstalledBackends } from "./useInstalledBackends";
import { startOrder } from "./launchBackends";
import { useLaunchBackends } from "./useLaunchBackends";
import { useStartFailure } from "./useStartFailure";
import { launchTarget } from "./launchTarget";
import { useLiveSessions } from "./useLiveSessions";
import { useNewSession } from "./useNewSession";
import {
  restoredPairs,
  restoreTabKept,
  useOpenOnFailedRead,
  useRestore,
} from "./useRestore";
import { useRestartHost, type RestartHostDeps } from "./useRestartHost";
import { useSessions } from "./useSessions";
import { LocalProjectPane } from "./LocalProjectPane";
import { sessionActivityIn } from "./useAgentWorktrees";
import { useSetup } from "./useSetup";
import { addHostActions, hostInstall } from "./hostActions";
import { ShellWalkthrough } from "./setup/ShellWalkthrough";
import { useWalkthroughHome } from "./setup/useWalkthroughHome";
import { useWalkthroughReveal } from "./setup/useWalkthroughReveal";
import { useHostReach } from "./useHostReach";
import { serversOf, useShares } from "./useShares";
import { useHostStates } from "./useHostStates";
import { NOT_SENT, useFirstTurn } from "./useFirstTurn";
import { ArtifactPane } from "./ArtifactPane";
import { ArtifactsPane } from "./ArtifactsPane";
import {
  artifactRef,
  askMessage,
  askRoute,
  conversationOf,
  giveTurn,
  type AskRoute,
} from "./artifacts";
import { useHostWorkspaces } from "./useHostWorkspaces";
import { treeHostPhase } from "./treeHostPhase";
import { HostProfiles } from "./HostProfiles";
import { useTemplates } from "./useTemplates";
import { useThemes } from "./useThemes";
import { useBrowsers } from "./useBrowsers";
import { useBrowserPointerCommands } from "./useBrowserPointerCommands";
import { useShells } from "./useShells";
import { treeLaunchNotice, type TreeLaunchFailure } from "./launchNotice";
import {
  closeKeepingRunning,
  keepRemoteTab,
  confirmChildren,
  confirmRows,
  hostQuestionMessage,
  useSessionConfirm,
  useShownSessionTabs,
  type FamilyScope,
} from "./hostTabs";
import { familyCapacity, useFamilyRoomOf } from "./familyRooms";
import { stopChild } from "./familyActions";
import { FamilyTab, type FamilyKid } from "./FamilyTab";
import { useUpdate } from "./useUpdate";
import { useOwnDataCopy } from "./useOwnDataCopy";
import { useHostPlugins, usePlugins } from "./usePlugins";
import { PluginFrame, PluginsUnavailable } from "./PluginFrame";
import {
  disposePluginFrames,
  emitToPluginFrame,
  queueToPluginFrame,
  setPluginFrameHooks,
} from "./pluginFrames";
import { usePluginSettings } from "./usePluginSettings";
import type { SurfaceSpec } from "../plugins/relay";

const KIND_ICON = {
  workspace: WorkspaceIcon,
  repo: RepoIcon,
  folder: FolderIcon,
} as const;

/**
 * A link in a rendered note, handed to the OS browser.
 *
 * Not a hook, because it holds nothing. The renderer's navigation posture is
 * unchanged by the browser pane and is the reason this exists at all:
 * `will-navigate` is still prevented on this window and its window-open handler
 * still denies, so the only thing an `https://` link in a document can do is
 * ask main to open it somewhere else. What the browser pane added is a set of
 * `WebContentsView`s that are exempt **by id**, in `main/index.ts`; this window
 * is not one of them and never will be.
 */
const desktopOpenExternal = (url: string): Promise<{ opened: boolean }> =>
  desktop.invoke("shell:openExternal", { url });

/** The packaging notes on the browser pane and Chromium's sandbox on Linux. */
const BROWSER_SANDBOX_DOC =
  "https://github.com/floti-dev/floti/blob/main/docs/PACKAGING.md#the-browser-pane-needs-the-sandbox";

/** The Browser tab's command copied to the clipboard; true once it is there. */
const copyCommand = async (command: string): Promise<boolean> =>
  (await desktop.invoke("clipboard:write", command)).outcome === "copied";

/** A stable empty list, so a view with no console entries does not hand
 * `BrowserPane` a fresh array to re-render against on every render. */
const EMPTY_CONSOLE: ConsoleEntry[] = [];
/** The Browser tab: one, however many pages it holds. */
const BROWSER_TAB = { kind: "browser" } as const;

/** The same, for a project with nothing running in it - which is most of them. */
const EMPTY_LIVE: LiveSession[] = [];
const EMPTY_PROJECTS: Project[] = [];

/**
 * The editors' tokeniser, on the far side of an IPC boundary.
 *
 * A module-level constant rather than a `useCallback`, and that is load-bearing
 * rather than tidy: the editor debounces on this identity, so a new function
 * per render of `App` would cancel and restart the debounce on every render the
 * app happens to do. Nothing here closes over state.
 */
const desktopHighlight = (
  path: string,
  source: string,
): Promise<EditorHighlight> =>
  desktop.invoke("editor:highlight", { path, source });

/**
 * What each build mode is called on the status bar, and null for the one that
 * needs no word. `dev-live` is the dev build with **no data directory of its
 * own**, sharing `%LOCALAPPDATA%\Floti\desktop` with the installed app, and the chip that says
 * so is the only thing on screen that distinguishes it from an ordinary
 * `pnpm dev`.
 */
const MODE_LABEL: Record<AppMode, string | null> = {
  installed: null,
  portable: "portable",
  dev: "dev",
  "dev-live": "dev · live",
};

/**
 * A tab label, cut to what a pill can hold.
 *
 * Cut here rather than left to `text-overflow`, because the label is a number
 * and a title glued together and the number is the half that identifies it.
 */
const truncate = (text: string, max: number): string =>
  text.length <= max ? text : `${text.slice(0, max - 1).trimEnd()}…`;

/**
 * The folder a tab is about, for a launcher to open on: a project tab's, a
 * file's root, or a session's project - or its folder, for a session no project
 * was recorded against, such as a profile's at a workspace root.
 */
function folderOf(
  ref: PaneRef | null,
  sessionsById: ReadonlyMap<number, SessionRecord>,
  remoteSession: (host: string, id: number) => SessionRecord | undefined = () =>
    undefined,
): string | null {
  if (ref?.kind === "project" || ref?.kind === "terminal") return ref.path;
  if (ref?.kind === "file") return ref.root;
  if (ref?.kind !== "session") return null;
  const host = hostOf(ref);
  const session =
    host === LOCAL_HOST_KEY
      ? sessionsById.get(ref.id)
      : remoteSession(host, ref.id);
  return session === undefined ? null : (session.projectPath ?? session.cwd);
}

/** A panel header action's glyph, by the name the manifest gives it. */
const PANEL_ACTION_ICON: Record<
  PanelActionIcon,
  (props: { width: number; height: number }) => JSX.Element
> = {
  refresh: RefreshIcon,
  plus: PlusIcon,
  search: SearchIcon,
  list: ListIcon,
  settings: GearIcon,
  external: ExternalIcon,
  pin: PinIcon,
  edit: PencilIcon,
  trash: TrashIcon,
  link: LinkIcon,
  eye: EyeIcon,
};

const NO_PLUGINS: ReadonlyMap<string, PluginInfo> = new Map();

/** A plugin's request, with the host whose plugin made it. */
type OnHost<T> = T & { host: string };

/** The surfaces that show one host's data at a time, with a switch while more than one is connected. */
/** The command palette's entry for History: Floti's own, so no slash, which every plugin command has. */
const HISTORY_COMMAND = "history";
/** The command palette's entry for redrawing every terminal, Floti's own as History's is. */
const REDRAW_COMMAND = "redraw-terminal";

/** `settings` is Settings' Floti host group: Programs through Updates, Plugins and Secrets among them. */
type HostSurface = "history" | "files" | "settings" | "agents";
const LOCAL_SURFACES: Readonly<Record<HostSurface, string>> = {
  history: LOCAL_HOST_KEY,
  files: LOCAL_HOST_KEY,
  settings: LOCAL_HOST_KEY,
  agents: LOCAL_HOST_KEY,
};

/**
 * The sidebar view of a plugin's rail panel: `plugin:<id>` for this PC's, as
 * it always was, and `plugin:<id>.<host label>` for a remote host's. A plugin
 * id holds no dot, so the two never meet.
 */
function railViewOf(host: string, id: string): SidebarView {
  return host === LOCAL_HOST_KEY
    ? pluginRailId(id)
    : `plugin:${id}.${hostLabel(host)}`;
}

/** The surface a plugin's rail icon opens: its rail panel on its host, as the relay knows it. */
function railPanelSpec(
  id: string,
  plugin: PluginInfo,
  host: string = LOCAL_HOST_KEY,
): SurfaceSpec | null {
  if (plugin.rail === null) return null;
  const panel = plugin.panels[plugin.rail.panel];
  if (panel === undefined) return null;
  return {
    key: hostFrameKey(host, `panel:${id}/${plugin.rail.panel}`),
    plugin: id,
    ...(host === LOCAL_HOST_KEY ? {} : { host }),
    revision: plugin.revision,
    url: panel.url,
    surface: "panel",
    name: plugin.rail.panel,
    params: {},
    title: panel.title,
  };
}

/**
 * The frame key of a plugin tab: its pane id on its host, with the host named
 * the way every plugin frame names one (`hostFrameKey`).
 */
function pluginTabKey(ref: Extract<PaneRef, { kind: "plugin" }>): string {
  const { host, ...here } = ref;
  return hostFrameKey(host, paneId(here));
}

/** What a page in a plugin's strip is called: the title it was given, or its tab's in the manifest. */
/** The second line of a preview tab's hover text. */
const sendTurn = (
  host: string,
  session: number,
  text: string,
): Promise<string | null> => giveTurn(bridgeFor(host), session, text);

const PREVIEW_HINT = "Preview. Double-click to keep it open.";

/** The strip previews with `plugin`'s set to `page`, or taken away (null). */
function withPreview(
  previews: ReadonlyMap<string, string>,
  plugin: string,
  page: string | null,
): ReadonlyMap<string, string> {
  if ((previews.get(plugin) ?? null) === page) return previews;
  const next = new Map(previews);
  if (page === null) next.delete(plugin);
  else next.set(plugin, page);
  return next;
}

/** The strip previews with `page` no longer `plugin`'s preview, if it was. */
function withoutPreview(
  previews: ReadonlyMap<string, string>,
  plugin: string,
  page: string,
): ReadonlyMap<string, string> {
  return previews.get(plugin) === page
    ? withPreview(previews, plugin, null)
    : previews;
}

function pluginPageTitle(
  page: PluginPagesRef["pages"][number],
  plugin: PluginInfo,
): string {
  return page.title ?? plugin.tabs[page.tab]?.title ?? page.tab;
}

/** The session id inside a `session:12` tab id. */
const sessionIdOf = (id: string): number => Number(id.slice("session:".length));

/** Every host's bridge, for the question a host asks before a running session's tab closes. */
const HOST_BRIDGES = { each: eachHostBridge, bridgeFor };

/** What a host with nothing heard from it yet has standing. */
const NO_NOTICES: NoticesView = { notices: [], away: [], atConnect: new Set() };

/** The last segment of a path, for a session in no project the scan found. */
const folderName = (path: string): string =>
  path
    .split(/[\\/]+/)
    .filter((part) => part !== "")
    .at(-1) ?? path;

/** Settings > Devices' reach: the devices and phones stores and the window's own connection to each host. */
const DEVICES_DEPS = {
  devices,
  phones,
  copy: async (text: string) =>
    (await desktop.invoke("clipboard:write", text)).outcome !== "refused",
  localConnection: localHostConnection,
  remoteConnection: (id: string) => remoteHostLinks.connection(id),
};

/** Settings > Updates' reach: the updates store, over the window's own connection to this PC's host. */
const UPDATE_DEPS = { updates };

/** No remote hosts, as one value so a hook's input does not change every render. */
const NO_HOSTS: readonly RemoteHost[] = [];
const NO_HOST_IDS: readonly string[] = [];

export function App(): JSX.Element {
  const launcher = useLauncher();
  /**
   * Show in Explorer for a path on `host`: this PC's file manager shows this
   * PC's folders only, so a surface showing a host on another computer offers
   * none rather than a button that does nothing.
   */
  const revealOn = (host: string): ((path: string) => void) | undefined =>
    host === LOCAL_HOST_KEY ? launcher.reveal : undefined;
  const { discovery, settings, info } = launcher;

  /**
   * The panes, or null while they are still the saved ones.
   *
   * Null and not the empty layout because the two are different states:
   * nothing has been arranged this run, versus every tab has been closed. Only
   * the first should fall back to what the last launch left behind.
   *
   * Restoring is therefore a *derivation* (`open`, below) rather than an effect
   * that copies the setting into state once it lands. The settings arrive over
   * IPC a moment after the first paint, so a sync would render the empty window
   * first and the real one after.
   */
  const [layout, setLayout] = useState<PaneLayout | null>(null);
  /** The pane given the whole window, by its group's id, or null for the arrangement. */
  const [maximized, setMaximized] = useState<number | null>(null);
  /**
   * The tab being dragged out of a strip, or null. Every pane's drop zones
   * wake for the length of the gesture, and need to know which tab it is to
   * say which zones would do anything.
   */
  const [draggingTab, setDraggingTab] = useState<string | null>(null);
  /**
   * A pane's `+` was pressed and what it opened is on screen: which pane (its
   * group's id), the
   * button it hangs from, and the folder that pane is about, read once when it
   * opened.
   */
  const [newTab, setNewTab] = useState<{
    group: number;
    anchor: HTMLElement;
    folder: string | null;
    /** The host it opens on: the pane's front tab's while connected, else this PC. */
    host: string;
  } | null>(null);
  /**
   * The file tab standing as a preview - opened by a single click, replaced by
   * the next one (`openFile`). Not written down: a restart reopens it as an
   * ordinary tab, which is what a tab that survived a restart is.
   */
  const [preview, setPreview] = useState<string | null>(null);
  /**
   * The page standing as the preview in each plugin's strip, by plugin
   * (`placePluginPage`). A strip's preview is its own, apart from the pane's.
   * Not written down, for the reason `preview` is not.
   */
  const [pagePreviews, setPagePreviews] = useState<ReadonlyMap<string, string>>(
    new Map(),
  );
  /** Ctrl+P, open on this project, or null. */
  const [quickOpenRoot, setQuickOpenRoot] = useState<string | null>(null);
  /** Which half of it: names (Ctrl+P) or text (Ctrl+Shift+F). */
  const [quickOpenMode, setQuickOpenMode] = useState<QuickOpenMode>("files");
  /**
   * A note's Preview / Source / Edit, by file key. Absent is Preview. Kept per
   * file rather than per tab, so a note closed in Source opens in Source.
   */
  const [docModes, setDocModes] = useState<ReadonlyMap<string, DocumentMode>>(
    new Map(),
  );
  /** Notes with a draft that is not on disk - the tab strip's dot. */
  const [docDirty, setDocDirty] = useState<ReadonlySet<string>>(new Set());
  /** Agent pages whose file the host cannot load (Not loaded): the tab's warn glyph. */
  const [badAgentTabs, setBadAgentTabs] = useState<ReadonlySet<string>>(
    new Set(),
  );
  /** The one change to an agent made without asking, with its Undo, until it is closed or the next replaces it. */
  const agentToasts = useAgentToast();
  const agentToast = agentToasts.toast;
  /**
   * Where a file opened from a text search lands, by file key: the line and
   * the words; or the line a session's agent opened it at, which leaves the
   * keyboard where it is.
   */
  const [fileReveals, setFileReveals] = useState<
    ReadonlyMap<string, QuickOpenAt | { line: number; term: null; focus: false }>
  >(new Map());
  /** The section of Settings in the pane; the sidebar lists the rest. */
  const [settingsSection, setSettingsSection] =
    useState<SettingsSectionId>("general");
  /** A host whose floti the sidebar asked to update, which Settings > Hosts starts on. */
  const [hostUpdateRequest, setHostUpdateRequest] = useState<{
    id: string;
    nonce: number;
  } | null>(null);
  /** Whether the add-a-host dialog is open, from Settings > Hosts or the sidebar. */
  const [addingHost, setAddingHost] = useState(false);
  /** Where each file tab's caret is, so VS Code opens at the same line. */
  const fileCarets = useRef(new Map<string, number>());
  const [sidebarView, setSidebarView] = useState<SidebarView>("sessions");
  const pluginState = usePlugins();
  /** The plugins that are on, by id: only these have tabs, panels and rail icons. */
  const plugins = pluginState.live;
  /** Plugins' secret requests, answered one dialog at a time, in order, each on the host whose plugin asked. */
  const [secretAsks, setSecretAsks] = useState<
    OnHost<Extract<PluginUiRequest, { kind: "secret" }>>[]
  >([]);
  /** Sessions plugins asked to start, put to the user one dialog at a time, in order, each on its plugin's host. */
  const [sessionAsks, setSessionAsks] = useState<
    OnHost<Extract<PluginUiRequest, { kind: "session" }>>[]
  >([]);
  /** The front one's launch: under way, or why it did not start. */
  const [sessionAskState, setSessionAskState] = useState<{
    busy: boolean;
    error: string | null;
  }>({ busy: false, error: null });
  /** Ctrl+Shift+P. */
  const [paletteOpen, setPaletteOpen] = useState(false);
  /** Ctrl+H: History, over whatever is on screen. */
  const [historyOpen, setHistoryOpen] = useState(false);
  /** What History opens with typed in: a session's agent's search, or nothing. */
  const [historySeed, setHistorySeed] = useState("");
  /** What had the keyboard when History opened, given back when it closes without acting. */
  const historyReturn = useRef<HTMLElement | null>(null);
  /** The sentence History's last resume or rename was refused with. */
  const [historyError, setHistoryError] = useState<string | null>(null);
  /** The rail's current view, pressed again, puts the sidebar away. */
  const [sidebarHidden, setSidebarHidden] = useState(false);
  /** The last tab click's row, for the Sessions tree to bring into view. */
  const [treeReveal, setTreeReveal] = useState<TreeReveal | null>(null);
  /** Bumped when a file tab is clicked: the Files tree scrolls to its row. */
  const [filesRevealSeq, setFilesRevealSeq] = useState<number | undefined>(
    undefined,
  );
  const revealCount = useRef(0);
  /** The project a session is starting in, from its page or its `+`. */
  const [launchingPath, setLaunchingPath] = useState<string | null>(null);
  /**
   * The row the sessions pane has open, by pid - the one key a session the desktop
   * does not host also has. Held here rather than in the pane because a pane
   * can be thrown away and rebuilt at will, and a selection that unmounted with
   * it would drop whenever somebody looked at another tab.
   */
  const [selectedLiveId, setSelectedLiveId] = useState<string | null>(null);
  /** Each pane's body by its group's id, measured to open a pty at roughly the right grid. */
  const bodyRefs = useRef(new Map<number, HTMLDivElement>());

  const profileState = useProfiles();
  const newSession = useNewSession();
  /** What Ask for changes sends the session the launcher starts for it. */
  const firstTurn = useFirstTurn(newSession.open, sendTurn);
  /** The launcher's host's profiles, read through its bridge while the launcher is on another host. */
  const launcherProfiles = useProfiles(newSession.host);
  // Whether the window has its host: lost from a crash until it is back.
  const hostLink = useSyncExternalStore(hostState.subscribe, hostState.get);
  const seenLocalVersion = useSyncExternalStore(
    seenHostVersion.subscribe,
    seenHostVersion.get,
  );
  /** Where main's link to this PC's host stands: the start-up view, the status bar and the tree say it. */
  const localStep = useLocalHostStep(localHostStep);
  /** Whether main is restarting this PC's host onto this run's floti, which the status bar and the tree say. */
  const localHostUpdating = localStep?.step === "updating";
  /** Whether this PC's host can be used: the one notice says why not, and what waits on it says it waits. */
  const localUsable = useLocalHostUsable(localHostUsable);
  const localHostWaiting = localUsable.unusable !== null;
  const hostNotice = localHostNotice(localUsable, hostLink.lost);
  /** Which of this PC's host and this desktop is behind, while they differ (`localHostVersions`). */
  const localVersions =
    seenLocalVersion === null || info === null
      ? null
      : localHostVersions(seenLocalVersion, info.version);
  // Each host on another computer: where its link stands and what runs there.
  // A remote host's drop is its own and shows no host-stopped notice.
  const remoteView = useSyncExternalStore(
    remoteHostLinks.subscribe,
    remoteHostLinks.get,
  );
  /** The hosts on other computers this device has added, kept in its own settings. */
  const listedHosts = useMemo(() => settings?.hosts ?? NO_HOSTS, [settings]);
  const listedHostIds = useMemo(
    () => listedHosts.map((host) => host.id),
    [listedHosts],
  );
  const connectedHostIds = useMemo(
    () =>
      listedHostIds.filter(
        (id) => remoteView[id]?.connection?.state === "connected",
      ),
    [listedHostIds, remoteView],
  );
  /** What the window has read of each: its folders, pins and sessions, each through its own bridge. */
  const hostWork = useHostWorkspaces(listedHostIds, connectedHostIds);
  /** What each connected host keeps of the pages agents made. */
  const artifacts = useHostStates(
    "artifacts:list",
    useMemo(() => [LOCAL_HOST_KEY, ...connectedHostIds], [connectedHostIds]),
  );
  /** The plain terminals open on each host, whichever device opened them. */
  const plainTerminals = useSyncExternalStore(
    openTerminals.subscribe,
    openTerminals.get,
  );
  /** Each connected host's plugins, read through its own bridge: the rail lists their panels after this PC's. */
  const remotePlugins = useHostPlugins(connectedHostIds);
  /** A remote host's plugins that are on, by id; none for a host not connected. */
  const pluginsOn = useCallback(
    (host: string): ReadonlyMap<string, PluginInfo> =>
      host === LOCAL_HOST_KEY
        ? plugins
        : (remotePlugins.get(host)?.live ?? NO_PLUGINS),
    [plugins, remotePlugins],
  );
  /** The hosts a launch can go to: this PC, then each connected host on another computer. */
  const launcherHosts: LauncherHost[] = useMemo(
    () => [
      { id: LOCAL_HOST_KEY, name: LOCAL_HOST_LABEL, remote: false },
      ...listedHosts
        .filter((host) => connectedHostIds.includes(host.id))
        .map((host) => ({ id: host.id, name: host.name, remote: true })),
    ],
    [listedHosts, connectedHostIds],
  );
  const hostName = useCallback(
    (host: string): string =>
      host === LOCAL_HOST_KEY
        ? LOCAL_HOST_LABEL
        : (listedHosts.find((each) => each.id === host)?.name ?? host),
    [listedHosts],
  );
  /**
   * What the window shows while main's link to a host on another computer is
   * down: the host's name, the last line its ssh or command wrote when it
   * could not get in (null while it is only trying again), and the line to
   * try by hand. Null for This PC, for a host connected, and for one nothing
   * has been heard from yet.
   */
  const hostAway = useCallback(
    (host: string): HostLost | null => {
      if (host === LOCAL_HOST_KEY) return null;
      const listed = listedHosts.find((each) => each.id === host);
      const connection = remoteView[host]?.connection ?? null;
      if (
        listed === undefined ||
        connection === null ||
        connection.state === "connected"
      )
        return null;
      return {
        hostName: listed.name,
        lastLine: failedLastLine(connection),
        tryLine: lineToTryByHand(listed),
        onReconnect: () => remoteHostLinks.reconnect(host),
      };
    },
    [listedHosts, remoteView],
  );
  // Asked again each time the window gets its host back: the new host offers what the old one lost.
  const restoreState = useRestore(hostLink.reconnects);
  const {
    offer: restoreOffer,
    unread: restoreUnread,
    answered: restoreAnswered,
    retry: retryRestore,
    dismissUnread: dismissRestoreUnread,
    restore: restoreLost,
    dismiss: dismissRestore,
  } = restoreState;
  /** Whether the Restore tab stays: it has something to show, or waits for the host (`restoreTabKept`). */
  const restoreTabShown = restoreTabKept({
    offer: restoreOffer,
    unread: restoreUnread,
    answered: restoreAnswered,
    hostWaiting: localHostWaiting,
  });
  /**
   * The host History, Files, Agents and Settings' Floti host group each show:
   * kept in this window only and sent to no host, This PC until switched. A
   * host removed from this device's list falls back to This PC; one that is
   * listed but not connected stays chosen, and its surface says why it cannot
   * be read rather than showing another host's.
   */
  const [surfaceHosts, setSurfaceHosts] =
    useState<Readonly<Record<HostSurface, string>>>(LOCAL_SURFACES);
  /**
   * A project's Files asked for while Files showed another host, pointed once
   * it shows that one: at the project, or with `reveal`, at that folder in it.
   */
  const [pendingScope, setPendingScope] = useState<{
    path: string;
    host: string;
    reveal?: string;
  } | null>(null);
  const shownHostOf = (surface: HostSurface): string => {
    const chosen = surfaceHosts[surface];
    return chosen === LOCAL_HOST_KEY || listedHostIds.includes(chosen)
      ? chosen
      : LOCAL_HOST_KEY;
  };
  const historyHost = shownHostOf("history");
  // A refusal said on one host is not said on another.
  const [historyErrorHost, setHistoryErrorHost] = useState(historyHost);
  if (historyErrorHost !== historyHost) {
    setHistoryErrorHost(historyHost);
    setHistoryError(null);
  }
  const filesHost = shownHostOf("files");
  /** The host Settings' Floti host group shows: every section in it, Plugins and Secrets included. */
  const settingsHost = shownHostOf("settings");
  const showHostOn = useCallback(
    (surface: HostSurface, host: string) =>
      setSurfaceHosts((current) =>
        current[surface] === host ? current : { ...current, [surface]: host },
      ),
    [],
  );
  /** Whether the window can reach this PC's host now: it has it, and it can be used. */
  const localReached = hostLink.lost === null && !localHostWaiting;
  /**
   * Every host a surface can show: This PC, then each host on another
   * computer this device lists, in Settings > Hosts' order, each saying
   * whether the window can reach it now. One out of reach can still be
   * shown: its surface says why it cannot be read.
   */
  const choiceHosts: readonly HostChoiceHost[] = useMemo(
    () => [
      {
        id: LOCAL_HOST_KEY,
        name: LOCAL_HOST_LABEL,
        remote: false,
        away: !localReached,
      },
      ...listedHosts.map((host) => ({
        id: host.id,
        name: host.name,
        remote: true,
        away: !connectedHostIds.includes(host.id),
      })),
    ],
    [listedHosts, connectedHostIds, localReached],
  );
  /**
   * A surface's host switch (`HostSwitch`: segmented, or a menu for many
   * hosts or long names). Absent while only one host is connected and it is
   * the one shown, which leaves the surface as it always was.
   */
  const hostChoiceFor = (surface: HostSurface): HostChoice | undefined => {
    const host = shownHostOf(surface);
    return launcherHosts.length < 2 && host === LOCAL_HOST_KEY
      ? undefined
      : {
          hosts: choiceHosts,
          host,
          onHostChange: (next) => showHostOn(surface, next),
        };
  };
  const history = useHistoryPalette(historyHost, historyOpen, historySeed);
  const check = useUpdate(UPDATE_DEPS, info?.version ?? null);
  const ownData = useOwnDataCopy();
  const themes = useThemes();
  /*
   * Every live session on the machine, and what the desktop's own are holding. Held
   * here rather than inside the sessions pane because the tree and the launch
   * warning need it whether or not that pane has ever been opened.
   */
  const machineSessions = useLiveSessions();
  /**
   * The bar's offer is a standing fact - a newer release exists - from what
   * the host's last check that read the release list found, which a check
   * that could not reach it leaves standing.
   */
  const update =
    check.view !== null &&
    check.view.newer &&
    check.view.newest !== null &&
    check.view.unavailable === null
      ? { latest: check.view.newest }
      : null;
  /** Late-bound for the reason `focusSessionRef` is: starting a session needs
   * the panes, and setup is read before they exist. */
  const workspaceCreatedRef = useRef<(path: string, host: string) => void>(
    () => undefined,
  );
  const onWorkspaceCreated = useCallback(
    (path: string, host: string) => workspaceCreatedRef.current(path, host),
    [],
  );
  const { rescan: rescanHere } = launcher;
  const { rescan: rescanThere } = hostWork;
  /** A rescan of one host's folders, through its own bridge. */
  const rescanOn = useCallback(
    (host: string) =>
      host === LOCAL_HOST_KEY ? rescanHere() : rescanThere(host),
    [rescanHere, rescanThere],
  );
  const setup = useSetup(settings, rescanOn, onWorkspaceCreated);
  /**
   * Template authoring, held at app level because both of its entry points are:
   * the New Workspace dialog and Settings reach the manager, and a workspace's page
   * reaches "Save as template".
   */
  const templates = useTemplates();
  const shells = useShells();
  /**
   * The browser pane's views, which live in the main process, as does the
   * history the address bar suggests from: main is the side that knows a
   * navigation succeeded.
   */
  const browsers = useBrowsers();
  const browserViews = browsers.views;

  /**
   * What the Terminal group shows, and one writer for them. All but the last are
   * terminal preferences and reach the terminals through `settings:write`;
   * `projectShellHeightPct` is layout, and sits in that group because it is
   * where somebody looks for the shell.
   */
  const terminalSettings = useMemo(
    () => ({
      terminalFontFamily: settings?.terminalFontFamily ?? null,
      terminalFontSize:
        settings?.terminalFontSize ?? DEFAULT_SETTINGS.terminalFontSize,
      terminalTextSmoothing:
        settings?.terminalTextSmoothing ??
        DEFAULT_SETTINGS.terminalTextSmoothing,
      terminalCursorStyle:
        settings?.terminalCursorStyle ?? DEFAULT_SETTINGS.terminalCursorStyle,
      terminalCursorBlink:
        settings?.terminalCursorBlink ?? DEFAULT_SETTINGS.terminalCursorBlink,
      terminalScrollback:
        settings?.terminalScrollback ?? DEFAULT_SETTINGS.terminalScrollback,
      terminalShell: settings?.terminalShell ?? null,
      projectShellHeightPct:
        settings?.projectShellHeightPct ??
        DEFAULT_SETTINGS.projectShellHeightPct,
    }),
    [settings],
  );

  const { writeSettings } = launcher;
  const locateShell = useCallback(() => {
    void desktop
      .invoke("path:chooseFile", { title: "Choose a shell" })
      .then(({ path }) => {
        if (path !== null) writeSettings({ terminalShell: path });
      });
  }, [writeSettings]);
  /**
   * A shell's path typed in Settings: the host checks it as it checks the
   * shells it finds, and only a path it kept becomes the setting. Answers the
   * sentence the row shows when it is refused.
   */
  const chooseShellPath = useCallback(
    async (typed: string): Promise<string | null> => {
      try {
        const { shell, problem } = await desktop.invoke("pterm:checkShell", {
          path: typed,
        });
        if (shell === null) return problem ?? `${typed} is not a shell.`;
        writeSettings({ terminalShell: shell.path });
        return null;
      } catch (error) {
        return `The shell could not be checked: ${(error as Error).message}`;
      }
    },
    [writeSettings],
  );

  const savedShellHeight =
    settings?.projectShellHeightPct ?? DEFAULT_SETTINGS.projectShellHeightPct;
  const setShellHeight = useCallback(
    (projectShellHeightPct: number) => writeSettings({ projectShellHeightPct }),
    [writeSettings],
  );

  /**
   * The tree's star, both directions. Composed from `settings` rather than from
   * what the tree is holding, so two stars pressed in quick succession cannot
   * each write the other away.
   */
  const togglePin = useCallback(
    (path: string) => {
      const held = settings?.pinnedProjects ?? DEFAULT_SETTINGS.pinnedProjects;
      writeSettings({
        pinnedProjects: withProjectPinned(
          held,
          path,
          !isProjectPinned(held, path),
        ),
      });
    },
    [settings, writeSettings],
  );

  /** The profile being edited, or a seeded draft from "save as profile". Null
   * when the dialog is closed. */
  const [editing, setEditing] = useState<Profile | ProfileDraft | null>(null);
  const profileBackends = useInstalledBackends(LOCAL_HOST_KEY, editing !== null);
  const [saveProblems, setSaveProblems] = useState<string[]>([]);
  /**
   * A remote project page's Save as profile: a draft for that host's own
   * profile editor in the Profiles sidebar, which keeps it on that host.
   * The nonce makes the same project asked twice a second request.
   */
  const [profileRequest, setProfileRequest] = useState<{
    host: string;
    draft: ProfileDraft;
    nonce: number;
  } | null>(null);
  const [saving, setSaving] = useState(false);

  const projectsByPath = useMemo(() => {
    const map = new Map<string, Project>();
    for (const project of discovery?.projects ?? [])
      map.set(project.path, project);
    return map;
  }, [discovery]);

  // ---------------------------------------------------------------------------
  // The panes
  // ---------------------------------------------------------------------------

  /** Late-bound so the sessions hook can bring a session forward on a
   * notification click, before the layout below exists to do it with. */
  const focusSessionRef = useRef<(id: number) => void>(() => undefined);
  const activateSession = useCallback(
    (id: number) => focusSessionRef.current(id),
    [],
  );
  const sessionState = useSessions(activateSession, hostLink.reconnects);
  const {
    sessions,
    activity: sessionActivity,
    listed: sessionsListed,
  } = sessionState;

  const sessionsById = useMemo(() => {
    const map = new Map<number, SessionRecord>();
    for (const session of sessions) map.set(session.id, session);
    return map;
  }, [sessions]);

  const savedLayout = settings?.paneLayout ?? null;
  const settingsLoaded = settings !== null;

  /** This PC's sessions that wait on work of their own, and each other host's. */
  const pending = useMemo(
    () => pendingSessions(sessions, (id) => sessionActivity.get(id)?.activity),
    [sessions, sessionActivity],
  );
  const pendingThere = useMemo(
    () =>
      new Map(
        [...hostWork.byHost].map(([host, work]) => [
          host,
          pendingSessions(
            work.sessions,
            (id) => work.activity.get(id)?.activity,
          ),
        ]),
      ),
    [hostWork.byHost],
  );

  /** Another host's session by its id there, as the window last heard it. */
  const remoteSessionOf = useCallback(
    (host: string, id: number): SessionRecord | undefined =>
      hostWork.byHost.get(host)?.sessions.find((session) => session.id === id),
    [hostWork.byHost],
  );
  /** Another host's project by its path there, as its scan found it. */
  const remoteProjectOf = (host: string, path: string): Project | undefined =>
    hostWork.byHost
      .get(host)
      ?.discovery?.projects.find((project) => project.path === path);
  /** A session tab's record and what it is doing, on whichever host it runs. */
  const sessionAt = (ref: {
    id: number;
    host?: string;
  }): {
    record: SessionRecord;
    indicator: TabIndicator;
    progress: number | undefined;
  } | null => {
    const host = ref.host ?? LOCAL_HOST_KEY;
    const record =
      host === LOCAL_HOST_KEY
        ? sessionsById.get(ref.id)
        : remoteSessionOf(host, ref.id);
    if (record === undefined) return null;
    const activity =
      host === LOCAL_HOST_KEY
        ? sessionActivity.get(ref.id)
        : hostWork.byHost.get(host)?.activity.get(ref.id);
    return {
      record,
      indicator: indicatorOf(
        record,
        record.status === "running" ? activity : undefined,
        (host === LOCAL_HOST_KEY ? pending : pendingThere.get(host))?.has(
          ref.id,
        ),
      ),
      progress: activity?.progress,
    };
  };

  /**
   * Whether a tab's thing still exists. A rescan that no longer sees a project
   * closes its tab; a view main has dropped takes its tab; a session main no
   * longer hosts takes its tab.
   */
  const keep = useCallback(
    (ref: PaneRef): boolean => {
      // Another host's folder, session or plugin tab: kept while that host is
      // away, until its own word says its thing is gone (`hostTabs.ts`).
      const remote = keepRemoteTab(ref, {
        settingsLoaded,
        listed: listedHostIds,
        byHost: hostWork.byHost,
        artifact: (host, artifact) =>
          artifacts.get(host)?.some((each) => each.id === artifact) ?? null,
        pluginTab: (host, plugin, tab) =>
          (remotePlugins.get(host)?.list ?? null) === null
            ? null
            : pluginsOn(host).get(plugin)?.tabs[tab] !== undefined,
      });
      if (remote !== undefined) return remote;
      // One drawn here stays, ended or not, and while a new shell opens in
      // place of a lost one; one from the last run is there
      // while its host still has its terminal.
      if (ref.kind === "terminal")
        return (
          holdsShell(terminalShellKey(ref.id), hostOf(ref)) ||
          (hasTerminal(ref, plainTerminals) &&
            (!settingsLoaded ||
              hostOf(ref) === LOCAL_HOST_KEY ||
              listedHostIds.includes(hostOf(ref))))
        );
      // Gone once this PC's host no longer keeps it.
      if (ref.kind === "artifact")
        return (
          artifacts
            .get(LOCAL_HOST_KEY)
            ?.some((each) => each.id === ref.artifact) ?? true
        );
      if (ref.kind === "project")
        return !discovery || projectsByPath.has(ref.path);
      // The Browser tab is there while it holds a page. Its last page closing
      // closes it, as closing a browser's last tab closes the window.
      if (ref.kind === "browser") return browserViews.size > 0;
      // Until the first list, nothing has said which sessions there are: a
      // saved tab is kept rather than taken for a session that has gone.
      if (ref.kind === "session")
        return !sessionsListed || sessionsById.has(ref.id);
      // Answered, it has nothing left to show; a read that failed says so,
      // and one that waits for the host says that.
      if (ref.kind === "restore") return restoreTabShown;
      // Kept while the list is still being read, so a restored tab is not
      // dropped before its plugin has had a chance to load.
      if (ref.kind === "plugin") {
        return (
          pluginState.list === null ||
          plugins.get(ref.plugin)?.tabs[ref.tab] !== undefined
        );
      }
      // The same for a plugin's pages tab, kept while any page in it is one
      // the plugin still declares.
      if (ref.kind === "plugin-pages") {
        if (pluginState.list === null) return true;
        const plugin = plugins.get(ref.plugin);
        return (
          plugin !== undefined &&
          ref.pages.some((page) => plugin.tabs[page.tab] !== undefined)
        );
      }
      return true;
    },
    [
      discovery,
      projectsByPath,
      browserViews,
      sessionsById,
      sessionsListed,
      restoreTabShown,
      plugins,
      pluginState.list,
      settingsLoaded,
      listedHostIds,
      hostWork.byHost,
      remotePlugins,
      pluginsOn,
      plainTerminals,
      artifacts,
    ],
  );

  /**
   * What must have a tab whether or not anything placed it: the Browser tab
   * while main holds a page, since an agent opens pages nothing in this window
   * asked for.
   *
   * Sessions are not among them: they outlive this window and every device
   * sees them, so one has a tab here only where this device put one.
   */
  const hasPages = browserViews.size > 0;
  const extra = useMemo<PaneRef[]>(
    () => (hasPages ? [BROWSER_TAB] : []),
    [hasPages],
  );

  const open = useMemo(
    () => reconcile(layout ?? fromSaved(savedLayout), keep, extra),
    [layout, savedLayout, keep, extra],
  );

  /**
   * One way to change the panes.
   *
   * A functional update, so two changes in one event compose rather than the
   * second overwriting the first, and reconciled against the latest of what
   * exists - read through a ref, because a launch resolves long after the
   * render that started it. The first change of a run is what turns the saved
   * layout into this run's own.
   */
  const latest = useRef({ saved: savedLayout, keep, extra });
  useLayoutEffect(() => {
    latest.current = { saved: savedLayout, keep, extra };
  }, [savedLayout, keep, extra]);
  const commit = useCallback((op: (current: PaneLayout) => PaneLayout) => {
    setLayout((current) => {
      const { saved, keep: exists, extra: unplaced } = latest.current;
      return op(reconcile(current ?? fromSaved(saved), exists, unplaced));
    });
  }, []);

  /**
   * What the window knows of children shown in their parent's tab, while this
   * device shows them (Settings > Sessions): the sessions each host lists, and
   * which parent tabs' panes have room (`familyRooms.ts`). A child shown there
   * has no tab and is open here all the same.
   */
  const showChildren =
    settings?.showChildrenInParentTab ??
    DEFAULT_SETTINGS.showChildrenInParentTab;
  /** Whether commands have cards there too, without being opened. */
  const commandCards =
    settings?.showCommandsInParentTab ??
    DEFAULT_SETTINGS.showCommandsInParentTab;
  /**
   * The default agent CLI of `host` (Settings > Sessions), which its
   * launchers start on until one is picked: each host keeps its own. A host
   * whose settings are not read yet reads as the default's default.
   */
  const defaultBackendOn = (host: string): string =>
    (host === LOCAL_HOST_KEY
      ? settings?.defaultBackend
      : hostWork.byHost.get(host)?.settings?.defaultBackend) ??
    DEFAULT_SETTINGS.defaultBackend;
  /**
   * The agent CLIs each host the window can start on has installed, read
   * again when this PC's setup finds a change or a host connects.
   */
  const startableHosts = useMemo(
    () => [LOCAL_HOST_KEY, ...connectedHostIds],
    [connectedHostIds],
  );
  const installedOn = useLaunchBackends(
    startableHosts,
    JSON.stringify(setup.agents),
  );
  /**
   * What the tree's `+` and a project page's Start offer on `host`: its
   * installed agent CLIs, the one a start that names none runs on first:
   * the host's pick from its order and what is ready, or its default agent
   * CLI from a host that does not say.
   */
  const launchBackendsOn = (host: string) =>
    startOrder(installedOn.get(host), defaultBackendOn(host));
  const roomOf = useFamilyRoomOf();
  const family = useMemo<FamilyScope | null>(
    () =>
      showChildren
        ? {
            sessions: new Map<string, readonly SessionRecord[]>([
              [LOCAL_HOST_KEY, sessions],
              ...listedHostIds.map(
                (host): [string, readonly SessionRecord[]] => [
                  host,
                  hostWork.byHost.get(host)?.sessions ?? [],
                ],
              ),
            ]),
            roomOf,
            commandCards,
          }
        : null,
    [
      showChildren,
      sessions,
      listedHostIds,
      hostWork.byHost,
      roomOf,
      commandCards,
    ],
  );

  /** The children each session tab here holds in its family view, by host and then the parent's row id. */
  const heldFamilies = useMemo(
    () =>
      new Map(
        [...(family?.sessions ?? new Map<string, readonly SessionRecord[]>())].map(
          ([host, there]) => [host, familiesHere(open, there, host)] as const,
        ),
      ),
    [open, family],
  );

  /** The running sessions this device has no tab for and no family view shows. */
  const notOpen = useMemo(
    () =>
      notOpenHere(open, sessions, LOCAL_HOST_KEY, family),
    [open, sessions, family],
  );
  /**
   * The window's connection carries the terminals of the sessions with a tab
   * here and of the children a parent's tab here shows, and only those: one
   * opened from the sessions pane starts on a new stream that draws its screen
   * as it is.
   */
  // The same for each host on another computer, told again each time the
  // window is connected to it again: a tab whose host dropped kept its last
  // screen, and reattaches here.
  useShownSessionTabs(open, connectedHostIds, hostSessionTabs.show, family);

  const shownMax =
    maximized !== null && groupById(open, maximized) !== undefined
      ? maximized
      : null;
  const shownGroups = useMemo(
    () =>
      shownMax === null ? open.groups.map((group) => group.id) : [shownMax],
    [open.groups, shownMax],
  );
  const sidebarShown = !sidebarHidden && shownMax === null;
  /**
   * The panes sharing the window's width with another: every page in one gets
   * the narrower layout. A pane stacked above or below another still has the
   * whole width, and keeps the wide one.
   */
  const narrow = useMemo(() => {
    if (shownMax !== null) return new Set<number>();
    const rects = paneRects(open);
    return new Set(
      open.groups.flatMap((group) =>
        (rects.get(group.id)?.width ?? 1) < 0.999 ? [group.id] : [],
      ),
    );
  }, [open, shownMax]);
  // Memoized rather than looked up in the body: a group looked up there is, to
  // the React Compiler, something that may be mutated later, which would cost
  // every callback that depends on it its memoization. A hook's result is
  // frozen.
  const focusedGroup = useMemo(() => groupById(open, open.focused), [open]);
  const front = focusedGroup === undefined ? null : activeRef(focusedGroup);
  const frontId = front === null ? null : paneId(front);
  /** The tab in front of each pane on screen. */
  const visible = useMemo(
    () =>
      shownGroups.flatMap((id) => {
        const group = groupById(open, id);
        const ref = group === undefined ? null : activeRef(group);
        return ref === null ? [] : [ref];
      }),
    [open, shownGroups],
  );

  /**
   * The plugins Settings > Plugins lists: the host it shows. A remote host's
   * come through its own bridge while it is connected; while it is not, the
   * page says so rather than listing another host's.
   */
  const shownPluginState =
    settingsHost === LOCAL_HOST_KEY
      ? pluginState
      : (remotePlugins.get(settingsHost) ?? {
          list: null,
          error: `${hostName(settingsHost)} is not connected, so its plugins cannot be read.`,
          live: NO_PLUGINS,
        });
  /** Why a host's plugins cannot be read, or null while they can (or have not answered yet). */
  const pluginsUnreadOn = (host: string): string | null =>
    host === LOCAL_HOST_KEY
      ? pluginState.error
      : connectedHostIds.includes(host)
        ? (remotePlugins.get(host)?.error ?? null)
        : `${hostName(host)} is not connected, so its plugins cannot be read.`;
  /** A plugin's Settings page, with Settings' Floti host group showing the plugin's host. */
  const openPluginSettings = (host: string, path: string): void => {
    showHostOn("settings", host);
    openSettings(pluginSection(path));
  };
  /** The plugin whose Settings page is chosen, and whether that page is on screen to be kept current. */
  const settingsPlugin = settingsSection.startsWith("plugin:")
    ? ((shownPluginState.list ?? []).find(
        (plugin) => pluginSection(plugin.path) === settingsSection,
      ) ?? null)
    : null;
  const settingsOnScreen = visible.some((ref) => ref.kind === "settings");
  const pluginSettings = usePluginSettings(
    settingsOnScreen && settingsPlugin !== null ? settingsPlugin.path : null,
    settingsHost,
  );
  /** The secrets of the host whose plugin asks for one, whichever host Settings shows. */
  const secretAsk = secretAsks[0] ?? null;
  const askSecrets = usePluginSettings(null, secretAsk?.host ?? LOCAL_HOST_KEY);
  /** Settings > Devices, read only while it is on screen. */
  const devicesSettings = useDevicesSettings(
    DEVICES_DEPS,
    settingsOnScreen && settingsSection === "devices",
    listedHosts,
    remoteView,
  );

  /**
   * Brings a tab forward from outside its pane - the tree, a notification, the
   * status bar - and gives the window back if that tab is in a pane the
   * maximized one is hiding.
   */
  const focusTab = useCallback(
    (id: string) => {
      const at = findTab(open, id);
      if (at === null) return;
      commit((current) => activateTab(current, id));
      setMaximized((current) =>
        current === null || current === at.group ? current : null,
      );
    },
    [open, commit],
  );

  /** Opens a tab in the focused pane, or brings it forward where it already is. */
  const openPane = useCallback(
    (ref: PaneRef) => {
      const at = findTab(open, paneId(ref));
      commit((current) => openTab(current, ref));
      if (at !== null) {
        setMaximized((current) =>
          current === null || current === at.group ? current : null,
        );
      }
    },
    [open, commit],
  );

  /**
   * What the window does with what a plugin page says to it: a key the page
   * did not take is pressed again here, on its frame, so the desktop's shortcuts work
   * from inside a plugin as from anywhere else; a tab's title goes on its tab,
   * or on its page in a plugin's strip. Set once - the relay outlives renders,
   * and `commit` is stable.
   */
  useEffect(() => {
    setPluginFrameHooks({
      key: (_spec, element, key) => {
        element.dispatchEvent(
          new KeyboardEvent("keydown", {
            ...key,
            bubbles: true,
            cancelable: true,
          }),
        );
      },
      title: (spec, title) => {
        if (spec.surface === "tab")
          commit((current) => retitlePluginSurface(current, spec.key, title));
      },
      // The page asked to stay: a page in a strip stops being its preview, a
      // plugin tab the pane's.
      keep: (spec) => {
        if (spec.surface !== "tab") return;
        if (isPluginPageId(spec.key))
          setPagePreviews((current) =>
            withoutPreview(current, spec.plugin, spec.key),
          );
        else setPreview((current) => (current === spec.key ? null : current));
      },
    });
  }, [commit]);

  /**
   * Opens one of a plugin's tabs, or brings it forward: as a page in the
   * plugin's own tab when it declares `pageStrip`, and as a tab of its own in
   * the focused pane when it does not. Either way, the title it was asked for
   * this time is the one it shows, and `asPreview` opens it as the preview the
   * next one replaces - the strip's own, or the pane's that files use.
   *
   * The preview that comes back is worked out from the layout on screen, as
   * `openFileAt` does, because an updater has to be pure.
   */
  const openPluginTab = useCallback(
    (
      plugin: string,
      tab: string,
      params: PluginParams,
      title: string | null,
      asPreview: boolean,
      host: string = LOCAL_HOST_KEY,
    ) => {
      // A remote host's plugin opens each of its tabs as a tab of its own,
      // naming the host; the page strip is this PC's plugins' only.
      if (host === LOCAL_HOST_KEY && plugins.get(plugin)?.pageStrip === true) {
        const page = { tab, params, title };
        const was = pagePreviews.get(plugin) ?? null;
        const at = findTab(open, pluginPagesId(plugin));
        const placed = placePluginPage(open, plugin, page, was, !asPreview);
        commit(
          (current) =>
            placePluginPage(current, plugin, page, was, !asPreview).layout,
        );
        setPagePreviews((current) =>
          withPreview(current, plugin, placed.preview),
        );
        if (at !== null)
          setMaximized((current) =>
            current === null || current === at.group ? current : null,
          );
        return;
      }
      const ref: PaneRef =
        host === LOCAL_HOST_KEY
          ? { kind: "plugin", plugin, tab, params, title }
          : { kind: "plugin", plugin, tab, params, title, host };
      const id = paneId(ref);
      const still =
        preview !== null && findTab(open, preview) !== null ? preview : null;
      const placed = openTabWithPreview(open, ref, still, !asPreview);
      const landed = findTab(placed.layout, id);
      commit((current) => {
        const next = openTabWithPreview(current, ref, still, !asPreview).layout;
        return title === null ? next : retitleTab(next, id, title);
      });
      setPreview(placed.preview);
      setMaximized((current) =>
        current === null || current === landed?.group ? current : null,
      );
    },
    [plugins, pagePreviews, preview, open, commit],
  );

  /**
   * A plugin tab that left the layout ends - closed, or replaced as the
   * preview. Read off the layout, as the pages below are.
   */
  const openPluginTabs = useMemo(
    () =>
      new Set(
        open.groups.flatMap((group) =>
          group.tabs.flatMap((ref) =>
            ref.kind === "plugin" ? [pluginTabKey(ref)] : [],
          ),
        ),
      ),
    [open],
  );
  useEffect(() => {
    disposePluginFrames(
      (spec) =>
        spec.surface === "tab" &&
        !isPluginPageId(spec.key) &&
        !openPluginTabs.has(spec.key),
    );
  }, [openPluginTabs]);

  /**
   * A page that left its plugin's strip ends - closed, closed with its tab,
   * or let go to make room. Read off the layout rather than said at each of
   * those, so no way of leaving can leave a page running with nowhere to be.
   */
  const openPages = useMemo(() => openPluginPageIds(open), [open]);
  useEffect(() => {
    disposePluginFrames(
      (spec) => isPluginPageId(spec.key) && !openPages.has(spec.key),
    );
  }, [openPages]);

  /**
   * A plugin turned off or removed takes its pages with it, and a page from a
   * revision the plugin has moved past ends. One on screen was already
   * reloaded by its slot; this is for the ones parked off it.
   */
  useEffect(() => {
    disposePluginFrames((spec) => {
      const host = spec.host ?? LOCAL_HOST_KEY;
      // Judged only against a list that has been read: a host that is away,
      // or has not answered yet, keeps its frames.
      const listed =
        host === LOCAL_HOST_KEY
          ? pluginState.list
          : (remotePlugins.get(host)?.list ?? null);
      if (listed === null)
        return host !== LOCAL_HOST_KEY && !listedHostIds.includes(host);
      const plugin = pluginsOn(host).get(spec.plugin);
      if (plugin === undefined || spec.revision !== plugin.revision)
        return true;
      if (spec.surface === "tab") return plugin.tabs[spec.name] === undefined;
      if (spec.surface === "panel")
        return plugin.panels[spec.name] === undefined;
      return true;
    });
  }, [pluginsOn, pluginState.list, remotePlugins, listedHostIds]);

  /**
   * The saved panes, written back whenever the arrangement changes.
   *
   * Compared as JSON against what is stored, so the write that comes back as a
   * `settings:changed` broadcast finds nothing to do - an effect keyed on the
   * settings object would re-arm on its own write forever. Debounced because a
   * drag moves a tab at a time and every write is a settings round trip.
   */
  const savedJson = useMemo(() => JSON.stringify(toSaved(open)), [open]);
  const storedJson = useMemo(() => JSON.stringify(savedLayout), [savedLayout]);
  useEffect(() => {
    if (!settingsLoaded || savedJson === storedJson) return undefined;
    const timer = setTimeout(() => {
      writeSettings({ paneLayout: JSON.parse(savedJson) as SavedPaneLayout });
    }, 500);
    return () => clearTimeout(timer);
  }, [settingsLoaded, savedJson, storedJson, writeSettings]);

  /*
   * The process pass runs only while the sessions pane is on screen. One
   * enumeration costs 400ms of a child process, so "off unless somebody is
   * looking" is the whole budget. Reference-counted in main.
   */
  const sessionsPaneOpen = visible.some((ref) => ref.kind === "sessions");
  const watchResources = machineSessions.watch;
  useEffect(() => {
    if (!sessionsPaneOpen) return undefined;
    watchResources(true);
    // Each connected host on another computer runs its own pass while the pane looks.
    remoteHostLinks.watch(true);
    return () => {
      watchResources(false);
      remoteHostLinks.watch(false);
    };
  }, [sessionsPaneOpen, watchResources]);

  /**
   * Which page is on screen, told to every view: the one in front of the
   * Browser tab, while that tab is in front of a pane. A page reports its own
   * rectangle while it is mounted; one that goes behind another page, or a
   * Browser tab that goes behind another tab or into a pane the maximized one
   * hides, has to be stood down by something that is still rendering.
   */
  const { setShowing: setBrowserShowing, active: frontPage } = browsers;
  const browserShown = visible.some((ref) => ref.kind === "browser");
  useEffect(() => {
    // A blank page's view is clear and would take the clicks meant for the
    // empty state drawn under it, so it stays off the screen until it loads.
    for (const [id, page] of browserViews)
      setBrowserShowing(
        id,
        browserShown && id === frontPage && !browserPageBlank(page),
      );
  }, [browserViews, browserShown, frontPage, setBrowserShowing]);

  // Each host decides whether one of its sessions ending is worth a
  // notification, and which window a session's desktop tools open in, and
  // both turn on which of its sessions are actually on screen - which only
  // this side knows (`focusByHost.ts`).
  const visibleSessionKey = JSON.stringify(
    visible.flatMap((ref) =>
      ref.kind === "session" ? [[hostOf(ref), ref.id] as const] : [],
    ),
  );
  const focusTold = useRef<ReadonlySet<string>>(new Set());
  useEffect(() => {
    const shown = (
      JSON.parse(visibleSessionKey) as [string, number][]
    ).map(([host, id]) => sessionRef(id, host));
    const byHost = focusByHost(shown, focusTold.current);
    for (const [host, ids] of byHost)
      bridgeFor(host).send("session:focus", { ids });
    focusTold.current = stillTold(byHost);
  }, [visibleSessionKey]);

  /**
   * The project the focused pane is about, for a browser tab opened beside it.
   *
   * Derived from `open` inside a memo rather than from `front` in the render
   * body: `front` is an object handed on to helpers further down, and the
   * React Compiler treats anything derived from it as possibly mutated, which
   * costs `openBrowser` its memoization.
   */
  const frontProject = useMemo(() => {
    const group = groupById(open, open.focused);
    const ref = group === undefined ? null : activeRef(group);
    if (ref?.kind === "project" || ref?.kind === "terminal") return ref.path;
    if (ref?.kind === "file") return ref.root;
    if (ref?.kind === "session" && hostOf(ref) !== LOCAL_HOST_KEY) return null;
    if (ref?.kind === "session")
      return sessionsById.get(ref.id)?.projectPath ?? null;
    return null;
  }, [open, sessionsById]);

  // ---------------------------------------------------------------------------
  // Opening things
  // ---------------------------------------------------------------------------

  const openProject = useCallback(
    (project: Project | null) => {
      if (project) openPane({ kind: "project", path: project.path });
    },
    [openPane],
  );
  const openSessions = useCallback(
    () => openPane({ kind: "sessions" }),
    [openPane],
  );
  const openHistory = useCallback(() => {
    setHistorySeed("");
    historyReturn.current =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    setHistoryError(null);
    setHistoryOpen(true);
  }, [setHistoryError]);
  /** History closed: on Escape or a press outside the keyboard goes back where it was. */
  const closeHistory = useCallback((giveBack: boolean) => {
    setHistoryOpen(false);
    const back = historyReturn.current;
    historyReturn.current = null;
    if (giveBack && back !== null) requestAnimationFrame(() => back.focus());
  }, []);
  /**
   * Settings is a tab like any other rather than a modal: it is a place, worth
   * leaving open beside a session, and a dialog over the window would be one
   * more thing to dismiss before looking at what a setting changed. Its
   * sections are a sidebar view, which opens with it.
   */
  const openSettings = useCallback(
    (section?: SettingsSectionId) => {
      if (section !== undefined) setSettingsSection(section);
      setSidebarView("settings");
      setSidebarHidden(false);
      openPane({ kind: "settings" });
    },
    [openPane],
  );

  /**
   * Where the caret should go in the Browser tab - a page's address bar (Ctrl+L,
   * a new page) or its find field (Ctrl+F) - until that page's pane has put it
   * there and said so (`onFocusRequestDone`). Answered once, so a page coming
   * back to the front later does not take the caret again.
   */
  const [browserFocus, setBrowserFocus] = useState<{
    page: number;
    what: "address" | "find";
  } | null>(null);
  const browserFocusDone = useCallback(() => setBrowserFocus(null), []);
  /** The pages whose console is open. Closed is the default: nothing is drawn. */
  const [consolePages, setConsolePages] = useState<ReadonlySet<number>>(
    () => new Set(),
  );
  const toggleConsole = useCallback(
    (page: number) =>
      setConsolePages((current) => {
        const next = new Set(current);
        if (!next.delete(page)) next.add(page);
        return next;
      }),
    [],
  );

  /**
   * A new page in the Browser tab, on whichever project the focused pane is
   * about, so it arrives on that project's last address rather than empty.
   * Main decides that from `browserProjectUrls`; nothing here reads it.
   *
   * A `project` of null asks for an empty page on purpose - the `+`'s - and
   * `into` puts the Browser tab in that pane rather than the focused one.
   * `focusAddress` gives the address bar the caret once the page is up, which
   * is what a new empty page is for.
   */
  const openBrowser = useCallback(
    (
      request: {
        url?: string;
        project?: string | null;
        into?: number;
        focusAddress?: boolean;
      } = {},
    ) => {
      const { url, project, into, focusAddress } = request;
      void browsers
        .open({
          ...(url === undefined ? {} : { url }),
          project: project === undefined ? frontProject : project,
        })
        .then((state) => {
          if (state === null) return;
          commit((current) =>
            into === undefined
              ? openTab(current, BROWSER_TAB)
              : placeIn(current, BROWSER_TAB, into),
          );
          if (focusAddress === true)
            setBrowserFocus({ page: state.id, what: "address" });
        });
    },
    [browsers, commit, frontProject],
  );

  /**
   * The rail's Browser: go to the Browser tab, opening a page only if it holds
   * none. A destination that made a new page on every press would pile pages
   * up to the cap; Ctrl+T and the strip's `+` are how another is asked for.
   */
  const showBrowser = useCallback(() => {
    if (findTab(open, paneId(BROWSER_TAB)) === null) openBrowser();
    else focusTab(paneId(BROWSER_TAB));
  }, [open, openBrowser, focusTab]);

  const showArtifacts = useCallback(
    () => openPane({ kind: "artifacts" }),
    [openPane],
  );

  /**
   * A link in rendered content. A loopback URL is by definition a thing running
   * on this machine, which is what the browser pane exists to look at; anything
   * else goes to the browser the user actually uses. `isLoopbackUrl` is the
   * function the certificate exception and the reach rule are made of, so
   * "what counts as this machine" has one answer.
   */
  const openLink = useCallback(
    (url: string) => {
      if (isLoopbackUrl(url)) openBrowser({ url });
      else void desktopOpenExternal(url);
    },
    [openBrowser],
  );

  /**
   * Open in browser on a port of a session on another computer: main forwards
   * it to this PC's loopback, and the Browser tab opens that address.
   */
  const { forwards, portProblems, openRemotePort } =
    useForwardedPorts(openBrowser);

  /**
   * What a plugin asked main for that needs the window: a tab of its own
   * opened, a secret it is missing typed in, a session started or a link
   * opened. Main has checked that the tab and the key are ones the plugin
   * declares, and that a link is an `https` address.
   */
  useEffect(() => {
    // Heard from every host: a remote host's plugin asks over that host's
    // connection, and is answered there.
    const offs: Array<() => void> = [];
    const stop = eachHostBridge((host, bridge) => {
      offs.push(
        bridge.on("plugins:ui", (request) => {
          if (request.kind === "secret") {
            setSecretAsks((current) => [...current, { ...request, host }]);
            return;
          }
          if (request.kind === "session") {
            setSessionAsks((current) => [...current, { ...request, host }]);
            return;
          }
          if (request.kind === "sessionWithdrawn") {
            setSessionAsks((current) =>
              current.filter(
                (ask) =>
                  ask.host !== host || ask.requestId !== request.requestId,
              ),
            );
            return;
          }
          if (request.kind === "link") {
            // A project of null: a plugin's link is not the address a project's
            // Browser tab should come back to.
            openBrowser({ url: request.url, project: null });
            return;
          }
          openPluginTab(
            request.plugin,
            request.tab,
            request.params,
            request.title,
            request.preview,
            host,
          );
        }),
      );
    });
    return () => {
      stop();
      for (const off of offs) off();
    };
  }, [openPluginTab, openBrowser]);

  /**
   * A launched session lands in the focused pane and takes its front - or, from
   * the launcher's "Start beside", in the pane beside it (`besideOf`), opening
   * one if the focused pane is alone - or, from a pane's `+`, in that pane
   * (`into`).
   */
  const placeSession = useCallback(
    (
      id: number,
      beside = false,
      into?: number,
      host: string = LOCAL_HOST_KEY,
    ) => {
      const ref = sessionRef(id, host);
      commit((current) =>
        into !== undefined
          ? placeIn(current, ref, into)
          : beside
            ? placeBeside(current, ref)
            : openTab(current, ref),
      );
      const landing = into ?? open.focused;
      setMaximized((current) =>
        (into === undefined && beside) ||
        (current !== null && current !== landing)
          ? null
          : current,
      );
    },
    [commit, open.focused],
  );

  /**
   * Brings a session's tab forward, or - for a session running in the host
   * that this device has no tab for - opens one in the focused pane, whose
   * screen comes on a new stream from the host.
   */
  const openSession = useCallback(
    (id: number) => {
      if (findTab(open, `session:${String(id)}`) !== null)
        focusTab(`session:${String(id)}`);
      else if (sessionsById.has(id)) placeSession(id);
    },
    [open, focusTab, sessionsById, placeSession],
  );
  useEffect(() => {
    focusSessionRef.current = openSession;
  }, [openSession]);

  /** The same for a session on a host on another computer: its tab forward, or a tab here for it. */
  const openRemoteSession = useCallback(
    (host: string, id: number) => {
      const tab = paneId(sessionRef(id, host));
      if (findTab(open, tab) !== null) focusTab(tab);
      else placeSession(id, false, undefined, host);
    },
    [open, focusTab, placeSession],
  );

  /**
   * A terminal tab in `path`: a plain shell, no `claude`. It lands where a
   * launched session would - the focused pane, the pane beside it, or `into`.
   * The id is this window's; the shell is opened when the tab first draws, or
   * joined where `terminal` names one that is open on the host already.
   */
  const nextTerminalId = useRef(1);
  const terminalOpened = useCallback(
    (id: number, pterm: number) =>
      commit((current) => showTerminal(current, id, pterm)),
    [commit],
  );
  // What a tab is saved by, once its host has listed the terminal it shows.
  useLearnStarts(open, commit, plainTerminals);
  const openTerminal = useCallback(
    (
      path: string,
      beside = false,
      into?: number,
      host: string = LOCAL_HOST_KEY,
      terminal?: Pick<PlainTerminal, "id" | "startedAtMs">,
    ) => {
      // Tabs the last run left have ids of its own.
      const id = Math.max(
        nextTerminalId.current,
        ...terminalTabs(open).map((tab) => tab.id + 1),
      );
      nextTerminalId.current = id + 1;
      const ref: PaneRef = {
        kind: "terminal",
        id,
        path,
        ...(terminal === undefined ? {} : { pterm: terminal.id }),
        ...(terminal?.startedAtMs == null
          ? {}
          : { startedAtMs: terminal.startedAtMs }),
        ...(host === LOCAL_HOST_KEY ? {} : { host }),
      };
      commit((current) =>
        into !== undefined
          ? placeIn(current, ref, into)
          : beside
            ? placeBeside(current, ref)
            : openTab(current, ref),
      );
      const landing = into ?? open.focused;
      setMaximized((current) =>
        (into === undefined && beside) ||
        (current !== null && current !== landing)
          ? null
          : current,
      );
    },
    [commit, open],
  );

  /** What the last start from a project's row or page left: each start clears what the one before it did. */
  const startFailure = useStartFailure({
    error: sessionState.launchError,
    dismiss: sessionState.dismissLaunchError,
  });
  const { begin: beginStart, fail: failStart } = startFailure;
  const launch = useCallback(
    async (project: Project) => {
      beginStart({ path: project.path, name: project.name });
      setLaunchingPath(project.path);
      try {
        const id = await sessionState.launch(
          project,
          bodyRefs.current.get(open.focused) ?? null,
        );
        if (id !== null) placeSession(id);
      } finally {
        setLaunchingPath(null);
      }
    },
    [sessionState, placeSession, open.focused, beginStart],
  );

  /**
   * A project's `+` or Start on a host on another computer: started there
   * through its own bridge, and given a tab here like any launch.
   */
  const { adopt: adoptThere, forget: forgetThere } = hostWork;
  const launchOn = useCallback(
    async (host: string, project: Project) => {
      if (host === LOCAL_HOST_KEY) {
        await launch(project);
        return;
      }
      setLaunchingPath(project.path);
      beginStart();
      try {
        const { cols, rows } = estimateGrid(
          bodyRefs.current.get(open.focused) ?? null,
        );
        const record = await bridgeFor(host).invoke("session:start", {
          cwd: project.path,
          projectPath: project.path,
          name: project.name,
          cols,
          rows,
        });
        adoptThere(host, record);
        placeSession(record.id, false, undefined, host);
      } catch (err: unknown) {
        failStart({
          host,
          path: project.path,
          name: project.name,
          text: readable(err),
        });
      } finally {
        setLaunchingPath(null);
      }
    },
    [launch, adoptThere, placeSession, open.focused, beginStart, failStart],
  );

  /**
   * A project's `+` menu or its page's chevron: a session there on the agent
   * CLI picked, named in the request. A failure is said over the panes, and
   * on the project's page, as a plain start's is.
   */
  const launchPicked = useCallback(
    async (host: string, project: Project, backend: string) => {
      setLaunchingPath(project.path);
      beginStart();
      try {
        const { cols, rows } = estimateGrid(
          bodyRefs.current.get(open.focused) ?? null,
        );
        const launched = await bridgeFor(host).invoke("session:launch", {
          cwd: project.path,
          projectPath: project.path,
          name: project.name,
          profileId: null,
          permissionMode: null,
          resume: null,
          backend,
          cols,
          rows,
        });
        if (host === LOCAL_HOST_KEY) sessionState.adopt(launched.session);
        else adoptThere(host, launched.session);
        placeSession(launched.session.id, false, undefined, host);
      } catch (err: unknown) {
        failStart({
          host,
          path: project.path,
          name: project.name,
          text: readable(err),
        });
      } finally {
        setLaunchingPath(null);
      }
    },
    [sessionState, adoptThere, placeSession, open.focused, beginStart, failStart],
  );

  /**
   * The user's answer to the front session request. Main launches what it
   * holds for the request; the window sends only the answer and the grid of
   * the pane the session lands in, and places what comes back like any launch.
   */
  const frontSessionAsk = sessionAsks[0] ?? null;
  const answerSessionAsk = useCallback(
    async (start: boolean) => {
      if (frontSessionAsk === null) return;
      const { requestId } = frontSessionAsk;
      const next = (): void => {
        setSessionAsks((current) =>
          current.filter((ask) => ask.requestId !== requestId),
        );
        setSessionAskState({ busy: false, error: null });
      };
      // A failed launch has spent the request; closing is all that is left.
      if (!start || sessionAskState.error !== null) {
        if (sessionAskState.error === null) {
          void bridgeFor(frontSessionAsk.host)
            .invoke("plugins:session", {
              requestId,
              start: false,
              cols: 0,
              rows: 0,
            })
            .catch(() => undefined);
        }
        next();
        return;
      }
      setSessionAskState({ busy: true, error: null });
      try {
        const { cols, rows } = estimateGrid(
          bodyRefs.current.get(open.focused) ?? null,
        );
        const on = frontSessionAsk.host;
        const record = await bridgeFor(on).invoke("plugins:session", {
          requestId,
          start: true,
          cols,
          rows,
        });
        if (record !== null) {
          if (on === LOCAL_HOST_KEY) sessionState.adopt(record);
          else adoptThere(on, record);
          placeSession(record.id, false, undefined, on);
        }
        next();
      } catch (err: unknown) {
        setSessionAskState({ busy: false, error: readable(err) });
      }
    },
    [
      frontSessionAsk,
      sessionAskState.error,
      sessionState,
      adoptThere,
      placeSession,
      open.focused,
    ],
  );

  /** A profile launch lands exactly the way a project launch does - or in the pane `into`. */
  const launchProfile = useCallback(
    async (profile: Profile, into?: number) => {
      const session = await profileState.launch(
        profile,
        bodyRefs.current.get(into ?? open.focused) ?? null,
      );
      if (!session) return;
      sessionState.adopt(session);
      placeSession(session.id, false, into);
    },
    [profileState, sessionState, placeSession, open.focused],
  );

  /** A profile from the `+` popover, on the host it was opened on: that host's own profile, started there. */
  const { launch: launchHostProfile } = launcherProfiles;
  const launchProfileOn = useCallback(
    async (host: string, profile: Profile, into?: number) => {
      if (host === LOCAL_HOST_KEY) {
        await launchProfile(profile, into);
        return;
      }
      const record = await launchHostProfile(
        profile,
        bodyRefs.current.get(into ?? open.focused) ?? null,
      );
      if (record === null) return;
      adoptThere(host, record);
      placeSession(record.id, false, into, host);
    },
    [launchProfile, launchHostProfile, adoptThere, placeSession, open.focused],
  );

  /**
   * A conversation from History resumed on host `on`, in the folder it ran in:
   * a session like any other once it exists, placed in a new tab. The host
   * decided whether it could be reopened and built its `--resume`. Resolves
   * to the sentence a refusal gave, or null.
   */
  const historyGrid = useCallback(
    () => estimateGrid(bodyRefs.current.get(open.focused) ?? null),
    [open.focused],
  );
  const adoptResumed = useCallback(
    (on: string, record: SessionRecord) => {
      if (on === LOCAL_HOST_KEY) sessionState.adopt(record);
      else adoptThere(on, record);
      placeSession(record.id, false, undefined, on);
    },
    [sessionState, adoptThere, placeSession],
  );
  /**
   * A background session's Open and Stop, from the Sessions page. Open shows
   * it in a new tab running its agent's own attach, placed like a resume;
   * Stop ends it through its agent's own stop, and its row leaves the lists
   * on the next pass. Each rejects with a readable sentence.
   */
  const openBackground = useCallback(
    async (live: LiveSession) => {
      if (live.background === null) return;
      const { cols, rows } = historyGrid();
      try {
        const record = await bridgeFor(LOCAL_HOST_KEY).invoke(
          "session:openBackground",
          {
            backend: live.background.backend,
            jobId: live.background.jobId,
            cols,
            rows,
          },
        );
        adoptResumed(LOCAL_HOST_KEY, record);
      } catch (err: unknown) {
        throw new Error(readable(err), { cause: err });
      }
    },
    [historyGrid, adoptResumed],
  );
  const stopBackground = useCallback(async (live: LiveSession) => {
    if (live.background === null) return;
    try {
      await bridgeFor(LOCAL_HOST_KEY).invoke("session:stopBackground", {
        backend: live.background.backend,
        jobId: live.background.jobId,
      });
    } catch (err: unknown) {
      throw new Error(readable(err), { cause: err });
    }
  }, []);
  /** One resume at a time, from the palette, its Stopped group or a conversation tab. */
  const historyResume = useConversationResume({
    grid: historyGrid,
    adopt: adoptResumed,
  });
  const { resumeOn: resumeConversation, exclusive: resumeOnce } = historyResume;

  /**
   * The sessions running now on `host`, by lower-cased conversation: what
   * History marks running or working and shows rather than resumes, and the
   * row id each is shown by.
   */
  const runningOn = useCallback(
    (host: string) => {
      const remote = host !== LOCAL_HOST_KEY;
      const work = remote ? hostWork.byHost.get(host) : undefined;
      const records = remote ? (work?.sessions ?? []) : sessionState.sessions;
      const activity = remote
        ? (work?.activity ?? new Map<number, SessionActivityState>())
        : sessionState.activity;
      const shown = new Map<string, HistoryRunning>();
      const ids = new Map<string, number>();
      for (const record of records) {
        if (record.status !== "running") continue;
        const state = activity.get(record.id);
        const conversation = state?.claudeSessionId ?? record.claudeSessionId;
        if (conversation === null) continue;
        const key = conversation.toLowerCase();
        shown.set(key, {
          working: state?.activity === "busy",
          here: findTab(open, paneId(sessionRef(record.id, host))) !== null,
        });
        ids.set(key, record.id);
      }
      return { shown, ids };
    },
    [hostWork.byHost, sessionState.sessions, sessionState.activity, open],
  );
  const historyRunning = useMemo(
    () => runningOn(historyHost),
    [runningOn, historyHost],
  );
  /** This PC's, where the Stopped group's sessions ran, whichever host History shows. */
  const localRunning = useMemo(
    () =>
      historyHost === LOCAL_HOST_KEY
        ? historyRunning.shown
        : runningOn(LOCAL_HOST_KEY).shown,
    [historyHost, historyRunning, runningOn],
  );

  const resumeHere = useCallback(
    (conversationId: string, agent: string | undefined) =>
      resumeConversation(LOCAL_HOST_KEY, conversationId, agent),
    [resumeConversation],
  );
  /** The sessions a stop took, at the top of History until each is back or the group is dismissed. */
  const {
    shown: stoppedShown,
    keep: keepStopped,
    resume: resumeStoppedGroup,
    dismiss: dismissStopped,
  } = useStoppedGroup({
    running: localRunning,
    resume: resumeHere,
    raiseUndo: agentToasts.raise,
    unread: restoreUnread,
    dismissUnread: dismissRestoreUnread,
    readAgain: retryRestore,
  });
  const resumeStopped = useCallback(
    async (sessions: readonly RestorableSession[]) => {
      const started = resumeOnce("stopped", () => resumeStoppedGroup(sessions));
      if (started === null) return;
      const refused = await started;
      if (refused === null) closeHistory(false);
      else setHistoryError(refused);
    },
    [resumeOnce, resumeStoppedGroup, closeHistory, setHistoryError],
  );

  /**
   * The restore offer's Not now: its sessions stay at the top of History
   * (Ctrl+H) until each is back. The host forgets an offer once it is
   * answered, so History keeps them in this window.
   */
  const notNow = useCallback(() => {
    // A read that failed answered nothing: the host still holds its offer,
    // and Try again, here or in History, asks for it.
    if (restoreOffer === null) return;
    keepStopped(restoreOffer.sessions, restoreOffer.lostAt ?? null);
    dismissRestore();
  }, [restoreOffer, dismissRestore, keepStopped]);

  /** A conversation read-only in a tab, at `at` when a matched line was chosen. */
  const openConversation = useCallback(
    (session: HistorySession, at: HistoryMatchLine | null) => {
      const find = history.query.trim();
      openPane({
        kind: "conversation",
        sessionId: session.sessionId,
        title: historyTitle(session),
        project: session.project,
        ...(session.agent === undefined ? {} : { agent: session.agent }),
        ...(session.backend === undefined ? {} : { backend: session.backend }),
        ...(historyHost === LOCAL_HOST_KEY ? {} : { host: historyHost }),
        ...(at === null ? {} : { at: at.uuid }),
        ...(find === "" ? {} : { find }),
      });
    },
    [openPane, history.query, historyHost],
  );

  /** A child's conversation, from its parent's tab, in a tab of its own on the parent's host. */
  const readChild = useCallback(
    (tab: ConversationRef, child: HistorySession) => {
      openPane({
        kind: "conversation",
        sessionId: child.sessionId,
        title: historyTitle(child),
        project: child.project,
        ...(child.agent === undefined ? {} : { agent: child.agent }),
        ...(child.backend === undefined ? {} : { backend: child.backend }),
        ...(tab.host === undefined ? {} : { host: tab.host }),
      });
    },
    [openPane],
  );

  /** The session running a conversation now on the host of `tab`, by its sessions' records, or undefined. */
  const conversationRecord = useCallback(
    (tab: ConversationRef, conversationId: string) => {
      const host = hostOf(tab);
      const work = host === LOCAL_HOST_KEY ? undefined : hostWork.byHost.get(host);
      const records =
        host === LOCAL_HOST_KEY ? sessionState.sessions : (work?.sessions ?? []);
      const activity =
        host === LOCAL_HOST_KEY ? sessionState.activity : work?.activity;
      const wanted = conversationId.toLowerCase();
      return records.find((record) => {
        if (record.status !== "running") return false;
        const conversation =
          activity?.get(record.id)?.claudeSessionId ?? record.claudeSessionId;
        return conversation?.toLowerCase() === wanted;
      })?.id;
    },
    [hostWork.byHost, sessionState.sessions, sessionState.activity],
  );
  const conversationRuns = useCallback(
    (tab: ConversationRef, conversationId: string) =>
      conversationRecord(tab, conversationId) !== undefined,
    [conversationRecord],
  );
  /** A conversation tab's Show: the session running its conversation, in its tab here or a new one. */
  const showConversation = useCallback(
    (tab: ConversationRef) => {
      const id = conversationRecord(tab, tab.sessionId);
      if (id === undefined) return;
      const host = hostOf(tab);
      if (host === LOCAL_HOST_KEY) openSession(id);
      else openRemoteSession(host, id);
    },
    [conversationRecord, openSession, openRemoteSession],
  );

  /** A conversation tab's Rename: named on its host, and the tab takes the name. Resolves to the sentence a refusal gave, or null. */
  const renameConversation = useCallback(
    (tab: ConversationRef, name: string | null): Promise<string | null> =>
      bridgeFor(hostOf(tab))
        .invoke("history:rename", { sessionId: tab.sessionId, name })
        .then(
          (updated) => {
            if (updated !== null) {
              commit((current) =>
                retitleTab(current, paneId(tab), historyTitle(updated)),
              );
            }
            return null;
          },
          (err: unknown) => readable(err),
        ),
    [commit],
  );

  /**
   * What a launcher was showing when Start was pressed: Ctrl+N's, or - with
   * `into` - the popover from a pane's `+`, whose session lands in that pane.
   * The grid is measured off the pane the session is going to, where that pane
   * exists; a new one beside is measured off the focused pane and refits when
   * it lands.
   */
  const startChosen = useCallback(
    async (choice: LaunchChoice, into?: number) => {
      const on = newSession.host;
      const target =
        into ??
        (choice.beside
          ? (besideOf(open, open.focused) ?? open.focused)
          : open.focused);
      const launched = await newSession.launch(
        {
          cwd: choice.project.path,
          projectPath: choice.project.path,
          name: choice.project.name,
          profileId: choice.profileId,
          permissionMode: choice.permissionMode,
          resume: choice.resume?.sessionId ?? null,
          ...(choice.agent == null ? {} : { agent: choice.agent }),
          ...(choice.backend == null ? {} : { backend: choice.backend }),
          ...(choice.chosen === undefined ? {} : { chosen: choice.chosen }),
        },
        bodyRefs.current.get(target) ?? null,
      );
      if (launched === null) return;
      if (on === LOCAL_HOST_KEY) sessionState.adopt(launched.session);
      else adoptThere(on, launched.session);
      placeSession(launched.session.id, choice.beside, into, on);
      if (into === undefined) firstTurn.launched(on, launched.session.id);
      if (into === undefined) newSession.hide();
      else setNewTab(null);
    },
    [newSession, sessionState, adoptThere, placeSession, open, firstTurn],
  );

  /*
   * A workspace created whole ends in a session in it, not on a page: creating
   * one is a step on the way to working there.
   */
  useEffect(() => {
    workspaceCreatedRef.current = (path: string, host: string) => {
      void newSession
        .launch(
          {
            cwd: path,
            projectPath: path,
            profileId: null,
            permissionMode: null,
            resume: null,
          },
          bodyRefs.current.get(open.focused) ?? null,
          host,
        )
        .then((launched) => {
          if (launched === null) return;
          if (host === LOCAL_HOST_KEY) sessionState.adopt(launched.session);
          else adoptThere(host, launched.session);
          placeSession(launched.session.id, false, undefined, host);
        });
    };
  }, [
    newSession,
    sessionState,
    adoptThere,
    placeSession,
    open.focused,
  ]);

  /** Whether step 5 of the walkthrough holds the main area. */
  const walkthroughShown = walkthroughInShell(settings?.walkthrough ?? null);
  /** No tab is open anywhere: the home screen, in place of the panes. */
  const empty = open.groups.length === 1 && open.groups[0]!.tabs.length === 0;
  /** The workspace a finished walkthrough leaves selected on the home screen. */
  const walkthroughHome = useWalkthroughHome(empty);
  // The workspace the walkthrough chose is brought into view in the tree as
  // the shell opens on it, as a click on its tab would.
  useWalkthroughReveal(
    settings?.walkthrough?.workspace ?? null,
    walkthroughShown,
    (path) => {
      revealCount.current += 1;
      setTreeReveal({ seq: revealCount.current, kind: "project", path });
    },
  );

  /** The sessions a lost tab's Restore asked for, ticked when the Restore sessions tab opens. */
  const [restoreChosen, setRestoreChosen] = useState<readonly number[] | null>(
    null,
  );

  /**
   * Reopens sessions a crash took and puts each back in the pane and place it
   * had, sized for that pane. Unasked is the `restoreWithoutAsking` path, which
   * also says afterwards that it happened. Only a pick from the offer comes
   * back without its agent (`withoutAgent`): nobody chose that for one restored
   * unasked, so the host refuses it, naming its agent's problem.
   */
  const resumeLost = useCallback(
    async (chosen: readonly RestorePick[], unasked = false) => {
      if (restoreOffer === null) return;
      const { layout } = restoreOffer;
      // Sized for the pane at the saved one's place in reading order, when
      // there is one there now; the panes are rearranged around them after.
      const paneOf = (id: number): number =>
        savedGroups(layout).findIndex((group) =>
          group.panes.some((pane) => pane.kind === "session" && pane.id === id),
        );
      const picks = chosen.map(({ id, withoutAgent, withoutProfile }) => {
        const there = open.groups[paneOf(id)];
        const body =
          (there === undefined ? undefined : bodyRefs.current.get(there.id)) ??
          bodyRefs.current.get(open.focused);
        return {
          id,
          ...estimateGrid(body ?? null),
          ...(withoutAgent === true ? { withoutAgent } : {}),
          ...(withoutProfile === true ? { withoutProfile } : {}),
        };
      });
      const result = await restoreLost(picks, {
        unasked,
      });
      if (result === null) return;
      for (const { launched } of result.restored)
        sessionState.adopt(launched.session);
      // One whose conversation already ran is shown where it would have
      // reopened, and is back as a reopened one is.
      for (const { session } of result.running ?? [])
        sessionState.adopt(session);
      const pairs = restoredPairs(result);
      // Those left behind stay at the top of History until each is back.
      const left = restoreOffer.sessions.filter(
        (session) => !pairs.has(session.id),
      );
      keepStopped(left, restoreOffer.lostAt ?? null);
      setRestoreChosen(null);
      commit((current) => {
        // A session lost with its host while its tab was open comes back in
        // that tab; one lost with the desktop goes back where the saved layout had
        // it; one neither names still opens here: it was asked for.
        const inPlace = replaceSessionTabs(closeTab(current, "restore"), pairs);
        const elsewhere = new Map(
          [...pairs].filter(
            ([from]) => findTab(current, `session:${String(from)}`) === null,
          ),
        );
        let placed = placeRestored(inPlace, layout, elsewhere);
        for (const id of pairs.values()) {
          if (findTab(placed, `session:${String(id)}`) === null)
            placed = openTab(placed, { kind: "session", id });
        }
        return placed;
      });
    },
    [restoreOffer, restoreLost, sessionState, commit, open, keepStopped],
  );

  /*
   * The offer, acted on once settings say how: a tab in front of the focused
   * pane, or - with `restoreWithoutAsking` - every session reopened straight
   * away and the offer never drawn. Those that cannot come back are asked for
   * too, so main says why in the same answer.
   */
  const restoreUnasked =
    settings === null ? null : settings.restoreWithoutAsking;
  const actedOn = useRef<RestoreOffer | null>(null);

  /**
   * A lost tab's Restore: the Restore sessions tab, with only that session
   * ticked, through the one restore path there is.
   */
  const restoreSession = useCallback(
    (id: number) => {
      setRestoreChosen([id]);
      commit((current) => openTab(current, { kind: "restore" }));
    },
    [commit],
  );
  useEffect(() => {
    if (
      restoreOffer === null ||
      restoreUnasked === null ||
      actedOn.current === restoreOffer
    )
      return;
    actedOn.current = restoreOffer;
    if (restoreUnasked)
      void resumeLost(
        restoreOffer.sessions.map((session) => ({ id: session.id })),
        true,
      );
    else commit((current) => openTab(current, { kind: "restore" }));
  }, [restoreOffer, restoreUnasked, resumeLost, commit]);
  /*
   * A read of the offer that failed opens the same tab, saying so, whatever
   * `restoreWithoutAsking` says: nothing can be reopened unasked from an
   * offer nobody could read. Once per failure: a Try again that fails again
   * leaves the tab where it is, or closed if it was set aside.
   */
  const openRestoreTab = useCallback(
    () => commit((current) => openTab(current, { kind: "restore" })),
    [commit],
  );
  useOpenOnFailedRead(restoreUnread, settingsLoaded, openRestoreTab);

  const blankProfile = useCallback(
    (root: string, name: string): ProfileDraft => ({
      name,
      root,
      overlays: [],
      access: [],
      models: {},
      efforts: {},
      permissionMode: null,
      agent: null,
      mcp: [],
      openingPrompt: null,
      pinnedOrder: null,
    }),
    [],
  );

  const saveAsProfileOn = useCallback(
    (host: string, project: Project) => {
      setProfileRequest((last) => ({
        host,
        // Seeded as this PC's page seeds it: the project as the root, itself composed.
        draft: {
          ...blankProfile(project.path, project.name),
          overlays: [project.path],
          access: [project.path],
        },
        nonce: (last?.nonce ?? 0) + 1,
      }));
      setSidebarHidden(false);
      setSidebarView("profiles");
    },
    [blankProfile],
  );

  /**
   * What the profile editor's agent and MCP pickers offer: `config:effective`,
   * asked about the composition being *typed* rather than a saved one, of the
   * backend it is for.
   */
  const predictProfile = useCallback(
    async (
      root: string,
      overlays: string[],
      backend: string,
    ): Promise<ProfilePrediction> => {
      const view = await desktop.invoke("config:effective", {
        cwd: root,
        overlays,
        backend,
      });
      return { agents: view.agents, mcpServers: view.mcpServers };
    },
    [],
  );

  const saveProfile = useCallback(
    async (draft: ProfileDraft) => {
      setSaving(true);
      try {
        const id = editing !== null && "id" in editing ? editing.id : null;
        const { profile, problems } = await profileState.save(draft, id);
        setSaveProblems(problems);
        if (profile === null) return;
        setEditing(null);
        // A new profile is made to be used: it ends in a session, not on the
        // list it was added to. An edit is only an edit.
        if (id === null) void launchProfile(profile);
      } finally {
        setSaving(false);
      }
    },
    [editing, profileState, launchProfile],
  );

  // Asks first, in the window's own dialog (`profileDialog` below).
  const deleteProfile = profileState.askRemove;
  const profileDialog = profileState.deleting !== null && (
    <DeleteProfileDialog
      name={profileState.deleting.name}
      onConfirm={() => void profileState.confirmRemove()}
      onCancel={profileState.cancelRemove}
    />
  );

  // ---------------------------------------------------------------------------
  // Closing and moving
  // ---------------------------------------------------------------------------

  /**
   * A session's tab. The process gets a say: main confirms before ending a live
   * session, and the tab stays if the answer is no.
   */
  const closeSession = useCallback(
    (id: number) => {
      void sessionState.close(id).then((closed) => {
        if (closed)
          commit((current) => closeTab(current, `session:${String(id)}`));
      });
    },
    [sessionState, commit],
  );

  /**
   * Close tab, keep running: the tab goes and the session runs on, listed in the sessions pane as not open here. Nothing
   * is asked, because nothing ends.
   */
  /** Ends and forgets a session on a host on another computer; false where the answer was no. */
  const endRemoteSession = useCallback(
    async (host: string, id: number): Promise<boolean> => {
      const { closed } = await bridgeFor(host).invoke("session:close", { id });
      if (!closed) return false;
      disposeTerminal(id, host);
      forgetThere(host, id);
      return true;
    },
    [forgetThere],
  );

  /**
   * A session's tab on a host on another computer. That host asks first,
   * naming itself, through the window's confirmation; the tab stays if the
   * answer is no.
   */
  const closeRemoteSession = useCallback(
    (host: string, id: number) => {
      void endRemoteSession(host, id).then((closed) => {
        if (closed)
          commit((current) => closeTab(current, paneId(sessionRef(id, host))));
      });
    },
    [endRemoteSession, commit],
  );

  /** The version picked in each open artifact that does not show its newest, by tab. */
  const [pickedVersions, setPickedVersions] = useState<
    ReadonlyMap<string, number>
  >(new Map());
  const pickVersion = useCallback(
    (tab: string, version: number | null) =>
      setPickedVersions((current) => {
        const next = new Map(current);
        if (version === null) next.delete(tab);
        else next.set(tab, version);
        return next;
      }),
    [],
  );
  const artifactOf = (ref: ArtifactRef): KeptArtifact | undefined =>
    artifacts.get(hostOf(ref))?.find((each) => each.id === ref.artifact);
  /** Why a host cannot be read now, as a page says it, or null. */
  const awayFrom = (host: string): string | null => {
    const away = hostAway(host);
    return away === null ? null : `${away.hostName} is not connected.`;
  };
  const artifactsUnknownOn = [LOCAL_HOST_KEY, ...listedHostIds]
    .filter((host) => !artifacts.has(host) && hostAway(host) !== null)
    .map(hostName);

  /** What a session resumed from its bar came back without. */
  const [resumeWarning, setResumeWarning] = useState<string | null>(null);
  /**
   * Resume in the bar of a session that ended: its conversation goes on in a
   * new session in the same tab, sized for its pane, and the ended one is
   * closed. The sentence a refusal gave, or null; null itself while another
   * resume is in flight.
   */
  const resumeEnded = useCallback(
    (host: string, ended: SessionRecord, conversation: EndedConversation) => {
      const tab = paneId(sessionRef(ended.id, host));
      const pane = open.groups.find((group) =>
        group.tabs.some((ref) => paneId(ref) === tab),
      );
      return resumeOnce(tab, () =>
        resumeConversation(host, conversation.id, conversation.agent, {
          ended: ended.id,
          warn: (warnings) => setResumeWarning(warnings.join(" ")),
          grid: () =>
            estimateGrid(bodyRefs.current.get(pane?.id ?? open.focused) ?? null),
          adopt: (_, record) => {
            const local = host === LOCAL_HOST_KEY;
            goOnInPlace(host, ended.id, record, {
              adopt: (resumed) =>
                local
                  ? sessionState.adopt(resumed)
                  : adoptThere(host, resumed),
              commit,
              close: (id) =>
                local ? sessionState.close(id) : endRemoteSession(host, id),
            });
          },
        }),
      );
    },
    [
      open,
      resumeOnce,
      resumeConversation,
      sessionState,
      adoptThere,
      commit,
      endRemoteSession,
    ],
  );
  /** What an ended session's pane is given for its Resume: nothing where there is no conversation to resume. */
  const resumeOf = (host: string, session: SessionRecord) => {
    const conversation = endedConversation(session);
    if (conversation === null) return {};
    return { onResume: () => resumeEnded(host, session, conversation) };
  };

  const keepRunning = useCallback(
    (id: number, host: string = LOCAL_HOST_KEY) =>
      closeKeepingRunning(
        id,
        host,
        {
          release: hostSessionTabs.release,
          disposeTerminal,
          commit,
        },
        // A child its parent's tab shows next stays on its stream.
        returnsToFamily(
          open,
          family?.sessions.get(host) ?? [],
          id,
          host,
          family,
        ),
      ),
    [commit, open, family],
  );
  /** The session a tab id names, on whichever host, or null for any other tab. */
  const sessionTabRef = useCallback(
    (tab: string): { id: number; host: string } | null => {
      const at = findTab(open, tab);
      const ref =
        at === null ? undefined : groupById(open, at.group)?.tabs[at.index];
      return ref?.kind === "session" ? { id: ref.id, host: hostOf(ref) } : null;
    },
    [open],
  );
  /** The session a tab ref names, as this window has it. */
  const sessionOfRef = useCallback(
    (ref: { id: number; host: string }): SessionRecord | undefined =>
      ref.host === LOCAL_HOST_KEY
        ? sessionsById.get(ref.id)
        : remoteSessionOf(ref.host, ref.id),
    [sessionsById, remoteSessionOf],
  );
  /** The terminal tab a tab id names, while its shell runs. */
  const runningTerminalTab = useCallback(
    (tab: string): TerminalRef | null =>
      terminalTabs(open).find(
        (ref) =>
          paneId(ref) === tab &&
          shellRuns(terminalShellKey(ref.id), hostOf(ref)),
      ) ?? null,
    [open],
  );
  /** Whether the terminal a tab shows is not this device's own: closing the tab leaves it running. */
  const isElsewhere = useCallback(
    (ref: TerminalRef): boolean =>
      !openedHere(
        terminalOfTab(ref, plainTerminals),
        plainTerminals.get(hostOf(ref))?.device ?? null,
        openedByWindow(terminalShellKey(ref.id), hostOf(ref)),
      ),
    [plainTerminals],
  );
  /** Closes a terminal's tab, ending its shell or leaving it running on its host. */
  const closeTerminal = useCallback(
    (ref: TerminalRef, keepRunning: boolean) => {
      void disposeShell(terminalShellKey(ref.id), hostOf(ref), keepRunning);
      commit((current) => closeTab(current, paneId(ref)));
    },
    [commit],
  );
  /** Why the last choice in a tab's menu, or a peek's link, was not done. */
  const [menuError, setMenuError] = useState<string | null>(null);
  /** What each connected host shares of its sessions' servers. */
  const shares = useShares(
    useMemo(() => [LOCAL_HOST_KEY, ...connectedHostIds], [connectedHostIds]),
  );
  /** The servers of a session and of those under it, with their links. */
  const serversUnder = useCallback(
    (host: string, id: number) =>
      serversOf(
        shares.get(host),
        host === LOCAL_HOST_KEY
          ? sessions
          : (hostWork.byHost.get(host)?.sessions ?? []),
        id,
      ),
    [shares, sessions, hostWork.byHost],
  );
  /** Has a host share a session's server, on the tailnet or by a public link, or stop. */
  const askToShare = useCallback(
    (
      host: string,
      { session, port }: ServerShare,
      share: boolean,
      isPublic: boolean,
    ) => {
      setMenuError(null);
      void bridgeFor(host)
        .invoke("shares:ask", { session, port, share, public: isPublic })
        .catch((error: unknown) => setMenuError(readable(error)));
    },
    [],
  );
  const tabMenuFor = useCallback(
    (tab: string): MenuEntry[] => {
      const terminal = runningTerminalTab(tab);
      if (terminal !== null)
        return terminalTabMenu(isElsewhere(terminal));
      const ref = sessionTabRef(tab);
      return ref === null
        ? []
        : sessionTabMenu(sessionOfRef(ref), serversUnder(ref.host, ref.id));
    },
    [sessionTabRef, sessionOfRef, runningTerminalTab, isElsewhere, serversUnder],
  );
  const setSessionNotify = sessionState.setNotify;
  const onTabMenu = useCallback(
    (tab: string, item: string) => {
      const terminal = runningTerminalTab(tab);
      if (terminal !== null) {
        if (item === KEEP_RUNNING || item === END_TERMINAL)
          closeTerminal(terminal, item === KEEP_RUNNING);
        return;
      }
      const ref = sessionTabRef(tab);
      if (ref === null) return;
      if (item === KEEP_RUNNING) {
        keepRunning(ref.id, ref.host);
        return;
      }
      const chosen = serverChoice(item);
      if (chosen !== null) {
        const server = serversUnder(ref.host, ref.id).find(
          ({ session, port }) =>
            session === chosen.session && port === chosen.port,
        );
        if (server === undefined) return;
        const { address } = chosen.isPublic
          ? (server.public ?? { address: null })
          : server;
        if (chosen.act === "share" || chosen.act === "stop")
          askToShare(
            ref.host,
            server,
            chosen.act === "share",
            chosen.isPublic,
          );
        else if (chosen.act === "allow") {
          const page = server.public?.allowAt ?? null;
          if (page !== null) openLink(page);
        } else if (address !== null && chosen.act === "open") openLink(address);
        else if (address !== null) void copyCommand(address);
        return;
      }
      const level = notifyChoice(sessionOfRef(ref), item);
      if (level === undefined) return;
      setMenuError(null);
      const kept =
        ref.host === LOCAL_HOST_KEY
          ? setSessionNotify(ref.id, level)
          : bridgeFor(ref.host)
              .invoke("session:setNotify", { session: ref.id, level })
              .then((record) => adoptThere(ref.host, record));
      kept.catch((error: unknown) => setMenuError(readable(error)));
    },
    [
      keepRunning,
      runningTerminalTab,
      closeTerminal,
      sessionTabRef,
      sessionOfRef,
      setSessionNotify,
      adoptThere,
      serversUnder,
      askToShare,
      openLink,
    ],
  );

  const closeAny = useCallback(
    (id: string) => {
      const at = findTab(open, id);
      const ref =
        at === null ? undefined : groupById(open, at.group)?.tabs[at.index];
      if (ref === undefined) return;
      if (ref.kind === "session") {
        if (hostOf(ref) === LOCAL_HOST_KEY) closeSession(ref.id);
        else closeRemoteSession(hostOf(ref), ref.id);
        return;
      }
      // The shell dies with its tab, not with a render: hiding the page keeps
      // it, closing the project ends it.
      if (ref.kind === "project") void disposeShell(ref.path, hostOf(ref));
      if (ref.kind === "terminal") {
        // What another device opened is that device's: it runs on.
        closeTerminal(ref, isElsewhere(ref));
        return;
      }
      // Hiding the pane keeps the pages; closing the tab destroys them all.
      if (ref.kind === "browser") browsers.closeAll();
      // Closing the offer is "not now", the same as its button.
      if (ref.kind === "restore") notNow();
      if (ref.kind === "agent" || ref.kind === "agent-draft") {
        forgetAgentDraft(id);
        setBadAgentTabs((current) => {
          if (!current.has(id)) return current;
          const next = new Set(current);
          next.delete(id);
          return next;
        });
        setDocDirty((current) => {
          if (!current.has(id)) return current;
          const next = new Set(current);
          next.delete(id);
          return next;
        });
      }
      commit((current) => closeTab(current, id));
    },
    [
      open,
      closeSession,
      closeRemoteSession,
      browsers,
      commit,
      notNow,
      closeTerminal,
      isElsewhere,
    ],
  );

  const splitFocused = useCallback(() => {
    commit(sendBeside);
    setMaximized(null);
  }, [commit]);

  /**
   * A tab dropped on a pane: in its middle, it joins that pane at the end of
   * the strip; at a side, it opens a new pane there. A new pane would be
   * hidden behind a maximized one, so the window is given back first.
   */
  const dropTab = useCallback(
    (tab: string, group: number, zone: PaneDropZone) => {
      if (zone === "center") {
        commit((current) =>
          moveTab(
            current,
            tab,
            group,
            groupById(current, group)?.tabs.length ?? 0,
          ),
        );
        return;
      }
      commit((current) => splitWith(current, tab, group, zone));
      setMaximized(null);
    },
    [commit],
  );

  /**
   * Which zones of a pane would do anything with the tab being dragged: not
   * its own pane's middle, which is where it already is, and not a side of a
   * pane whose only tab it is, which would put a new pane where that one
   * stood. `splitWith` refuses the second anyway; saying so here is what keeps
   * a preview from promising it.
   */
  const dropAllows = useCallback(
    (group: PaneGroupState, zone: PaneDropZone): boolean => {
      if (draggingTab === null) return false;
      const own = group.tabs.some((ref) => paneId(ref) === draggingTab);
      if (zone === "center") return !own;
      return !own || group.tabs.length > 1;
    },
    [draggingTab],
  );

  /** A tab drag starting or ending in any strip. */
  const { setSuppressed: suppressBrowsers } = browsers;
  const onTabDragging = useCallback(
    (tab: string | null) => {
      setDraggingTab(tab);
      // A native view paints over the drop marks, the zones' preview and the
      // dragged tab's ghost, so it stands down for the length of the gesture.
      suppressBrowsers("tab-drag", tab !== null);
    },
    [suppressBrowsers],
  );

  /**
   * A pane divider held or let go. A native view takes the mouse at the OS
   * level, before any pointer capture in this window, so a divider dragged
   * toward a page stopped where the pointer reached it. The views stand down
   * for the gesture and the pointer stays with the window.
   */
  const onPaneResizing = useCallback(
    (resizing: boolean) => suppressBrowsers("pane-resize", resizing),
    [suppressBrowsers],
  );

  // ---------------------------------------------------------------------------
  // The keyboard
  // ---------------------------------------------------------------------------

  /**
   * What a browser key does, from wherever it was pressed: here with the caret
   * in the Browser tab's chrome, or in a page, where main reads it and sends
   * `browser:command`. One place, so the two cannot differ. `id` is the page
   * the key was meant for - the one in front, or the page it was pressed in.
   */
  const runBrowserCommand = useCallback(
    (id: number | null, command: BrowserCommand) => {
      if (command === "new-page") {
        openBrowser({ project: null, focusAddress: true });
        return;
      }
      if (command === "reopen-page") {
        void browsers.reopen().then((state) => {
          if (state !== null)
            commit((current) => openTab(current, BROWSER_TAB));
        });
        return;
      }
      const page = id === null ? undefined : browserViews.get(id);
      if (page === undefined) return;
      if (page.id !== frontPage) browsers.activate(page.id);
      switch (command) {
        case "close-page":
          browsers.close(page.id);
          return;
        case "find":
        case "address":
          setBrowserFocus({ page: page.id, what: command });
          return;
        case "reload":
        case "hard-reload":
          browsers.reload(page.id, command === "hard-reload");
          return;
        case "stop":
          browsers.stop(page.id);
          return;
        case "back":
          browsers.back(page.id);
          return;
        case "forward":
          browsers.forward(page.id);
          return;
        case "zoom-in":
          browsers.zoom(
            page.id,
            Math.min(BROWSER_ZOOM.max, page.zoomLevel + BROWSER_ZOOM.step),
          );
          return;
        case "zoom-out":
          browsers.zoom(
            page.id,
            Math.max(BROWSER_ZOOM.min, page.zoomLevel - BROWSER_ZOOM.step),
          );
          return;
        case "zoom-reset":
          browsers.zoom(page.id, 0);
          return;
        case "devtools":
          browsers.devtools(page.id);
          return;
        case "console":
          toggleConsole(page.id);
      }
    },
    [openBrowser, browsers, browserViews, frontPage, commit, toggleConsole],
  );
  useEffect(
    () =>
      desktop.on("browser:command", ({ id, command }) =>
        runBrowserCommand(id, command),
      ),
    [runBrowserCommand],
  );

  /**
   * The browser's keys with the caret in the desktop's own chrome, only while the
   * Browser tab is in front of the focused pane (`shared/browserKeys.ts` has
   * the list). In capture so a focused terminal does not eat them - but gated,
   * because Ctrl+L is *clear the screen* in every shell the desktop hosts and
   * stealing it from a session would be a worse bug than not having the
   * shortcut. A menu or a dialog open has the keys to itself.
   */
  const browserInFront = front?.kind === "browser";
  useEffect(() => {
    if (!browserInFront) return undefined;
    const onKeyDown = (event: KeyboardEvent): void => {
      const command = browserKeyCommand(
        {
          key: event.key,
          code: event.code,
          control: event.ctrlKey,
          shift: event.shiftKey,
          alt: event.altKey,
          meta: event.metaKey,
        },
        hostOs(),
      );
      if (command === null || overlayOpen()) return;
      // Escape here is the focused field's: the address bar's, the find field's.
      if (COMMANDS_FOR_THE_PAGE_ONLY.has(command)) return;
      if (document.activeElement?.closest(".xterm")) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat && !COMMANDS_THAT_REPEAT.has(command)) return;
      runBrowserCommand(frontPage, command);
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [browserInFront, frontPage, runBrowserCommand]);

  useBrowserPointerCommands(browserShown, frontPage, runBrowserCommand);

  /**
   * Ctrl+W and Ctrl+F4 close the page in front of a plugin's strip, as they
   * close the Browser tab's - while that plugin's tab is in front of the
   * focused pane, with the caret in the desktop's chrome or in the page, which
   * forwards a key it did not take. Gated as the browser's keys are, and never
   * taken from a terminal.
   */
  const frontPages: PluginPagesRef | null =
    front?.kind === "plugin-pages" ? front : null;
  const frontPagesPlugin = frontPages?.plugin ?? null;
  const frontStripPage =
    frontPages === null ? null : frontPluginPage(frontPages);
  const frontStripPageId =
    frontPagesPlugin === null || frontStripPage === null
      ? null
      : pluginPageId(frontPagesPlugin, frontStripPage);
  useEffect(() => {
    if (frontPagesPlugin === null || frontStripPageId === null)
      return undefined;
    const onKeyDown = (event: KeyboardEvent): void => {
      if (!hasPrimaryModifier(event) || event.shiftKey || event.altKey) return;
      // Ctrl+F4 is Windows' second close chord; a Mac has only Cmd+W.
      if (event.key.toLowerCase() !== "w" && (event.key !== "F4" || isMac()))
        return;
      if (overlayOpen() || document.activeElement?.closest(".xterm")) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;
      commit((current) =>
        closePluginPage(current, frontPagesPlugin, frontStripPageId),
      );
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [frontPagesPlugin, frontStripPageId, commit]);

  /** The folder the focused pane is about, for the launcher to open on. */
  const frontFolder = useMemo(() => {
    const group = groupById(open, open.focused);
    return folderOf(
      group === undefined ? null : activeRef(group),
      sessionsById,
      remoteSessionOf,
    );
  }, [open, sessionsById, remoteSessionOf]);
  /** The host of the tab in front, while the window is connected to it; this PC otherwise. */
  const frontHost = useMemo(() => {
    const group = groupById(open, open.focused);
    const ref = group === undefined ? null : activeRef(group);
    const host = ref === null ? LOCAL_HOST_KEY : hostOf(ref);
    return host !== LOCAL_HOST_KEY && connectedHostIds.includes(host)
      ? host
      : LOCAL_HOST_KEY;
  }, [open, connectedHostIds]);
  const { show: showLauncher } = newSession;
  const openLauncher = useCallback(
    () =>
      showLauncher(
        frontHost === LOCAL_HOST_KEY ? frontFolder : null,
        frontHost,
      ),
    [showLauncher, frontFolder, frontHost],
  );

  /**
   * Ask for changes on an artifact: the session that made it gets the text as
   * its next turn, resumed first where it has ended; where Floti has no such
   * conversation any more, the launcher starts one. Resolves to why it was
   * not sent, or null. `leave` closes the box the text was written in.
   */
  const askForChanges = async (
    host: string,
    route: AskRoute,
    text: string,
    leave: () => void,
  ): Promise<string | null> => {
    const bridge = bridgeFor(host);
    if (route.kind === "live") return giveTurn(bridge, route.session, text);
    if (route.kind === "ended") {
      const record =
        host === LOCAL_HOST_KEY
          ? sessionsById.get(route.session)
          : remoteSessionOf(host, route.session);
      let conversation =
        record === undefined ? null : endedConversation(record);
      if (conversation === null) {
        try {
          const found = await conversationOf(bridge, route.session);
          if (found !== null)
            conversation = { id: found.sessionId, agent: found.agent };
        } catch (error) {
          return readable(error);
        }
      }
      if (conversation !== null) {
        const { id, agent } = conversation;
        let back: number | null = null;
        const resumed = resumeOnce(`artifact:${id}`, () =>
          resumeConversation(host, id, agent, {
            ...(record === undefined ? {} : { ended: record.id }),
            warn: (warnings) => setResumeWarning(warnings.join(" ")),
            grid: historyGrid,
            adopt: (_, started) => {
              back = started.id;
              if (host === LOCAL_HOST_KEY) sessionState.adopt(started);
              else adoptThere(host, started);
              placeSession(started.id, true, undefined, host);
            },
          }),
        );
        if (resumed === null) return "Another session is being resumed.";
        const why = await resumed;
        if (why !== null || back === null) return why;
        return giveTurn(bridge, back, text);
      }
    }
    leave();
    const sent = firstTurn.hold(host, text);
    newSession.show(host === frontHost ? frontFolder : null, host);
    const why = await sent;
    // The box is closed by now, so the window says it. Closing the launcher is the user's own doing.
    if (why !== null && why !== NOT_SENT) setMenuError(why);
    return why;
  };

  /**
   * A pane's `+`: opens what it offers, hanging from it, or closes it when it
   * is already open. What it opens reads the session index afresh, as Ctrl+N
   * does.
   */
  const { prepare: prepareLauncher, dismissError: dismissLaunchError } =
    newSession;
  const toggleNewTab = useCallback(
    (group: number, anchor: HTMLElement) => {
      if (newTab?.group === group) {
        setNewTab(null);
        return;
      }
      const pane = groupById(open, group);
      const front = pane === undefined ? null : activeRef(pane);
      // The host of what the pane shows, as Ctrl+N takes the front tab's.
      const on =
        front !== null && connectedHostIds.includes(hostOf(front))
          ? hostOf(front)
          : LOCAL_HOST_KEY;
      prepareLauncher(on);
      setNewTab({
        group,
        anchor,
        folder: folderOf(front, sessionsById, remoteSessionOf),
        host: on,
      });
    },
    [
      newTab,
      open,
      sessionsById,
      remoteSessionOf,
      connectedHostIds,
      prepareLauncher,
    ],
  );
  const closeNewTab = useCallback(() => {
    setNewTab(null);
    dismissLaunchError();
  }, [dismissLaunchError]);

  // ---------------------------------------------------------------------------
  // Files
  // ---------------------------------------------------------------------------

  /** The file tabs on screen: the ones read, re-read and watched. */
  const shownFiles = useMemo(
    () =>
      visible.flatMap((ref) =>
        ref.kind !== "file"
          ? []
          : hostOf(ref) === LOCAL_HOST_KEY
            ? [{ root: ref.root, path: ref.path }]
            : [{ root: ref.root, path: ref.path, host: hostOf(ref) }],
      ),
    [visible],
  );
  /** The host of the tab in front, connected or not: the Files view follows its folder only on the host it shows. */
  const frontRefHost = useMemo(() => {
    const group = groupById(open, open.focused);
    const ref = group === undefined ? null : activeRef(group);
    return ref === null ? LOCAL_HOST_KEY : hostOf(ref);
  }, [open]);
  /** This PC's empty states' New session: this PC's launcher, whatever host is in front. */
  const openLocalLauncher = useCallback(() => {
    const { folder, host } = launchTarget(LOCAL_HOST_KEY, {
      host: frontRefHost,
      folder: frontFolder,
    });
    showLauncher(folder, host);
  }, [showLauncher, frontRefHost, frontFolder]);
  const files = useFiles({
    host: filesHost,
    active: sidebarShown && sidebarView === "files",
    follow: frontRefHost === filesHost ? frontFolder : null,
    shown: shownFiles,
    revision: discovery,
  });
  const {
    noteOpened,
    loadListing,
    setRoot: setFilesRoot,
    reveal: revealInFiles,
  } = files;
  // A project's Files asked for while Files showed another host: pointed in
  // the render that switches it to the project's host, after the switch has
  // cleared what the other host's showed (adjusted while rendering, so the
  // root is never painted against the wrong host).
  if (pendingScope !== null && filesHost === pendingScope.host) {
    setPendingScope(null);
    if (pendingScope.reveal === undefined) setFilesRoot(pendingScope.path);
    else revealInFiles(pendingScope.path, pendingScope.reveal, true);
  }

  /** Whether long lines wrap in a file - a setting, so it holds for the next file and the next start. */
  const filesWrap = settings?.filesWrap ?? DEFAULT_SETTINGS.filesWrap;
  const setFilesWrap = useCallback(
    (wrap: boolean) => writeSettings({ filesWrap: wrap }),
    [writeSettings],
  );

  /** The project page's Files link: the sidebar's Files view, on that project, on the project's host. */
  const openFilesAt = useCallback(
    (project: Project, host: string = LOCAL_HOST_KEY) => {
      if (filesHost !== host) {
        showHostOn("files", host);
        setPendingScope({ path: project.path, host });
      } else setFilesRoot(project.path);
      setSidebarView("files");
      setSidebarHidden(false);
    },
    [filesHost, showHostOn, setFilesRoot],
  );

  /**
   * A tab clicked points an open sidebar at the view it carries on from
   * (`sidebarFor`) - its file revealed in the tree, its session or project
   * scrolled to - as though its rail item had been pressed and its row found.
   * A put-away sidebar stays put away: only the rail, the sidebar's own
   * controls and a request for one of its views open it.
   *
   * A click on a tab, and only that: focus moving between two panes leaves the
   * sidebar alone, or a session beside a file would flip it on every click
   * across. A maximized pane keeps the window; the view still switches, for
   * when the window is given back.
   */
  const { reveal: revealFile } = files;
  const bringSidebarFor = useCallback(
    (ref: PaneRef) => {
      const view = sidebarOnTabClick(ref, sidebarHidden);
      if (view === null) return;
      setSidebarView(view);
      revealCount.current += 1;
      const seq = revealCount.current;
      if (ref.kind === "file") {
        // Revealed on the host the Files view shows; a file of another host
        // switches the view to it, which then follows the file's folder.
        if (hostOf(ref) === filesHost) {
          revealFile(ref.root, ref.path);
          setFilesRevealSeq(seq);
        } else showHostOn("files", hostOf(ref));
      } else if (ref.kind === "session")
        setTreeReveal({ seq, kind: "session", id: paneId(ref) });
      else if (ref.kind === "project")
        setTreeReveal({ seq, kind: "project", path: ref.path });
      else if (ref.kind === "agent" || ref.kind === "agent-draft")
        showHostOn("agents", hostOf(ref));
    },
    [sidebarHidden, revealFile, filesHost, showHostOn],
  );

  /**
   * The folder a note is saved, snapshotted and wikilinked as part of: the
   * deepest one the desktop knows that holds it. A README under a workspace's
   * `repos/app` belongs to `app` - the workspace's own write guard refuses
   * `repos/` outright, for exactly that reason.
   */
  const scopeOf = useCallback(
    (ref: FileRef): string => {
      // The folders the desktop knows are the Files view's host's.
      if (hostOf(ref) !== files.host) return ref.root;
      const lower = ref.path.toLowerCase();
      let best = ref.root;
      for (const scope of files.roots) {
        const root = scope.path.replace(/[\\/]+$/, "");
        if (
          root.length > best.length &&
          (lower.startsWith(`${root.toLowerCase()}\\`) ||
            lower.startsWith(`${root.toLowerCase()}/`))
        ) {
          best = scope.path;
        }
      }
      return best;
    },
    [files.roots, files.host],
  );

  const setDocMode = (ref: FileRef, mode: DocumentMode): void => {
    setDocModes((current) =>
      new Map(current).set(fileKey(ref.path, hostOf(ref)), mode),
    );
    // Editing a preview tab keeps it, as every editor does: the next single
    // click must not replace a tab with a draft in it.
    if (mode === "edit") keepTab(paneId(ref));
  };
  const markAgentBad = useCallback((key: string, bad: boolean) => {
    setBadAgentTabs((current) => {
      if (current.has(key) === bad) return current;
      const next = new Set(current);
      if (bad) next.add(key);
      else next.delete(key);
      return next;
    });
  }, []);
  const markDocDirty = useCallback((key: string, dirty: boolean) => {
    setDocDirty((current) => {
      if (current.has(key) === dirty) return current;
      const next = new Set(current);
      if (dirty) next.add(key);
      else next.delete(key);
      return next;
    });
  }, []);

  /**
   * A file, opened to be read beside the session changing it (`openFile`): a
   * single click previews it, a double click or Ctrl+P keeps it.
   *
   * The preview that comes back is worked out here, from the layout on screen,
   * rather than inside the update - an updater has to be pure, and React runs
   * it twice in development to check.
   */
  const filesShownHost = files.host;
  const openFileAt = useCallback(
    (
      root: string,
      path: string,
      keep: boolean,
      at?: QuickOpenAt,
      host: string = filesShownHost,
    ) => {
      // A file of another host's carries it, so its tab reads and writes there.
      const ref: FileRef =
        host === LOCAL_HOST_KEY
          ? { kind: "file", root, path }
          : { kind: "file", root, path, host };
      // A text match opens on its line; anything else opens where the file starts.
      setFileReveals((current) => {
        const key = fileKey(path, host);
        if (at === undefined && !current.has(key)) return current;
        const next = new Map(current);
        if (at === undefined) next.delete(key);
        else next.set(key, { ...at });
        return next;
      });
      const id = paneId(ref);
      const still =
        preview !== null && findTab(open, preview) !== null ? preview : null;
      const placed = openFile(open, ref, still, keep);
      const landed = findTab(placed.layout, id);
      commit((current) => openFile(current, ref, still, keep).layout);
      setPreview(placed.preview);
      // A file sent to the pane a maximized one is hiding gives the window back.
      setMaximized((current) =>
        current === null || current === landed?.group ? current : null,
      );
      if (host === filesShownHost) noteOpened(root, relativeTo(root, path));
    },
    [filesShownHost, open, preview, commit, noteOpened],
  );

  /**
   * What a session's agent reads and changes here with `desktop_settings`
   * and `desktop_set` (`desktopSettings.ts`): the settings through the same
   * save the Settings page makes - a host's own keys on that host, over the
   * window's connection to it, the rest on this device - and plugins'
   * switches through each host's own, with the toast every change raises.
   */
  const { saveSettings } = launcher;
  const raiseAgentToast = agentToasts.raise;
  const settingsTools = useMemo((): DesktopToolHandlers => {
    const hostKept = (key: string): boolean =>
      (HOST_WORKSPACE_KEYS as readonly string[]).includes(key);
    const window: DesktopSettingsWindow = {
      hosts: () => launcherHosts.map(({ id, name }) => ({ id, name })),
      settingsOn: (host) => bridgeFor(host).invoke("settings:read"),
      pluginsOn: (host) => bridgeFor(host).invoke("plugins:list"),
      save: async (host, patch) => {
        if (host === LOCAL_HOST_KEY) {
          await saveSettings(patch);
          return;
        }
        const entries = Object.entries(patch);
        const own = Object.fromEntries(entries.filter(([key]) => !hostKept(key)));
        const kept = Object.fromEntries(entries.filter(([key]) => hostKept(key)));
        if (Object.keys(own).length > 0) await saveSettings(own);
        if (Object.keys(kept).length > 0)
          await bridgeFor(host).invoke("settings:write", kept);
      },
      setPlugin: async (host, path, which, on) => {
        await bridgeFor(host).invoke(
          which === "on" ? "plugins:setEnabled" : "plugins:setTools",
          { path, enabled: on },
        );
      },
      sessionName: (host, id) => {
        const record =
          host === LOCAL_HOST_KEY
            ? sessionsById.get(id)
            : remoteSessionOf(host, id);
        return record === undefined
          ? `Session ${String(id)}`
          : sessionLabel(record);
      },
      raise: raiseAgentToast,
    };
    return {
      desktop_settings: (call) => listSettings(call, window),
      desktop_set: (call) => setSettings(call, window),
    };
  }, [
    launcherHosts,
    saveSettings,
    sessionsById,
    remoteSessionOf,
    raiseAgentToast,
  ]);

  /**
   * What a session's agent asks here with `desktop_status` and `desktop_log`
   * (`desktopDiagnosis.ts`): this desktop's version, how the window's link to
   * each host stands and its last error, and main's own log, which only main
   * reads (`ownLog:tail`). The host answers the rest itself.
   */
  const localHostLost = hostLink.lost;
  const diagnosisTools = useMemo((): DesktopToolHandlers => {
    const window: DesktopDiagnosisWindow = {
      version: () => info?.version ?? null,
      hosts: () => [
        localHost(
          LOCAL_HOST_KEY,
          LOCAL_HOST_LABEL,
          localStep,
          localHostLost,
          seenLocalVersion !== null && "hostVersion" in seenLocalVersion
            ? seenLocalVersion.hostVersion
            : null,
        ),
        ...listedHosts.map((host) =>
          remoteHost(host.id, host.name, remoteView[host.id]?.connection ?? null),
        ),
      ],
      mainLog: (lines, word) =>
        desktop.invoke(
          "ownLog:tail",
          word === undefined ? { lines } : { lines, word },
        ),
    };
    return {
      desktop_status: (call) => statusForAgent(call, window),
      desktop_log: (call) => logForAgent(call, window),
    };
  }, [info, localStep, localHostLost, seenLocalVersion, listedHosts, remoteView]);

  /**
   * What a session's agent opens here with `desktop_open` (`desktopOpen.ts`):
   * beside the tab showing the session that asked, the focus left where it
   * is, so the person goes on typing to that session. Registered again on
   * every change to what it reads, so a call reads the window as it is.
   */
  const { setQuery: setHistoryQuery } = history;
  useEffect(() => {
    const sessionOn = (host: string, id: number): SessionRecord | undefined =>
      host === LOCAL_HOST_KEY ? sessionsById.get(id) : remoteSessionOf(host, id);
    const opener: DesktopOpenWindow = {
      anchorOf: (host, session) => {
        const seen = new Set<number>();
        let id: number | null = session;
        while (id !== null && !seen.has(id)) {
          seen.add(id);
          const tab = paneId(sessionRef(id, host));
          if (findTab(open, tab) !== null) return tab;
          id = sessionOn(host, id)?.parentId ?? null;
        }
        return null;
      },
      showNewestVersion: (ref) => pickVersion(paneId(ref), null),
      openBeside: (ref, anchor) => {
        // As the preview: the next thing the agent shows takes its place,
        // and the user keeps one the usual way.
        const placed = openBesideAsPreview(open, ref, anchor, preview);
        const landed = findTab(placed.layout, paneId(ref));
        commit(
          (current) => openBesideAsPreview(current, ref, anchor, preview).layout,
        );
        setPreview(placed.preview);
        // Opened in a pane a maximized one is hiding: the window is given back.
        setMaximized((current) =>
          current === null || current === landed?.group ? current : null,
        );
      },
      revealLine: (host, path, line) =>
        setFileReveals((current) =>
          new Map(current).set(fileKey(path, host), {
            line,
            term: null,
            focus: false,
          }),
        ),
      showFolder: (host, root, path) => {
        if (filesHost !== host) {
          showHostOn("files", host);
          setPendingScope({ path: root, host, reveal: path });
        } else revealInFiles(root, path, true);
        setSidebarView("files");
        setSidebarHidden(false);
      },
      showHistory: (host, search) => {
        showHostOn("history", host);
        setHistorySeed(search);
        if (historyOpen) {
          setHistoryQuery(search);
          return;
        }
        historyReturn.current =
          document.activeElement instanceof HTMLElement
            ? document.activeElement
            : null;
        setHistoryError(null);
        setHistoryOpen(true);
      },
      showSettingsSection: (section) => {
        setSettingsSection(section);
        setSidebarView("settings");
        setSidebarHidden(false);
      },
    };
    return desktopTools.answerWith({
      desktop_open: (call) => openForAgent(call, opener),
      ...settingsTools,
      ...diagnosisTools,
    });
  }, [
    settingsTools,
    diagnosisTools,
    open,
    preview,
    commit,
    sessionsById,
    remoteSessionOf,
    filesHost,
    showHostOn,
    revealInFiles,
    historyOpen,
    setHistoryQuery,
    setHistoryError,
    pickVersion,
  ]);

  /** A preview tab double-clicked: it stays. */
  const keepTab = useCallback((id: string) => {
    setPreview((current) => (current === id ? null : current));
  }, []);

  const openInEditor = useCallback((path: string, line: number | null) => {
    void desktop.invoke("files:openInEditor", { path, line });
  }, []);
  /** True unless the clipboard refused it; a copy a later one replaced counts as done. */
  const copyPath = useCallback(
    async (path: string) =>
      (await desktop.invoke("clipboard:write", path)).outcome !== "refused",
    [],
  );

  /**
   * Ctrl+P: a file in the project the Files view is on, which follows the
   * pane in front. With nothing to search yet, the Files view opens instead,
   * and picks a project.
   */
  const filesRoot = files.root;
  const openQuickOpen = useCallback(
    (mode: QuickOpenMode = "files") => {
      if (filesRoot === null) {
        setSidebarView("files");
        setSidebarHidden(false);
        return;
      }
      loadListing(filesRoot);
      setQuickOpenMode(mode);
      setQuickOpenRoot(filesRoot);
    },
    [filesRoot, loadListing],
  );
  /** Ctrl+Shift+F's half: the text of the project Ctrl+P is on. */
  const searchText = useCallback(
    (query: string) =>
      quickOpenRoot === null
        ? Promise.resolve(null)
        : bridgeFor(filesShownHost)
            .invoke("content:search", { scopePath: quickOpenRoot, query })
            .catch(() => null),
    [quickOpenRoot, filesShownHost],
  );

  /**
   * Ctrl+N opens the launcher from anywhere in the window, a focused terminal
   * included - in capture, as Ctrl+Tab is, so xterm never sees it. Claude Code
   * binds nothing to it; a shell would read it as "next history line", and the
   * arrow keys say the same thing there. Not over another dialog, and not
   * during first run.
   *
   * A browser tab's page is the exception: keys typed into it go to that page's
   * own process, not this window, so Ctrl+N there is the page's.
   */
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (!hasPrimaryModifier(event) || event.altKey || event.shiftKey) return;
      if (event.key.toLowerCase() !== "n") return;
      event.preventDefault();
      event.stopPropagation();
      if (!overlayOpen()) openLauncher();
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [openLauncher]);

  /**
   * Ctrl+P, from anywhere in the window, a focused terminal included - in
   * capture, as Ctrl+N is. Claude Code binds it to the same things it binds
   * Ctrl+N to - the previous line, the previous choice - and the arrow keys
   * do each of those, which is the argument Ctrl+N's handler makes too.
   * Ctrl+Shift+F opens the same dialog on its text half, or finds in the
   * terminal that has the keyboard; nothing in Claude Code or a shell binds
   * it, as they do Ctrl+F.
   */
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (!hasPrimaryModifier(event) || event.altKey) return;
      const key = event.key.toLowerCase();
      const mode =
        !event.shiftKey && key === "p"
          ? "files"
          : event.shiftKey && key === "f"
            ? "text"
            : null;
      if (mode === null) return;
      event.preventDefault();
      event.stopPropagation();
      // In a terminal it finds in the terminal, and in its find bar, all files.
      if (mode === "text" && !overlayOpen() && findInFocusedTerminal()) return;
      if (!overlayOpen()) openQuickOpen(mode);
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [openQuickOpen]);

  /**
   * Ctrl+Shift+P, the plugins' commands - in capture, as Ctrl+P is. Nothing in
   * Claude Code or a shell binds it.
   */
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (!hasPrimaryModifier(event) || !event.shiftKey || event.altKey) return;
      if (event.key.toLowerCase() !== "p") return;
      event.preventDefault();
      event.stopPropagation();
      if (!overlayOpen()) setPaletteOpen(true);
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, []);

  /**
   * Ctrl+H, History - in capture, as Ctrl+P is, so a focused terminal never
   * gets it. Ctrl on every OS: Cmd+H hides the app on macOS. Backspace is its
   * own key and still sends a terminal what it sends.
   */
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (!event.ctrlKey || event.metaKey || event.shiftKey || event.altKey)
        return;
      if (event.key.toLowerCase() !== "h") return;
      event.preventDefault();
      event.stopPropagation();
      if (!overlayOpen()) openHistory();
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [openHistory]);

  /**
   * Ctrl+Tab cycles every tab in every pane on screen as one ring, and Ctrl+\
   * sends the front tab to the pane beside it. In capture so neither reaches a
   * focused terminal. Ctrl+Shift+Tab is not bound by Claude Code; Shift+Tab
   * alone is (it cycles permission modes) and is deliberately left alone.
   *
   * On macOS the split is Cmd+\, as the desktop's other shortcuts are, but the ring
   * stays Ctrl+Tab: Cmd+Tab is the system's app switcher, and Ctrl+Tab is how
   * every Mac browser cycles its tabs.
   */
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.altKey) return;
      if (event.key === "\\" && !event.shiftKey && hasPrimaryModifier(event)) {
        event.preventDefault();
        event.stopPropagation();
        splitFocused();
        return;
      }
      if (event.key !== "Tab" || !event.ctrlKey || event.metaKey) return;
      event.preventDefault();
      event.stopPropagation();
      const step = event.shiftKey ? -1 : 1;
      if (shownMax === null) {
        commit((current) => cycleTab(current, step));
        return;
      }
      // A maximized pane is the whole window, so the ring is its tabs.
      const group = groupById(open, shownMax);
      const ids = group?.tabs.map(paneId) ?? [];
      if (group === undefined || ids.length < 2) return;
      const current = activeRef(group);
      const at = current === null ? -1 : ids.indexOf(paneId(current));
      const next = ids[(at + step + ids.length) % ids.length];
      if (next !== undefined)
        commit((layoutNow) => activateTab(layoutNow, next));
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [commit, open, shownMax, splitFocused]);

  // ---------------------------------------------------------------------------
  // What the tree, the tabs, the crumbs and the status bar say
  // ---------------------------------------------------------------------------

  const now = useNow(30_000);

  /** Each of the desktop's sessions' registry record, for how long it has been in its state. */
  const liveByHostSessionId = useMemo(() => {
    const map = new Map<number, LiveSession>();
    for (const live of machineSessions.sessions) {
      if (live.hostSessionId !== null) map.set(live.hostSessionId, live);
    }
    return map;
  }, [machineSessions.sessions]);

  const profileNames = useMemo(() => {
    const map = new Map<number, string>();
    for (const profile of profileState.profiles)
      map.set(profile.id, profile.name);
    return map;
  }, [profileState.profiles]);

  const stateOf = (session: SessionRecord): TabIndicator =>
    indicatorOf(
      session,
      session.status === "running"
        ? sessionActivity.get(session.id)
        : undefined,
      pending.has(session.id),
    );

  /**
   * The tree's sessions, under the project each is running in.
   *
   * The desktop's own are matched on the project they were launched against, falling
   * back to their working directory; ended ones stay, because their tab does -
   * the scrollback is the record of what happened. Sessions the desktop did not start
   * are matched with core's `liveSessionsIn`, the comparison the launch warning
   * uses, so the tree and the warning cannot disagree about whether two paths
   * are one folder.
   */
  /** What each host's notices say of the children that need a person and the starts it refused. */
  const noticeViews = useHostNotices(hostNoticesSource);
  /** Each host's parents that a limit refused, with the line they show under their children. */
  const limitNotices = useMemo(
    () =>
      new Map(
        [...noticeViews].map(([host, view]) => [
          host,
          limitNoticesByParent(view.notices, (notice) => `${host}\n${notice.id}`),
        ]),
      ),
    [noticeViews],
  );

  const visibleIds = new Set(visible.map(paneId));
  /**
   * The sessions on `host` whose tab is in front on screen: one that ended
   * keeps its row in the tree while it is, so the end is seen.
   */
  const onScreenOn = (host: string): Set<number> =>
    new Set(visible.flatMap((ref) => (isSessionOn(ref, host) ? [ref.id] : [])));
  // What a row press reads of the panes: which children peek rather than bring a place forward.
  const peekScope = {
    layout: open,
    enabled: showChildren,
    capacityOf: familyCapacity,
    roomOf,
    commandCards,
  };
  /** A host's plain terminals as rows of the tree, open here or not. */
  const terminalRowsOn = (host: string) =>
    terminalRows(
      plainTerminals.get(host),
      terminalTabs(open).filter((ref) => hostOf(ref) === host),
      {
        folderName: (path) =>
          (host === LOCAL_HOST_KEY
            ? projectsByPath.get(path)
            : remoteProjectOf(host, path)
          )?.name ?? folderName(path),
        shown: (id) =>
          id === frontId ? "focused" : visibleIds.has(id) ? "visible" : null,
      },
    );
  const tree = ((): {
    byPath: Map<string, TreeSession[]>;
    elsewhere: TreeSession[];
  } => {
    const byPath = new Map<string, TreeSession[]>();
    const elsewhere: TreeSession[] = [];
    const known = new Set(
      [...projectsByPath.keys()].map((path) => path.toLowerCase()),
    );
    const add = (key: string, row: TreeSession): void => {
      const rows = byPath.get(key);
      if (rows) rows.push(row);
      else byPath.set(key, [row]);
    };

    const rowOf = (session: SessionRecord): TreeSession => {
      const activity =
        session.status === "running"
          ? sessionActivity.get(session.id)
          : undefined;
      const state = stateOf(session);
      const live = liveByHostSessionId.get(session.id);
      const status = statusHint(activity);
      const id = `session:${String(session.id)}`;
      return {
        id,
        label: sessionLabel(session),
        state,
        note: sessionNote(state, live?.statusSinceMs ?? null, now, {
          stopped: session.stopped,
        }),
        waited: waitedFor(state, live?.statusSinceMs ?? null, now),
        hint: status === null ? session.cwd : `${session.cwd}\n${status}`,
        outside: false,
        shown:
          id === frontId ? "focused" : visibleIds.has(id) ? "visible" : null,
        notice: limitNotices.get(LOCAL_HOST_KEY)?.get(session.id),
        peeks: peeksOnPress(LOCAL_HOST_KEY, sessions, session.id, peekScope),
        ...agentRow(session),
        ...commandRow(session, state, activity?.progress),
        ...backendRow(session, state),
      };
    };

    // A child is drawn under its parent whatever folder it runs in; every
    // other session is listed under the folder it runs in. One that ended is
    // listed while its tab is in front on screen, and a lost one stays as the
    // restore offer (`inSessionTree`).
    for (const { session, row } of treeEntries(
      sessions,
      rowOf,
      onScreenOn(LOCAL_HOST_KEY),
    )) {
      const key = (session.projectPath ?? session.cwd).toLowerCase();
      if (known.has(key)) add(key, row);
      else
        elsewhere.push({
          ...row,
          label: `${row.label} · ${folderName(session.cwd)}`,
        });
    }

    for (const { folder, row } of terminalRowsOn(LOCAL_HOST_KEY)) {
      const key = folder.toLowerCase();
      if (known.has(key)) add(key, row);
      else elsewhere.push(row);
    }

    for (const project of projectsByPath.values()) {
      for (const live of liveSessionsIn(
        machineSessions.sessions,
        project.path,
      )) {
        if (live.hostSessionId !== null) continue;
        add(project.path.toLowerCase(), {
          id: `live:${liveSessionId(live)}`,
          label: live.name ?? backendName(live.backend),
          state: live.activity === null ? null : agentState(live.activity),
          // A background session is what it is, not one started outside Floti.
          note: live.background === null ? "outside Floti" : "Background",
          hint:
            (live.background === null
              ? `Started outside Floti, in ${live.cwd ?? project.path}`
              : `Runs in the background, in ${live.cwd ?? project.path}`) +
            (statusHint(live) === null ? "" : `\n${statusHint(live)}`),
          outside: true,
          shown: null,
        });
      }
    }
    return { byPath, elsewhere };
  })();

  /**
   * Each host on another computer, under its name after this PC: its folders
   * as its own scan found them, and its sessions under the folder each runs
   * in. One running there is listed whether or not it has a tab here; one that
   * exited is listed while its tab is in front on screen here, and one lost is
   * listed while it has a tab here or its parent runs.
   */
  const treeHosts: TreeHost[] = listedHosts.map((host) => {
    const work = hostWork.byHost.get(host.id);
    const byPath = new Map<string, TreeSession[]>();
    const elsewhere: TreeSession[] = [];
    const known = new Set(
      (work?.discovery?.projects ?? []).map((project) =>
        project.path.toLowerCase(),
      ),
    );
    const tabbed = sessionTabIds(open, host.id);
    // Listed: running, or exited while its tab is in front on screen here
    // (`inSessionTree`, in `treeEntries`), or lost with a tab here or a parent
    // that runs. A child whose parent is not among them stands on its own,
    // naming the parent.
    const hosted = work?.sessions ?? [];
    const running = new Set(
      hosted
        .filter((session) => session.status === "running")
        .map((session) => session.id),
    );
    const listed = hosted.filter(
      (session) =>
        (session.status !== "lost" ||
          tabbed.has(session.id) ||
          (isChild(session) && running.has(session.parentId as number))) &&
        sessionAt({ id: session.id, host: host.id }) !== null,
    );
    const rowOf = (session: SessionRecord): TreeSession => {
      const there = sessionAt({ id: session.id, host: host.id });
      const id = paneId(sessionRef(session.id, host.id));
      return {
        id,
        label: sessionLabel(session),
        state: there?.indicator ?? null,
        note: there === null ? "" : sessionNote(there.indicator, null, now),
        hint: session.cwd,
        outside: false,
        shown:
          id === frontId ? "focused" : visibleIds.has(id) ? "visible" : null,
        notice: limitNotices.get(host.id)?.get(session.id),
        peeks: peeksOnPress(host.id, hosted, session.id, peekScope),
        ...agentRow(session),
        ...commandRow(session, there?.indicator ?? null, there?.progress),
        ...backendRow(session, there?.indicator ?? null),
      };
    };
    for (const { session, row } of treeEntries(
      listed,
      rowOf,
      onScreenOn(host.id),
    )) {
      const key = (session.projectPath ?? session.cwd).toLowerCase();
      if (known.has(key)) {
        const rows = byPath.get(key);
        if (rows) rows.push(row);
        else byPath.set(key, [row]);
      } else
        elsewhere.push({
          ...row,
          label: `${row.label} · ${folderName(session.cwd)}`,
        });
    }
    for (const { folder, row } of terminalRowsOn(host.id)) {
      const key = folder.toLowerCase();
      if (!known.has(key)) elsewhere.push(row);
      else byPath.set(key, [...(byPath.get(key) ?? []), row]);
    }
    return {
      id: host.id,
      name: host.name,
      phase: treeHostPhase(host, remoteView[host.id]?.connection ?? null, {
        listed: work?.listed ?? false,
        listError: work?.listError,
      }),
      floti: hostFlotiVerdict(remoteView[host.id]?.connection ?? null),
      discovery: work?.discovery ?? null,
      scanning: work?.scanning ?? false,
      scanError: work?.scanError,
      pinnedPaths: work?.pinnedProjects ?? [],
      sessionsByPath: byPath,
      elsewhere,
      selectedPath:
        front?.kind === "project" && hostOf(front) === host.id
          ? front.path
          : null,
      launchingPath,
      launchBackends: launchBackendsOn(host.id),
    };
  });

  /**
   * A press on a session's row in the tree, on `host`: the session whose tab
   * comes forward or opens. A child with no tab whose parent's tab is here
   * shows in that tab's family view first (`pressSessionRow`), the last card
   * shrinking in its place, and no tab is added.
   */
  const pressRow = useCallback(
    (host: string, there: readonly SessionRecord[], id: number) =>
      pressTreeSession(host, there, id, {
        layout: open,
        enabled: showChildren,
        capacityOf: familyCapacity,
        roomOf,
        commandCards,
        commit,
      }),
    [open, commit, showChildren, roomOf, commandCards],
  );

  /** The sessions each host lists, which this window's places, peeks and notices are read against. */
  const sessionsByHost = useMemo(
    () =>
      new Map<string, readonly SessionRecord[]>([
        [LOCAL_HOST_KEY, sessions],
        ...listedHostIds.map((host): [string, readonly SessionRecord[]] => [
          host,
          hostWork.byHost.get(host)?.sessions ?? [],
        ]),
      ]),
    [sessions, listedHostIds, hostWork.byHost],
  );
  const placeScope = useMemo(
    () => ({
      enabled: showChildren,
      roomOf,
      capacityOf: familyCapacity,
      commandCards,
    }),
    [showChildren, roomOf, commandCards],
  );

  /**
   * A running child that needs nowhere but the peek: its stream is a
   * watch-only attach (`peek` in `host/sessions.ts`), so it never types into
   * the child or sizes it. Open gives the child a tab in its parent's pane
   * strip, or in the focused pane, and Stop asks as stopping any session does.
   */
  const peek = usePeek({
    watch: hostSessionPeek,
    lastLines: hostSessionLastLines,
    stop: stopChild,
    openTab: (host, id) => {
      const child = sessionsByHost.get(host)?.find((each) => each.id === id);
      if (child !== undefined)
        commit((current) => openChildTab(current, host, child));
    },
    closed: (host, id) =>
      commit((current) =>
        closeFamilyPeek(current, sessionsByHost.get(host) ?? [], host, id),
      ),
    stateOf: (host, id) => {
      const there = sessionsByHost.get(host) ?? [];
      const child = there.find((each) => each.id === id);
      return child === undefined
        ? null
        : {
            place: childPlace(open, there, host, id, placeScope),
            running: child.status === "running",
            command: isCommandChild(child),
          };
    },
  });

  // Where the peek goes, read from the row or chip it opened from when it
  // opened; the popover closes on a resize, so it is not placed again.
  const peekAt = useMemo(
    () =>
      peek.target === null
        ? null
        : peekPlace({
            host: peek.target.host,
            id: peek.target.id,
            anchor: peek.target.anchor,
          }),
    [peek.target?.host, peek.target?.id, peek.target?.anchor.kind], // eslint-disable-line react-hooks/exhaustive-deps -- the target's fields are the key; the object is new on each anchor change
  );
  const peekAnchorRef = useMemo(
    () => ({ current: peekAt?.element ?? null }),
    [peekAt],
  );

  /** What each host's notices and listed sessions say of the children that need a person. */
  const attentionHosts = useMemo<HostAttention<SessionRecord>[]>(
    () =>
      [...sessionsByHost].map(([host, there]) => ({
        host,
        notices: noticeViews.get(host) ?? NO_NOTICES,
        sessions: there,
      })),
    [sessionsByHost, noticeViews],
  );
  const needsYou = useNeedsYou({
    hosts: attentionHosts,
    layout: open,
    scope: placeScope,
    inFront: () => document.hasFocus(),
    notify: ({ host, id, title, body }) =>
      desktop.send("windowSessions:needsYou", { host, id, title, body }),
  });

  /**
   * Shows a child where it is on screen here, as a press on its row does: its
   * tab comes forward, or its parent's with it swapped in as a card, or a
   * child with nowhere on screen opens its peek. The status bar's needs you,
   * a notification's click and the window's lists all go through here.
   */
  const showChild = useCallback(
    (host: string, id: number) => {
      const there = sessionsByHost.get(host) ?? [];
      const press = pressRow(host, there, id);
      if (press.to === "peek") {
        peek.store.open(host, press.id, { kind: "row" });
        return;
      }
      if (host === LOCAL_HOST_KEY) openSession(press.id);
      else openRemoteSession(host, press.id);
    },
    [sessionsByHost, pressRow, peek.store, openSession, openRemoteSession],
  );
  const showChildRef = useRef(showChild);
  useEffect(() => {
    showChildRef.current = showChild;
  }, [showChild]);
  // A click on the notification of a child that needs a person.
  useEffect(
    () =>
      desktop.on("windowSessions:showChild", ({ host, id }) =>
        showChildRef.current(host, id),
      ),
    [],
  );

  /** Open as tab: the child gets a tab in its parent's pane strip, or in the focused pane. */
  const openChildAsTab = useCallback(
    (host: string, id: number) => {
      const child = sessionsByHost.get(host)?.find((each) => each.id === id);
      if (child !== undefined)
        commit((current) => openChildTab(current, host, child));
    },
    [sessionsByHost, commit],
  );

  /** The limit notice under a parent's children: Allow more, Settings › Agents and Dismiss. */
  const noticeActions: TreeNoticeActions = (() => {
    const find = (key: string) => {
      const at = key.indexOf("\n");
      const host = key.slice(0, at);
      const notice = noticeViews
        .get(host)
        ?.notices.find((each) => each.id === key.slice(at + 1));
      return notice === undefined ? null : { host, notice };
    };
    return {
      onAllowMore: (key) => {
        const found = find(key);
        if (found !== null)
          void hostNoticesSource
            .allowMore(found.host, found.notice.parentId)
            .catch(() => undefined);
      },
      onSettings: () => openSettings("agents"),
      onDismiss: (key) => {
        const found = find(key);
        if (found !== null)
          void hostNoticesSource
            .dismiss(found.host, found.notice.id)
            .catch(() => undefined);
      },
    };
  })();

  // Each host asks on its own bridge, and is answered on it: one on another
  // computer names itself in what it asks (`hostTabs.ts`).
  const { ask: confirmAsk, answer: answerConfirm } =
    useSessionConfirm(HOST_BRIDGES);

  /**
   * The needs-you toasts and While you were away, in one stack at the window's
   * left edge over the rail and the sidebar, where no browser view reaches. With
   * the sidebar hidden the stack is over the panes, so it stands the page down.
   * It is not drawn while a peek or a question is up: those are the thing the
   * person is looking at, and a notice about another child waits behind it.
   */
  const awayLists = [...noticeViews]
    .filter(([, view]) => view.away.length > 0)
    .map(([host, view]) => ({
      host,
      name:
        host === LOCAL_HOST_KEY
          ? LOCAL_HOST_NAME
          : (listedHosts.find((each) => each.id === host)?.name ?? host),
      rows: awayRows(view.away, {
        show: (id) => showChild(host, id),
        open: (id) => openChildAsTab(host, id),
        dismiss: (id) => {
          void hostNoticesSource.dismiss(host, id).catch(() => undefined);
        },
      }),
    }));
  const attentionShowing =
    (needsYou.toasts.length > 0 ||
      awayLists.length > 0 ||
      agentToast !== null) &&
    peek.target === null &&
    confirmAsk === null;
  useEffect(
    () => (attentionShowing && !sidebarShown ? overlayMounted() : undefined),
    [attentionShowing, sidebarShown],
  );
  const stackMaxWidth = useStackWidth(sidebarShown, attentionShowing);
  const attentionStack = attentionShowing ? (
    <div
      data-attention-stack
      className="pointer-events-none fixed bottom-8 left-2 z-40 flex flex-col gap-2"
      style={{ maxWidth: stackMaxWidth }}
    >
      {awayLists.map((list) => (
        <AwayList
          key={list.host}
          host={list.name}
          rows={list.rows}
          onClose={() => hostNoticesSource.closeAway(list.host)}
        />
      ))}
      {needsYou.toasts.map((toast) => (
        <NeedsYouToast
          key={toast.key}
          name={toast.childName}
          detail={toastDetail(toast)}
          action={{
            label: toast.action === "show" ? "Show" : "Preview",
            onPress: () => {
              if (toast.action === "show") showChild(toast.host, toast.childId);
              else {
                const child = sessionsByHost
                  .get(toast.host)
                  ?.find((each) => each.id === toast.childId);
                peek.store.open(
                  toast.host,
                  toast.childId,
                  child === undefined
                    ? { kind: "row" }
                    : peekAnchorFor(toast.host, child),
                );
              }
              needsYou.closeToast(toast.key);
            },
          }}
          onOpen={() => {
            openChildAsTab(toast.host, toast.childId);
            needsYou.closeToast(toast.key);
          }}
          onClose={() => needsYou.closeToast(toast.key)}
        />
      ))}
      {agentToast !== null && (
        <UndoToast
          key={agentToast.key}
          title={agentToast.title}
          detail={agentToast.detail}
          undoing={agentToast.undoing}
          error={agentToast.error}
          onUndo={() => void agentToasts.runUndo()}
          onClose={agentToasts.close}
        />
      )}
    </div>
  ) : null;

  /** A plain terminal's row, pressed: its tab comes forward, or one opens here for it. False for any other row. */
  const openTreeTerminal = useCallback(
    (host: string, id: string): boolean => {
      if (tabOfRow(id, terminalTabs(open)) !== undefined) {
        focusTab(id);
        return true;
      }
      const pterm = terminalOfRow(id);
      if (pterm === null) return false;
      const there = plainTerminals
        .get(host)
        ?.open?.find((each) => each.id === pterm);
      if (there !== undefined)
        openTerminal(there.folder, false, undefined, host, there);
      return true;
    },
    [open, focusTab, openTerminal, plainTerminals],
  );
  const openTreeSession = useCallback(
    (id: string) => {
      if (openTreeTerminal(LOCAL_HOST_KEY, id)) return;
      if (id.startsWith("session:")) {
        // A child's tab comes forward if it has one here, else its parent's
        // does; only a child with neither opens a tab, on this press. Any other
        // session not open here opens in a tab here.
        showChild(LOCAL_HOST_KEY, sessionIdOf(id));
        return;
      }
      // Somebody else's session has no tab; its row in the sessions pane is
      // where what the desktop can know about it is.
      setSelectedLiveId(id.slice("live:".length));
      openSessions();
    },
    [showChild, openSessions, openTreeTerminal],
  );

  /** A host's older floti or floti too old, pressed in the tree or the Sessions page: its yes-first update, in Settings > Hosts. */
  const updateFlotiOn = (id: string): void => {
    openSettings("hosts");
    setHostUpdateRequest((last) => ({
      id,
      nonce: (last?.nonce ?? 0) + 1,
    }));
  };

  /** What each host's group in the tree asks for, through that host. */
  const treeHostActions = {
    onSelect: (host: string, project: Project) =>
      host === LOCAL_HOST_KEY
        ? openProject(project)
        : openPane({ kind: "project", path: project.path, host }),
    onLaunch: (host: string, project: Project) => void launchOn(host, project),
    onLaunchOn: (host: string, project: Project, backend: string) =>
      void launchPicked(host, project, backend),
    onOpenSession: (host: string, id: string) => {
      if (host === LOCAL_HOST_KEY) {
        openTreeSession(id);
        return;
      }
      if (openTreeTerminal(host, id)) return;
      const there = hostWork.byHost.get(host)?.sessions ?? [];
      const session = there.find(
        (each) => paneId(sessionRef(each.id, host)) === id,
      );
      if (session === undefined) return;
      // The same press as on this PC: the child's tab, else its parent's.
      showChild(host, session.id);
    },
    onTogglePin: (host: string, path: string) =>
      host === LOCAL_HOST_KEY
        ? togglePin(path)
        : hostWork.togglePin(host, path),
    onNewSession: (host: string) =>
      showLauncher(host === LOCAL_HOST_KEY ? frontFolder : null, host),
    onNewWorkspace: (host: string) => setup.openDialog("new", host),
    onRescan: rescanOn,
    onReconnect: (host: string) => remoteHostLinks.reconnect(host),
    onRelist: (host: string) => hostWork.relist(host),
    onAddHost: () => setAddingHost(true),
    onUpdateFloti: (host: string) => updateFlotiOn(host),
  };

  /** The desktop's live sessions by what they are doing, for the status bar. */
  const running = sessions.filter((session) => session.status === "running");
  const waiting = running.filter((session) => stateOf(session) === "waiting");
  const terminalsHere = plainTerminals.get(LOCAL_HOST_KEY);
  const statusCounts = countSessionStates(
    running,
    stateOf,
    (terminalsHere?.open ?? []).flatMap(
      (terminal) => terminalState(terminal) ?? [],
    ),
  );

  /** "Needs you", pressed: the next waiting session or terminal after the one in front. */
  const showWaiting = (): void => {
    const terminals = waitingTerminals(
      terminalsHere,
      terminalTabs(open).filter((ref) => hostOf(ref) === LOCAL_HOST_KEY),
    );
    const ids = [
      ...waiting.map((session) => `session:${String(session.id)}`),
      ...terminals.map((terminal) => terminal.id),
    ];
    if (ids.length === 0) return;
    const at = frontId === null ? -1 : ids.indexOf(frontId);
    const next = ids[(at + 1) % ids.length];
    if (next === undefined) return;
    const terminal = terminals.find((each) => each.id === next);
    if (terminal === undefined) showChild(LOCAL_HOST_KEY, sessionIdOf(next));
    else if (terminal.onPage)
      openPane({ kind: "project", path: terminal.folder });
    else openTreeTerminal(LOCAL_HOST_KEY, next);
  };

  /**
   * The machine-wide line under the tree: how many sessions are running on
   * this machine and how many of them are not the desktop's - the half that changes
   * what somebody does next, and the reason the listing behind it exists.
   */
  const sessionsSummaryLine = ((): string => {
    const all = machineSessions.sessions;
    if (machineSessions.readAtMs === null) return "Reading…";
    if (all.length === 0) return "Nothing running on this PC";
    const foreign = all.filter((session) => session.hostSessionId === null);
    const background = foreign.filter(
      (session) => session.background !== null,
    ).length;
    const outside = foreign.length - background;
    const count = `${String(all.length)} on this PC`;
    if (foreign.length === 0) return `${count} · all in Floti`;
    return [
      count,
      ...(background === 0 ? [] : [`${String(background)} in the background`]),
      ...(outside === 0 ? [] : [`${String(outside)} outside Floti`]),
    ].join(" · ");
  })();

  /**
   * The Agents view and its pages (the design's A1-A16 and A25): one host's
   * agents at a time, switched as Files is, read only while the view is on
   * screen. Each page reads its own host's.
   */
  const agentsHost = shownHostOf("agents");
  const agentList = useAgentList(
    agentsHost,
    sidebarShown && sidebarView === "agents",
  );
  /** Settings > Agents: the agents of the host Settings shows, read while it is on screen. */
  const settingsAgents = useAgentList(
    settingsHost,
    front?.kind === "settings" && settingsSection === "agents",
  );
  /**
   * Settings' Floti host group (the design's S1-S8): whether the window can
   * reach the host it shows, that host's settings as it keeps them (null is
   * Unknown: out of reach, or not answered yet), and the writer that sends a
   * change to that host alone. Every window attached to it hears the change
   * on `settings:changed`.
   */
  const settingsHostLocal = settingsHost === LOCAL_HOST_KEY;
  const settingsHostReached = settingsHostLocal
    ? localReached
    : connectedHostIds.includes(settingsHost);
  const { writeSettings: writeSettingsOn } = hostWork;
  const {
    values: settingsHostValues,
    view: settingsHostView,
    write: writeHostSettings,
  } = settingsHostFor({
    host: settingsHost,
    name: hostName(settingsHost),
    reached: settingsHostReached,
    local: settings,
    remote: (host) => hostWork.byHost.get(host)?.settings ?? null,
    writeLocal: writeSettings,
    writeRemote: writeSettingsOn,
  });
  /** Settings > Programs on a host on another computer: its own agents and shells. */
  const settingsAgentsOn = useAgentsOn(
    settingsOnScreen && !settingsHostLocal && settingsHostReached
      ? settingsHost
      : null,
  );
  const settingsShells = useShells(
    settingsHostLocal || settingsHostReached ? settingsHost : null,
  );
  /** Settings > Hosts: how each host's computer is reached from anywhere, followed while it is on screen. */
  const hostReach = useHostReach(
    settingsOnScreen && settingsSection === "hosts"
      ? [LOCAL_HOST_KEY, ...connectedHostIds]
      : NO_HOST_IDS,
    (host) =>
      host === LOCAL_HOST_KEY
        ? settings
        : (hostWork.byHost.get(host)?.settings ?? null),
  );
  /** Settings > Hosts: whether a host shares web pages; null while it does not say. */
  const hostSharing = (host: string): HostSharing | null => {
    const status = shares.get(host);
    const kept =
      host === LOCAL_HOST_KEY
        ? settings
        : (hostWork.byHost.get(host)?.settings ?? null);
    if (status === undefined || kept === null) return null;
    return {
      on: kept.sharePages,
      problem: status.problem,
      onChange: (sharePages) =>
        bridgeFor(host)
          .invoke("settings:write", { sharePages })
          .then(() => null, readable),
    };
  };
  /** Settings > Archive: what the archive on the host Settings shows holds. */
  const settingsArchiveStats = useArchiveStats(settingsHost);
  /**
   * A shell's path typed in Settings > Programs: the host Settings shows
   * checks it as it checks the shells it finds, and only a path it kept
   * becomes its setting. Answers the sentence the row shows when refused.
   */
  const chooseShellPathOn = async (typed: string): Promise<string | null> => {
    if (settingsHostLocal) return chooseShellPath(typed);
    try {
      const { shell, problem } = await bridgeFor(settingsHost).invoke(
        "pterm:checkShell",
        { path: typed },
      );
      if (shell === null) return problem ?? `${typed} is not a shell.`;
      return await writeSettingsOn(settingsHost, { terminalShell: shell.path });
    } catch (error) {
      return `The shell could not be checked: ${readable(error)}`;
    }
  };
  /** A folder typed for a host on another computer to scan, which its picker cannot browse. */
  const addRootOn = async (path: string): Promise<string | null> => {
    try {
      await bridgeFor(settingsHost).invoke("roots:accept", { path });
      rescanOn(settingsHost);
      return null;
    } catch (error) {
      return readable(error);
    }
  };
  const agentDraftSeq = useRef(0);
  const newAgent = (copyOf: string | null, host: string = agentsHost): void => {
    agentDraftSeq.current += 1;
    const id = agentDraftSeq.current;
    openPane(
      host === LOCAL_HOST_KEY
        ? { kind: "agent-draft", id, copyOf }
        : { kind: "agent-draft", id, copyOf, host },
    );
  };
  /** What a page's save, rename, delete or reload does to its tab, and the toast it leaves. */
  const agentOutcome = (id: string, host: string) =>
    agentOutcomeIn({ commit, markDocDirty, raise: agentToasts.raise }, id, host);
  const renderAgent = (
    ref: Extract<PaneRef, { kind: "agent" | "agent-draft" }>,
  ): JSX.Element => {
    const on = hostOf(ref);
    const id = paneId(ref);
    return (
      <AgentTab
        key={id}
        host={on}
        hostName={hostName(on)}
        remote={on !== LOCAL_HOST_KEY}
        tabKey={id}
        target={
          ref.kind === "agent"
            ? { name: ref.name }
            : // A copy's name is chosen when its page reads the folder it is copied in.
              { copyOf: ref.copyOf, name: "" }
        }
        profiles={
          on === LOCAL_HOST_KEY
            ? profileState.profiles.map((profile) => profile.name)
            : null
        }
        onDirtyChange={(dirty) => markDocDirty(id, dirty)}
        onBadChange={(bad) => markAgentBad(id, bad)}
        onOutcome={agentOutcome(id, on)}
        onCopy={(name) => newAgent(name, on)}
        onDiscard={() => {
          forgetAgentDraft(id);
          markDocDirty(id, false);
          commit((current) => closeTab(current, id));
        }}
        onStartSession={(name) => showLauncher(null, on, name)}
      />
    );
  };

  /** One tab, as its pane's strip draws it. */
  const tabFor = (ref: PaneRef): Tab[] => {
    switch (ref.kind) {
      case "session": {
        if (hostOf(ref) !== LOCAL_HOST_KEY) {
          const there = sessionAt(ref);
          if (there === null) return [];
          const label = sessionLabel(there.record);
          // The hover hint names the session whatever its tab shows.
          const given = sessionGivenName(there.record);
          const on = hostName(hostOf(ref));
          const status =
            there.record.status === "running"
              ? statusHint(
                  hostWork.byHost.get(hostOf(ref))?.activity.get(ref.id),
                )
              : null;
          return [
            {
              id: paneId(ref),
              title: label,
              host: on,
              hint:
                status === null
                  ? `${given} · ${on} · ${there.record.cwd}`
                  : `${given} · ${on} · ${there.record.cwd}\n${status}`,
              ...childTab(there.record, there.indicator, there.progress),
              backend: there.record.backend ?? null,
              // Its host's link is down: a warning ring until it is back.
              away:
                there.record.status === "running" &&
                hostAway(hostOf(ref)) !== null,
              renamable: true,
            },
          ];
        }
        const session = sessionsById.get(ref.id);
        if (!session) return [];
        const label = sessionLabel(session);
        const given = sessionGivenName(session);
        const status =
          session.status === "running"
            ? statusHint(sessionActivity.get(session.id))
            : null;
        return [
          {
            id: paneId(ref),
            title: label,
            // The CLI's own sentence for why it is blocked, or a program's own
            // error message, verbatim and never matched against: it comes from
            // whichever dialog is on top, and anything that interpreted it
            // would be a second parser of a string the CLI can change freely.
            hint:
              status === null
                ? `${given} · ${session.cwd}`
                : `${given} · ${session.cwd}\n${status}`,
            ...childTab(
              session,
              stateOf(session),
              sessionActivity.get(session.id)?.progress,
            ),
            backend: session.backend ?? null,
            renamable: true,
          },
        ];
      }
      case "terminal": {
        const on = hostOf(ref);
        const name =
          (on === LOCAL_HOST_KEY
            ? projectsByPath.get(ref.path)
            : remoteProjectOf(on, ref.path)
          )?.name ?? folderName(ref.path);
        const terminal = terminalOfTab(ref, plainTerminals);
        const reported = terminalTab(terminal);
        return [
          {
            id: paneId(ref),
            title: truncate(terminalName(terminal, name), 30),
            ...(on === LOCAL_HOST_KEY ? {} : { host: hostName(on) }),
            hint: terminalHint(
              on === LOCAL_HOST_KEY
                ? `Terminal · ${ref.path}`
                : `Terminal · ${hostName(on)} · ${ref.path}`,
              terminal,
            ),
            ...(reported === null
              ? { icon: <ConsoleIcon width={13} height={13} /> }
              : { ...reported, away: hostAway(on) !== null }),
          },
        ];
      }
      case "sessions":
        return [
          {
            id: paneId(ref),
            title: "Sessions",
            hint: sessionsSummaryLine,
            icon: <TerminalIcon width={13} height={13} />,
          },
        ];
      case "artifacts":
        return [
          {
            id: paneId(ref),
            title: "Artifacts",
            hint: "Pages agents made",
            icon: <ArtifactIcon width={13} height={13} />,
          },
        ];
      case "artifact": {
        const on = hostOf(ref);
        const kept = artifactOf(ref);
        const title = kept?.title ?? "Artifact";
        const where =
          on === LOCAL_HOST_KEY ? title : `${title} · ${hostName(on)}`;
        const isPreview = paneId(ref) === preview;
        return [
          {
            id: paneId(ref),
            title: truncate(title, 30),
            ...(on === LOCAL_HOST_KEY ? {} : { host: hostName(on) }),
            hint: isPreview ? `${where}\n${PREVIEW_HINT}` : where,
            icon: <ArtifactIcon width={13} height={13} />,
            preview: isPreview,
          },
        ];
      }
      case "conversation":
        return [
          {
            id: paneId(ref),
            title: ref.title,
            hint:
              hostOf(ref) === LOCAL_HOST_KEY
                ? `${ref.project}, read only`
                : `${ref.project} on ${hostName(hostOf(ref))}, read only`,
            icon: <HistoryIcon width={13} height={13} />,
          },
        ];
      case "agent":
      case "agent-draft": {
        const on = hostOf(ref);
        const isNew = ref.kind === "agent-draft";
        const named = isNew ? "New role" : ref.name;
        const bad = badAgentTabs.has(paneId(ref));
        return [
          {
            id: paneId(ref),
            title: named,
            ...(on === LOCAL_HOST_KEY ? {} : { host: hostName(on) }),
            hint: bad
              ? `Floti cannot load ${named}.md`
              : isNew
              ? ref.copyOf === null
                ? "A new role, not saved yet"
                : `A copy of ${ref.copyOf}, not saved yet`
              : on === LOCAL_HOST_KEY
                ? `The ${named} role`
                : `The ${named} role on ${hostName(on)}`,
            icon: bad ? (
              <span data-agent-tab-bad className="text-danger">
                <WarnIcon width={13} height={13} />
              </span>
            ) : (
              <AgentCardIcon width={13} height={13} />
            ),
            // A page not written yet reads in italic, as a preview tab does.
            preview: isNew,
            dirty: isNew || docDirty.has(paneId(ref)),
          },
        ];
      }
      case "settings":
        return [
          {
            id: paneId(ref),
            title: "Settings",
            hint: "Floti's own settings",
            icon: <GearIcon width={13} height={13} />,
          },
        ];
      case "plugin": {
        const on = hostOf(ref);
        const plugin = pluginsOn(on).get(ref.plugin);
        const surface = plugin?.tabs[ref.tab];
        if (plugin === undefined || surface === undefined) return [];
        const title = ref.title ?? surface.title;
        const isPreview = paneId(ref) === preview;
        // Another host's plugin tab names its host, as its session tabs do.
        const owner =
          on === LOCAL_HOST_KEY
            ? plugin.name
            : `${plugin.name} · ${hostName(on)}`;
        return [
          {
            id: paneId(ref),
            title: truncate(title, 30),
            ...(on === LOCAL_HOST_KEY ? {} : { host: hostName(on) }),
            hint: isPreview
              ? `${title} - ${owner}\n${PREVIEW_HINT}`
              : `${title} - ${owner}`,
            icon: <PluginIcon url={plugin.icon} size={13} />,
            preview: isPreview,
          },
        ];
      }
      case "plugin-pages": {
        // One tab, named for the plugin, as the Browser tab is named for what
        // it is. The pages are in its own strip; the hint says what is in
        // front, for a tab that is not.
        const plugin = plugins.get(ref.plugin);
        if (plugin === undefined) return [];
        const count = ref.pages.length;
        const page = frontPluginPage(ref);
        const showing =
          page === null ? "" : `, showing ${pluginPageTitle(page, plugin)}`;
        return [
          {
            id: paneId(ref),
            title: truncate(plugin.name, 30),
            hint: `${plugin.name}: ${String(count)} ${count === 1 ? "page" : "pages"}${showing}`,
            icon: <PluginIcon url={plugin.icon} size={13} />,
          },
        ];
      }
      case "browser": {
        // One tab, named for what it is. The pages, their titles and the
        // sessions that opened them are in its own strip; the hint says what
        // is in front, for a Browser tab that is not.
        const front =
          frontPage === null ? undefined : browserViews.get(frontPage);
        const count = browserViews.size;
        const showing =
          front === undefined
            ? ""
            : front.url === ""
              ? front.refusedUrl === null
                ? "a new tab"
                : `${front.refusedUrl}, refused`
              : front.title === ""
                ? front.url
                : front.title;
        return [
          {
            id: paneId(ref),
            title: "Browser",
            hint: `${String(count)} ${count === 1 ? "tab" : "tabs"}${showing === "" ? "" : `, showing ${showing}`}`,
            icon: <GlobeIcon width={13} height={13} />,
          },
        ];
      }
      case "restore":
        return !restoreTabShown
          ? []
          : [
              {
                id: paneId(ref),
                title: "Resume sessions",
                hint: `What ${LOCAL_HOST_NAME} was running when it stopped`,
                icon: <HistoryIcon width={13} height={13} />,
              },
            ];
      case "project": {
        const remote = hostOf(ref) !== LOCAL_HOST_KEY;
        const project = remote
          ? remoteProjectOf(hostOf(ref), ref.path)
          : projectsByPath.get(ref.path);
        if (!project) return [];
        const Icon = KIND_ICON[project.kind];
        return [
          {
            id: paneId(ref),
            title: project.name,
            ...(remote ? { host: hostName(hostOf(ref)) } : {}),
            hint: remote
              ? `${hostName(hostOf(ref))} · ${project.path}`
              : project.path,
            icon: <Icon width={13} height={13} />,
          },
        ];
      }
      case "file": {
        const on = hostOf(ref);
        const where =
          on === LOCAL_HOST_KEY ? ref.path : `${hostName(on)} · ${ref.path}`;
        return [
          {
            id: paneId(ref),
            title: folderName(ref.path),
            ...(on === LOCAL_HOST_KEY ? {} : { host: hostName(on) }),
            hint: paneId(ref) === preview ? `${where}\n${PREVIEW_HINT}` : where,
            icon: <DocIcon width={13} height={13} />,
            mono: true,
            preview: paneId(ref) === preview,
            dirty: docDirty.has(fileKey(ref.path, on)),
          },
        ];
      }
    }
  };

  /**
   * The chips in the crumb of a session's tab: its children, when its pane has
   * no room for the family view or this device shows none, and in any case the
   * running children out of the family view and a failed command not looked at. A chip opens the
   * child's peek under itself.
   */
  const chipsOf = (ref: { id: number; host?: string }): CrumbChip[] => {
    const host = ref.host ?? LOCAL_HOST_KEY;
    return crumbChips(
      open,
      sessionsByHost.get(host) ?? [],
      host,
      ref.id,
      placeScope,
      (child) => sessionAt({ id: child.id, host })?.indicator ?? null,
    ).map(({ child, mark }) => ({
      chipKey: chipKey(host, child.id),
      name: sessionLabel(child),
      mark,
      stateLabel: markLabel(
        mark,
        child,
        sessionAt({ id: child.id, host })?.progress,
      ),
      saysState: mark.glyph === "command" && isReportedState(mark.state),
      needsYou: mark.state === "waiting",
      open:
        peek.target?.host === host &&
        peek.target.id === child.id &&
        peek.target.anchor.kind === "chip",
      onPress: () =>
        peek.store.open(host, child.id, { kind: "chip", parentId: ref.id }),
    }));
  };

  /** The crumb under a session's tab. */
  const crumbFor = (ref: PaneRef | null): ReactNode => {
    if (ref?.kind === "file") {
      const view = files.tabs.get(fileKey(ref.path, hostOf(ref)))?.view ?? null;
      const kind = documentKind(ref.path);
      return (
        <FileCrumb
          relPath={view?.relPath ?? relativeTo(ref.root, ref.path)}
          changes={view?.changes ?? null}
          trailing={
            kind === null ? undefined : (
              <DocumentModeSwitch
                kind={kind}
                mode={docModes.get(fileKey(ref.path, hostOf(ref))) ?? "preview"}
                readOnly={view?.readOnly}
                onChange={(mode) => setDocMode(ref, mode)}
              />
            )
          }
        />
      );
    }
    if (ref?.kind === "terminal") {
      const on = hostOf(ref);
      return (
        <PaneCrumb
          place={
            (on === LOCAL_HOST_KEY
              ? projectsByPath.get(ref.path)
              : remoteProjectOf(on, ref.path)
            )?.name ?? folderName(ref.path)
          }
          hint={
            on === LOCAL_HOST_KEY ? ref.path : `${hostName(on)} · ${ref.path}`
          }
          status={
            hostAway(on) === null
              ? terminalStatus(terminalOfTab(ref, plainTerminals), now)
              : undefined
          }
        />
      );
    }
    if (ref?.kind !== "session") return null;
    if (hostOf(ref) !== LOCAL_HOST_KEY) {
      const there = sessionAt(ref);
      if (there === null) return null;
      const host = hostOf(ref);
      const child = childCrumb(
        there.record,
        (parentId) => openRemoteSession(host, parentId),
        (parentId) => remoteSessionOf(host, parentId) !== undefined,
      );
      return (
        <PaneCrumb
          tag={child.tag}
          parent={child.parent}
          place={folderName(there.record.cwd)}
          hint={`${hostName(hostOf(ref))} · ${there.record.cwd}`}
          branch={there.record.branch}
          chips={chipsOf(ref)}
        />
      );
    }
    const session = sessionsById.get(ref.id);
    if (!session) return null;
    const project =
      session.projectPath === null
        ? undefined
        : projectsByPath.get(session.projectPath);
    const child = childCrumb(session, openSession, (parentId) =>
      sessionsById.has(parentId),
    );
    return (
      <SessionCrumb
        tag={child.tag}
        parent={child.parent}
        place={project?.name ?? folderName(session.cwd)}
        hint={session.cwd}
        branch={session.branch}
        chips={chipsOf(ref)}
        profile={
          session.profileId === null
            ? null
            : (profileNames.get(session.profileId) ?? null)
        }
        session={session}
        state={stateOf(session)}
        since={liveByHostSessionId.get(session.id)?.statusSinceMs ?? null}
        now={now}
        message={
          session.status === "running"
            ? (sessionActivity.get(session.id)?.message ?? null)
            : null
        }
        progress={sessionActivity.get(session.id)?.progress}
      />
    );
  };

  /**
   * The peek of a child with nowhere on screen here: beside its row or
   * under its chip, its screen through the host's watch-only attach. Open as
   * tab and Stop are the store's (a tab in the parent's pane strip or the
   * focused pane; the question stopping any running session asks). Open, for a
   * running child closed out of its parent's family view, puts it back there.
   */
  const peekedChild =
    peek.target === null
      ? null
      : (sessionsByHost
          .get(peek.target.host)
          ?.find((each) => each.id === peek.target?.id) ?? null);
  const peekedState =
    peek.target === null
      ? null
      : sessionAt({ id: peek.target.id, host: peek.target.host });
  // The parent tab a peeked running child is put out of, whose family view its
  // Open puts it in.
  const peekedClosedIn =
    peek.target === null
      ? null
      : closedChildTab(
          open,
          sessionsByHost.get(peek.target.host) ?? [],
          peek.target.host,
          peek.target.id,
          placeScope,
        );
  const peekGrid = peek.target?.grid ?? null;
  const peekedHost = peek.target?.host ?? LOCAL_HOST_KEY;
  const childPeek =
    peek.target !== null &&
    peekAt !== null &&
    peekedChild !== null &&
    peekedState !== null ? (
      <ChildPeek
        key={chipKey(peek.target.host, peek.target.id)}
        {...peekFacts(
          peekedChild,
          peekedState.indicator,
          childMark(peekedChild, peekedState.indicator),
          commandFacts(peekedChild),
          peekedState.progress,
        )}
        ended={peekedChild.status !== "running"}
        screenSeen={peek.target.screenSeen}
        links={{
          servers: serversUnder(peekedHost, peekedChild.id),
          onOpen: openLink,
          onCopy: copyCommand,
          onShare: (server, share, isPublic) =>
            askToShare(peekedHost, server, share, isPublic),
        }}
        lastLines={
          isCommandChild(peekedChild) ? peek.target.lastLines : undefined
        }
        screen={
          peekGrid === null
            ? null
            : (room) => (
                <PeekTerminal
                  key={`${String(peekGrid.cols)}x${String(peekGrid.rows)}`}
                  attach={peek.store.attach}
                  grid={peekGrid}
                  room={room}
                  windowsBuild={info?.windowsBuild ?? null}
                />
              )
        }
        at={peekAt.at}
        anchorRef={peekAnchorRef}
        onClose={peek.store.close}
        onStop={peek.store.stop}
        onOpenAsTab={peek.store.openAsTab}
        onOpen={
          peekedClosedIn === null
            ? undefined
            : () => {
                peek.store.close();
                commit((current) =>
                  showClosedFamilyChild(current, peekedClosedIn, peekedChild),
                );
              }
        }
      />
    ) : null;

  // ---------------------------------------------------------------------------
  // Dialogs
  // ---------------------------------------------------------------------------

  /**
   * "This session is still running", asked by the main process and answered
   * here. Main owns process lifetime, so it owns the question; the renderer
   * owns everything the user looks at, so it draws it. The answer is sent only
   * while a request is pending: a second reply to an id main has resolved is a
   * reply for a decision that has been taken.
   */
  const confirmRequest = confirmAsk?.request ?? null;
  // The children the question names, drawn with their dot or glyph: the same
  // list for this window's own question and a host's, from the ids each carries.
  const confirmed =
    confirmAsk === null
      ? { ends: [], outlives: [] }
      : confirmRows(
          confirmChildren(
            confirmAsk.request,
            sessionsByHost.get(confirmAsk.host) ?? [],
            (child) => sessionAt({ id: child.id, host: confirmAsk.host })?.indicator ?? null,
          ),
        );

  /**
   * Settings' Stop host: how many sessions it ends, asked here, then the stop.
   * The count is every session running in the host, whichever device started
   * it, read when the button is pressed.
   */
  const [stopHostAsk, setStopHostAsk] = useState<number | null>(null);
  const [stopHostError, setStopHostError] = useState<string | null>(null);
  const askStopHost = useCallback(() => {
    setStopHostError(null);
    desktop
      .invoke("windowSessions:hostSessionCount")
      .then(setStopHostAsk, (error: unknown) =>
        setStopHostError(
          error instanceof Error ? error.message : String(error),
        ),
      );
  }, []);
  const stopHost = useCallback(() => {
    setStopHostAsk(null);
    desktop
      .invoke("windowSessions:stopHost")
      .catch((error: unknown) =>
        setStopHostError(
          error instanceof Error ? error.message : String(error),
        ),
      );
  }, []);

  /** Restart host to update, on the user's click only (`useRestartHost`). */
  const restartHostDeps = useMemo<RestartHostDeps>(
    () => ({
      ask: () => desktop.invoke("windowSessions:restartAsk"),
      // Main resolves once it has the new host. A window that old host
      // refused waits to try again, and connects to the new one now.
      restart: () =>
        desktop.invoke("windowSessions:restartHost").then(reconnectLocalHost),
      onError: setStopHostError,
    }),
    [],
  );
  const restartHostFlow = useRestartHost(restartHostDeps);
  const restartHostAsk = restartHostFlow.offer;
  const { ask: askRestart } = restartHostFlow;
  const askRestartHost = useCallback(() => {
    setStopHostError(null);
    askRestart();
  }, [askRestart]);

  /**
   * Rendered by both branches below: main holds the window's `close` open on
   * this promise, so a branch that did not draw the dialog would be a branch
   * the desktop could not quit from until the fallback timer ran out.
   */
  const confirmDialog =
    confirmRequest !== null ? (
      <ConfirmSessionDialog
        kind={confirmRequest.kind}
        message={hostQuestionMessage(
          confirmRequest.message,
          confirmAsk === null || confirmAsk.host === LOCAL_HOST_KEY
            ? LOCAL_HOST_NAME
            : hostName(confirmAsk.host),
        )}
        detail={confirmRequest.detail}
        folder={confirmRequest.folder}
        confirmLabel={confirmRequest.confirmLabel}
        keepLabel={confirmRequest.keepLabel}
        sessionNames={confirmRequest.sessionNames}
        ends={confirmed.ends}
        outlives={confirmed.outlives}
        onConfirm={() => answerConfirm(true)}
        onKeep={() => answerConfirm(false, true)}
        onCancel={() => answerConfirm(false)}
      />
    ) : stopHostAsk === null ? null : (
      <ConfirmSessionDialog
        kind="stop-host"
        message={
          stopHostAsk === 0
            ? "No session is running in this PC’s host."
            : `Stopping this PC’s host ends ${String(stopHostAsk)} session${stopHostAsk === 1 ? "" : "s"}.`
        }
        detail="This ends sessions started from any device, and Floti won’t offer to resume them."
        confirmLabel="Stop host"
        sessionNames={[]}
        onConfirm={stopHost}
        onCancel={() => setStopHostAsk(null)}
      />
    );
  const restartDialog =
    restartHostAsk === null || info === null ? null : (
      <ConfirmSessionDialog
        kind="restart-host"
        message={restartHostQuestion(restartHostAsk, info.version)}
        detail={restartHostDetail(restartHostAsk)}
        confirmLabel="Restart host"
        confirmTone={restartHostConfirmTone(restartHostAsk)}
        sessionNames={[]}
        onConfirm={restartHostFlow.confirm}
        onCancel={restartHostFlow.cancel}
      />
    );

  /** Rendered by both branches: creating a workspace is a first-run action and
   * an every-day one, and two copies of the dialog would drift apart. */
  const workspaceDialog =
    setup.dialog === null || templates.managerOpen ? null : (
      <NewWorkspaceDialog
        {...(setup.dialogHost === LOCAL_HOST_KEY
          ? {}
          : { host: hostName(setup.dialogHost) })}
        onDirChange={setup.typeDialogDir}
        mode={setup.dialog}
        dir={setup.dialogDir}
        onChooseDir={setup.chooseDialogDir}
        onModeChange={setup.setDialogMode}
        problems={setup.dialogProblems}
        busy={setup.creating}
        templates={setup.templates}
        template={setup.template}
        onTemplateChange={setup.chooseTemplate}
        templatesDir={setup.templatesDir}
        {...(setup.dialogHost === LOCAL_HOST_KEY
          ? { onManageTemplates: templates.openManager }
          : {})}
        templateProblems={setup.templateProblems}
        preview={setup.templatePreview}
        onCreate={setup.createWorkspace}
        onCancel={setup.closeDialog}
      />
    );

  /**
   * The template manager, and the dialog that freezes a folder into one. The
   * workspace dialog is **withheld while this is up** - two `Overlay`s is two
   * scrims - and withholding rather than closing keeps what was typed into it.
   */
  const templateDialogs =
    templates.saveDialog !== null ? (
      <SaveAsTemplateDialog
        kind={templates.saveDialog.kind}
        dir={templates.saveDialog.dir}
        {...(templates.saveDialog.kind === "folder"
          ? { onChooseDir: templates.chooseSaveDir }
          : {})}
        preview={templates.savePreview}
        busy={templates.saveBusy}
        problems={templates.saveProblems}
        onSave={templates.save}
        onCancel={templates.closeSaveDialog}
      />
    ) : templates.managerOpen ? (
      <TemplateManager
        templates={templates.templates}
        templatesDir={templates.templatesDir}
        listProblems={templates.listProblems}
        selected={templates.selected}
        onSelect={templates.select}
        detail={templates.detail}
        scopes={templates.scopes}
        importScope={templates.importScope}
        onImportScopeChange={templates.setImportScope}
        importTree={templates.importTree}
        busy={templates.busy}
        problems={templates.problems}
        notice={templates.notice}
        onCreate={templates.create}
        onSaveMetadata={templates.saveMetadata}
        onDelete={templates.remove}
        onReveal={launcher.reveal}
        onMakeSubstitutable={templates.makeSubstitutable}
        onImport={templates.importFiles}
        onImportFolder={templates.openImportFolder}
        onClose={() => {
          templates.closeManager();
          // The workspace dialog behind this may be showing a picker built before
          // a template was created, renamed or deleted.
          setup.refreshTemplates();
        }}
      />
    ) : null;

  // ---------------------------------------------------------------------------
  // The pages
  // ---------------------------------------------------------------------------

  /** Whether `path` is one of the scanned folders - what removal can act on. */
  const isRoot = (path: string): boolean =>
    isScanRoot(settings?.scanRoots ?? [], path);

  /** The workspace a project *is*, when it is one - for its `template:`. */
  const workspaceAt = (path: string): Workspace | null =>
    discovery?.workspaces.find(
      (workspace) => workspace.path.toLowerCase() === path.toLowerCase(),
    ) ?? null;

  const renderProject = (project: Project): JSX.Element => {
    const workspace = workspaceAt(project.path);
    const here = liveSessionsIn(machineSessions.sessions, project.path);
    return (
      <ProjectColumn
        path={project.path}
        windowsBuild={info?.windowsBuild ?? null}
        shells={shells}
        heightPct={savedShellHeight}
        onHeightChange={setShellHeight}
      >
        <LocalProjectPane
          key={project.path}
          project={project}
          activity={sessionActivityIn(sessionState.sessions, project.path)}
          workspace={workspace}
          onReveal={launcher.reveal}
          onLaunch={(p) => void launch(p)}
          backends={launchBackendsOn(LOCAL_HOST_KEY)}
          onLaunchOn={(p, backend) =>
            void launchPicked(LOCAL_HOST_KEY, p, backend)
          }
          launching={launchingPath === project.path}
          launchError={startFailure.textFor(LOCAL_HOST_KEY, project.path)}
          liveHere={here.length === 0 ? EMPTY_LIVE : here}
          onSaveAsProfile={(p) => {
            setSaveProblems([]);
            // Seeded with what is on screen: this project as the root, and
            // itself composed, which is the launch the button is beside.
            setEditing({
              ...blankProfile(p.path, p.name),
              overlays: [p.path],
              access: [p.path],
            });
          }}
          onOpenFiles={openFilesAt}
          // A workspace only: it is the one kind of project with a layout to
          // freeze. Decided here because whether a project is a workspace root is
          // discovery's answer, not the page's.
          {...(workspace !== null
            ? { onSaveAsTemplate: (p: Project) => templates.openSaveAs(p.path) }
            : {})}
          // Only where this project *is* a scan root, which is the whole of what
          // removal can act on.
          {...(isRoot(project.path)
            ? {
                onRemoveRoot: (p: Project) => {
                  // The shell goes with the page, exactly as it does on close:
                  // removing a folder takes it out of discovery, which drops its
                  // tab without going through the close button, and nothing
                  // else would end the pty.
                  void disposeShell(p.path);
                  launcher.removeRoot(p.path);
                },
              }
            : {})}
        />
      </ProjectColumn>
    );
  };

  const currentSettings = settings ?? DEFAULT_SETTINGS;
  const remoteHosts = listedHosts;
  const tabbedThere = (host: string): Set<number> => sessionTabIds(open, host);
  /** What the status bar says about each host, this PC first: what quitting does there, and the setting that decides. */
  const statusHosts = [
          {
            id: LOCAL_HOST_KEY,
            name: LOCAL_HOST_LABEL,
            quitEnds: quitEndsSessions(currentSettings),
            versions: localVersions,
            updating: localHostUpdating,
            onOpen: () =>
              openSettings(localVersions === null ? "sessions" : "hosts"),
          },
          ...remoteHosts.map((host) => {
            const lastLine = failedLastLine(
              remoteView[host.id]?.connection ?? null,
            );
            return {
              id: host.id,
              name: host.name,
              quitEnds: quitEndsSessions(currentSettings, host.id),
              retrying: remoteView[host.id]?.connection?.state !== "connected",
              roundTripMs: remoteView[host.id]?.roundTripMs ?? null,
              // Its ssh or command could not get in: what it said.
              unreachable: lastLine === null ? null : { lastLine },
              onOpen: () => openSettings("hosts"),
            };
          }),
        ];
  /** The sessions pane's group for each remote host, in the order they were added; none with no remote host. */
  const sessionsPaneHosts = remoteHosts.map((host) => {
    const connection = remoteView[host.id]?.connection ?? null;
    return {
      id: host.id,
      name: host.name,
      connected: connection?.state === "connected",
      sessions: (remoteView[host.id]?.sessions ?? []).map((session) => {
        const id = Number(session.key.slice(host.id.length + 1));
        return {
          ...session,
          openHere: tabbedThere(host.id).has(id),
          ports: remoteView[host.id]?.resources.get(id)?.ports ?? null,
          forwarded: new Map(
            forwards
              .filter(
                (forward) => forward.host === host.id && forward.session === id,
              )
              .map((forward) => [forward.port, forward.local] as const),
          ),
          portProblem: portProblems.get(session.key) ?? null,
        };
      }),
      onOpenPort: (key: string, port: number) =>
        openRemotePort(
          host.id,
          Number(key.slice(host.id.length + 1)),
          key,
          port,
        ),
      onOpenSession: (key: string) =>
        openRemoteSession(host.id, Number(key.slice(host.id.length + 1))),
      onEndSession: (key: string) =>
        closeRemoteSession(host.id, Number(key.slice(host.id.length + 1))),
      // A floti too old or newer than this desktop, with both versions, or a
      // connected one older than it; too old and older offer the same
      // yes-first update Settings > Hosts does.
      floti: hostFlotiVerdict(connection),
      onUpdateFloti: () => updateFlotiOn(host.id),
    };
  });

  /** Settings > Plugins, Secrets and each plugin's page; every other section is `SettingsPane`'s. */
  const renderSettings = (): JSX.Element => {
    if (settingsSection === "secrets") {
      return (
        <SecretsPage
          state={pluginSettings.secrets}
          plugins={secretChoicesOn(settingsHost, pluginsOn)}
          onSave={pluginSettings.saveSecret}
          onRemove={pluginSettings.removeSecret}
          hostName={hostName(settingsHost)}
          away={settingsHostView.unknown?.kind === "away"}
          onShowHosts={() => setSettingsSection("hosts")}
        />
      );
    }
    if (settingsPlugin !== null) {
      const { path, id } = settingsPlugin;
      return (
        <PluginPage
          key={path}
          plugin={settingsPlugin}
          plugins={shownPluginState.list ?? []}
          metrics={pluginSettings.metrics}
          log={pluginSettings.log}
          secrets={pluginSettings.secrets}
          onSetEnabled={(enabled) => pluginSettings.setEnabled(path, enabled)}
          onSetTools={(enabled) => pluginSettings.setTools(path, enabled)}
          onReload={() => pluginSettings.reload(path)}
          ownSecrets={() => pluginSettings.ownSecrets(path)}
          onRemove={(deleteSecrets) => {
            pluginSettings.remove(path, deleteSecrets);
            setSettingsSection("plugins");
          }}
          onSetSetting={(key, value) =>
            id === null
              ? Promise.resolve("The plugin is not loaded.")
              : pluginSettings.setSetting(id, key, value)
          }
          onSaveSecret={pluginSettings.saveSecret}
          onRemoveSecret={pluginSettings.removeSecret}
          hostName={hostName(settingsHost)}
        />
      );
    }
    if (
      settingsSection === "plugins" ||
      settingsSection.startsWith("plugin:")
    ) {
      return (
        <PluginsPage
          plugins={shownPluginState.list}
          unavailable={shownPluginState.error}
          addError={pluginSettings.addError}
          onAdd={pluginSettings.add}
          onOpen={(path) => setSettingsSection(pluginSection(path))}
          hostName={hostName(settingsHost)}
          {...(settingsHost === LOCAL_HOST_KEY
            ? {}
            : { remoteHost: hostName(settingsHost) })}
        />
      );
    }
    return renderFlotiSettings();
  };

  /**
   * Every other section. The Floti host group's values are the host Settings
   * shows (`settingsHostValues`, written with `writeHostSettings`); this
   * desktop's own are `settings`. While the host's are Unknown, the pane draws
   * Unknown in their place, so the defaults laid under here are never shown.
   */
  const renderFlotiSettings = (): JSX.Element => {
    const kept = settingsHostValues ?? DEFAULT_SETTINGS;
    const remoteWork = settingsHostLocal
      ? undefined
      : hostWork.byHost.get(settingsHost);
    return (
      <SettingsPane
        section={settingsSection}
        host={settingsHostView}
        onShowSection={(section) => setSettingsSection(section)}
        agentsOverview={{
          count: settingsAgents.listing?.agents.length ?? null,
          hostName: hostName(settingsHost),
          folder: settingsAgents.listing?.folder ?? null,
          onOpen: () => {
            showHostOn("agents", settingsHost);
            setSidebarView("agents");
            setSidebarHidden(false);
          },
        }}
        agents={settingsHostLocal ? setup.agents : settingsAgentsOn.agents}
        statusError={
          settingsHostLocal ? setup.statusError : settingsAgentsOn.statusError
        }
        checking={
          settingsHostLocal ? setup.checking : settingsAgentsOn.checking
        }
        onRecheck={settingsHostLocal ? setup.recheck : settingsAgentsOn.recheck}
        // This PC's picker browses this PC: a host on another computer finds its own.
        onLocateAgent={settingsHostLocal ? setup.locateAgent : undefined}
        onClearAgentOverride={
          settingsHostLocal
            ? launcher.clearAgentPath
            : (backend) => {
                void writeSettingsOn(settingsHost, {
                  backendPaths: { [backend]: null },
                }).then(settingsAgentsOn.recheck);
              }
        }
        onShowWalkthrough={() => void desktop.invoke("walkthrough:open", { step: 1 })}
        roots={kept.scanRoots}
        projectCount={
          settingsHostLocal
            ? (discovery?.projects.length ?? 0)
            : (remoteWork?.discovery?.projects.length ?? 0)
        }
        scanning={
          settingsHostLocal ? launcher.scanning : (remoteWork?.scanning ?? false)
        }
        onAddRoot={launcher.addRoot}
        onAddRootPath={settingsHostLocal ? undefined : addRootOn}
        onRemoveRoot={
          settingsHostLocal
            ? launcher.removeRoot
            : (path) => {
                void bridgeFor(settingsHost)
                  .invoke("roots:remove", { path })
                  .then(
                    () => rescanOn(settingsHost),
                    () => undefined,
                  );
              }
        }
        pinnedProjects={kept.pinnedProjects}
        // The same writer the tree's star goes through, so the two surfaces
        // cannot hold different ideas of what is pinned.
        onUnpinProject={(path) => treeHostActions.onTogglePin(settingsHost, path)}
        appearance={{
          theme: settings?.theme ?? DEFAULT_SETTINGS.theme,
          themeDark: settings?.themeDark ?? DEFAULT_SETTINGS.themeDark,
          themeLight: settings?.themeLight ?? DEFAULT_SETTINGS.themeLight,
          paneGap: settings?.paneGap ?? DEFAULT_SETTINGS.paneGap,
          cornerRadius: settings?.cornerRadius ?? DEFAULT_SETTINGS.cornerRadius,
          density: settings?.density ?? DEFAULT_SETTINGS.density,
          accentColor: settings?.accentColor ?? DEFAULT_SETTINGS.accentColor,
        }}
        onAppearanceChange={writeSettings}
        themes={themes.listing}
        themeState={themes.state}
        onOpenThemesFolder={themes.openFolder}
        onDuplicateTheme={themes.duplicate}
        updateCheck={kept.updateCheck}
        onUpdateCheckChange={(updateCheck) => writeHostSettings({ updateCheck })}
        appVersion={info?.version ?? null}
        // From `app:info` rather than from a check's result: the states that
        // produce no result are exactly the ones where somebody wants this link.
        releasesUrl={info?.releasesUrl ?? null}
        update={check.view}
        updateError={check.error}
        updateChecking={check.checking}
        onCheckForUpdate={check.check}
        onInstallUpdate={check.install}
        onOpenReleases={() => {
          if (info?.releasesUrl !== undefined)
            void desktopOpenExternal(info.releasesUrl);
        }}
        terminal={terminalSettings}
        onTerminalChange={launcher.writeSettings}
        // The stack the terminals are actually running, so the preview well
        // cannot show a font the panes are not using.
        terminalFontStack={terminalFontStack(terminalSettings.terminalFontFamily)}
        terminalShell={kept.terminalShell}
        onTerminalShellChange={(terminalShell) =>
          writeHostSettings({ terminalShell })
        }
        shells={settingsShells}
        onLocateShell={settingsHostLocal ? locateShell : undefined}
        onShellPath={chooseShellPathOn}
        // What the archive on the host Settings shows holds, kept current by
        // that host's `archive:changed`.
        archiveStats={settingsArchiveStats}
        transcriptArchiveMaxBytes={kept.transcriptArchiveMaxBytes}
        // The authored templates, so the built-in Starter row does not make an
        // empty templates folder read as one that has something in it.
        templateCount={
          templates.templates.filter((choice) => !choice.builtIn).length
        }
        templatesDir={templates.templatesDir}
        onManageTemplates={templates.openManager}
        onRevealTemplates={() => launcher.reveal(templates.templatesDir)}
        browserReach={settings?.browserReach ?? DEFAULT_SETTINGS.browserReach}
        onBrowserReachChange={(browserReach) => writeSettings({ browserReach })}
        browserSearch={settings?.browserSearch ?? DEFAULT_SETTINGS.browserSearch}
        onBrowserSearchChange={(browserSearch) =>
          writeSettings({ browserSearch })
        }
        browserMcp={kept.browserMcp}
        onBrowserMcpChange={(browserMcp) => writeHostSettings({ browserMcp })}
        browserMcpLocalOnly={
          settings?.browserMcpLocalOnly ?? DEFAULT_SETTINGS.browserMcpLocalOnly
        }
        onBrowserMcpLocalOnlyChange={(browserMcpLocalOnly) =>
          writeSettings({ browserMcpLocalOnly })
        }
        sessionMcp={kept.sessionMcp}
        onSessionMcpChange={(sessionMcp) => writeHostSettings({ sessionMcp })}
        sessionAgents={kept.sessionAgents}
        onSessionAgentsChange={(sessionAgents) =>
          writeHostSettings({ sessionAgents })
        }
        desktopMcp={kept.desktopMcp}
        onDesktopMcpChange={(desktopMcp) => writeHostSettings({ desktopMcp })}
        agentLimits={{
          agentChildrenPerParent: kept.agentChildrenPerParent,
          agentCommandsPerParent: kept.agentCommandsPerParent,
          agentSessionsPerHost: kept.agentSessionsPerHost,
          agentDepth: kept.agentDepth,
          agentStartsPerParent: kept.agentStartsPerParent,
        }}
        onAgentLimitsChange={(limits) => writeHostSettings(limits)}
        showChildrenInParentTab={
          settings?.showChildrenInParentTab ??
          DEFAULT_SETTINGS.showChildrenInParentTab
        }
        defaultBackend={kept.defaultBackend}
        onDefaultBackendChange={(defaultBackend) =>
          writeHostSettings({ defaultBackend })
        }
        notifyDefault={kept.notifyDefault}
        onNotifyDefaultChange={(notifyDefault) =>
          writeHostSettings({ notifyDefault })
        }
        notifyFromComputer={kept.notifyFromComputer}
        onNotifyFromComputerChange={(notifyFromComputer) =>
          writeHostSettings({ notifyFromComputer })
        }
        onShowChildrenInParentTabChange={(showChildrenInParentTab) =>
          writeSettings({ showChildrenInParentTab })
        }
        showCommandsInParentTab={commandCards}
        onShowCommandsInParentTabChange={(showCommandsInParentTab) =>
          writeSettings({ showCommandsInParentTab })
        }
        restoreWithoutAsking={
          settings?.restoreWithoutAsking ?? DEFAULT_SETTINGS.restoreWithoutAsking
        }
        onRestoreWithoutAskingChange={(restoreWithoutAsking) =>
          writeSettings({ restoreWithoutAsking })
        }
        quitSessions={
          quitEndsSessions(settings ?? DEFAULT_SETTINGS) ? "end" : "keep"
        }
        // Only this PC's entry: a later host's is its own, and Settings keeps it.
        onQuitSessionsChange={(choice) =>
          writeSettings({
            quitSessions: {
              ...(settings ?? DEFAULT_SETTINGS).quitSessions,
              [LOCAL_HOST_KEY]: choice,
            },
          })
        }
        onStopHost={askStopHost}
        hostLogFile={info?.hostLogFile ?? null}
        // Each host's own quit choice, Keep sessions running until set, and where
        // main's link to it stands.
        hosts={remoteHosts.map((host) => ({
          host,
          quit: quitChoice(currentSettings, host.id),
          connection: remoteView[host.id]?.connection ?? null,
          reach: hostReach.get(host.id) ?? null,
          sharing: hostSharing(host.id),
        }))}
        localReach={hostReach.get(LOCAL_HOST_KEY) ?? null}
        localSharing={hostSharing(LOCAL_HOST_KEY)}
        onAddHost={() => setAddingHost(true)}
        // Forgets it on this device with its quit choice; nothing on it ends.
        onRemoveHost={(id) =>
          writeSettings(withoutRemoteHost(currentSettings, id))
        }
        onHostQuitChange={(id, choice) =>
          writeSettings({
            quitSessions: { ...currentSettings.quitSessions, [id]: choice },
          })
        }
        // Main checks, installs and updates floti there, after the yes the
        // window asks for; the window never says what to run.
        hostInstall={hostInstall}
        // The path the desktop installed floti at there, which every line run there
        // starts with from now on.
        onHostInstalled={(id, floti, system) =>
          writeSettings({
            hosts: currentSettings.hosts.map((host) =>
              host.id === id ? { ...host, floti, system } : host,
            ),
          })
        }
        hostUpdateRequest={hostUpdateRequest}
        onReconnectHost={(id) => remoteHostLinks.reconnect(id)}
        localHost={
          localVersions === null
            ? null
            : { versions: localVersions, onRestart: askRestartHost }
        }
        devices={devicesSettings}
        filesWrap={filesWrap}
        onFilesWrapChange={setFilesWrap}
        onTranscriptArchiveMaxBytesChange={(transcriptArchiveMaxBytes) =>
          writeHostSettings({ transcriptArchiveMaxBytes })
        }
      />
    );
  };

  /**
   * A plugin's one tab: its strip of pages, and the page in front under it.
   * Pages behind keep running, parked by `pluginFrames.ts` as a tab behind
   * another does. A page whose tab the plugin no longer declares is not drawn.
   */
  const renderPluginPages = (ref: PluginPagesRef): ReactNode => {
    const plugin = plugins.get(ref.plugin);
    if (plugin === undefined) {
      return pluginState.error === null ? null : (
        <PluginsUnavailable
          reason={pluginState.error}
          className="absolute inset-0"
        />
      );
    }
    const pages = ref.pages.filter(
      (page) => plugin.tabs[page.tab] !== undefined,
    );
    const shown = frontPluginPage({ ...ref, pages });
    const surface = shown === null ? undefined : plugin.tabs[shown.tab];
    const shownId = shown === null ? null : pluginPageId(ref.plugin, shown);
    const holder = findTab(open, paneId(ref));
    const icon = <PluginIcon url={plugin.icon} size={13} />;
    return (
      <div className="absolute inset-0 flex flex-col">
        <PluginPages
          label={`${plugin.name} pages`}
          pages={pages.map((page) => {
            const title = pluginPageTitle(page, plugin);
            const id = pluginPageId(ref.plugin, page);
            const isPreview = id === pagePreviews.get(ref.plugin);
            return {
              id,
              title: truncate(title, 30),
              hint: isPreview
                ? `${title} - ${plugin.name}\n${PREVIEW_HINT}`
                : `${title} - ${plugin.name}`,
              preview: isPreview,
            };
          })}
          activeId={shownId}
          icon={icon}
          focused={holder !== null && holder.group === open.focused}
          onActivate={(id) =>
            commit((current) => activatePluginPage(current, ref.plugin, id))
          }
          onClose={(id) =>
            commit((current) => closePluginPage(current, ref.plugin, id))
          }
          onMove={(id, toIndex) =>
            commit((current) =>
              movePluginPage(current, ref.plugin, id, toIndex),
            )
          }
          onKeep={(id) =>
            setPagePreviews((current) =>
              withoutPreview(current, ref.plugin, id),
            )
          }
        />
        {shown !== null && shownId !== null && surface !== undefined && (
          <PluginFrame
            spec={{
              key: shownId,
              plugin: ref.plugin,
              revision: plugin.revision,
              url: surface.url,
              surface: "tab",
              name: shown.tab,
              params: shown.params,
              title: shown.title ?? surface.title,
            }}
            pluginName={plugin.name}
            onOpenSettings={() => openSettings(pluginSection(plugin.path))}
            className="min-h-0 flex-1"
          />
        )}
      </div>
    );
  };

  /** Whatever a non-session tab shows, in a pane that is `compact` when it shares the width. */
  const renderPage = (ref: PaneRef, compact: boolean): ReactNode => {
    switch (ref.kind) {
      case "project": {
        if (hostOf(ref) !== LOCAL_HOST_KEY) {
          const host = hostOf(ref);
          const project = remoteProjectOf(host, ref.path);
          return project ? (
            <ProjectColumn
              path={project.path}
              host={host}
              hostName={hostName(host)}
              windowsBuild={null}
              heightPct={savedShellHeight}
              onHeightChange={setShellHeight}
            >
              <ProjectPane
                key={paneId(ref)}
                project={project}
                host={hostName(host)}
                onLaunch={(p) => void launchOn(host, p)}
                backends={launchBackendsOn(host)}
                onLaunchOn={(p, backend) => void launchPicked(host, p, backend)}
                onOpenFiles={(p) => openFilesAt(p, host)}
                onSaveAsProfile={(p) => saveAsProfileOn(host, p)}
                launching={launchingPath === project.path}
                launchError={startFailure.textFor(host, project.path)}
              />
            </ProjectColumn>
          ) : null;
        }
        const project = projectsByPath.get(ref.path);
        return project ? renderProject(project) : null;
      }
      case "artifacts":
        return (
          <ArtifactsPane
            kept={artifacts}
            unknownOn={artifactsUnknownOn}
            hostName={hostName}
            onOpen={(host, artifact) => openPane(artifactRef(host, artifact))}
          />
        );
      case "artifact": {
        const on = hostOf(ref);
        const id = paneId(ref);
        return (
          <ArtifactPane
            key={id}
            host={on}
            artifact={ref.artifact}
            kept={artifactOf(ref)}
            picked={pickedVersions.get(id) ?? null}
            away={awayFrom(on)}
            compact={compact}
            onPick={(version) => pickVersion(id, version)}
            routeOf={(version) => askRoute(version, sessionsByHost.get(on) ?? [])}
            onAsk={(artifact, version, route, text, leave) =>
              askForChanges(on, route, askMessage(artifact, version, text), leave)
            }
          />
        );
      }
      case "conversation":
        return (
          <ConversationPane
            key={paneId(ref)}
            tab={ref}
            onResume={(tab, agent) =>
              resumeOnce(tab.sessionId, () =>
                resumeConversation(hostOf(tab), tab.sessionId, agent),
              )
            }
            onShow={showConversation}
            resuming={historyResume.resuming !== null}
            onRename={renameConversation}
            onReveal={revealOn(hostOf(ref))}
            onReadChild={readChild}
            runsNow={conversationRuns}
          />
        );
      case "sessions":
        return (
          <SessionsPane
            sessions={machineSessions.sessions}
            readAtMs={machineSessions.readAtMs}
            records={sessionsById}
            pending={pending}
            profileNames={profileNames}
            resources={machineSessions.resources}
            selectedId={selectedLiveId}
            onSelect={(session) =>
              setSelectedLiveId(session === null ? null : liveSessionId(session))
            }
            // Bringing the terminal forward, or opening one here for a session
            // not open here, is what this pane does *to* a session, besides
            // ending one not open here: the pane is for looking, the tab is
            // for working.
            onOpenSession={openSession}
            notOpenHere={notOpen}
            onEndSession={closeSession}
            onOpenBackground={openBackground}
            onStopBackground={stopBackground}
            onReveal={launcher.reveal}
            onNewSession={openLocalLauncher}
            listError={machineSessions.error}
            onRetry={machineSessions.retry}
            compact={compact}
            remoteHosts={sessionsPaneHosts}
          />
        );
      case "browser": {
        // Without Chromium's sandbox the pane opens nothing, and says how to
        // turn the sandbox on where a page would be.
        if (!browsers.availability.available) {
          return (
            <BrowserOff
              command={browsers.availability.command}
              onCopy={copyCommand}
              onReadMore={() => void desktopOpenExternal(BROWSER_SANDBOX_DOC)}
            />
          );
        }
        const view =
          frontPage === null ? undefined : browserViews.get(frontPage);
        const holder = findTab(open, paneId(ref));
        return (
          <div
            data-browser-tab
            className="flex h-full min-h-0 flex-col"
            // macOS only: Windows and Linux get the buttons as `app-command`,
            // and reading them here too would handle one press twice.
            onMouseUp={
              isMac()
                ? (event) => {
                    const command = mouseButtonBrowserCommand(event.button);
                    if (command === null || frontPage === null) return;
                    event.preventDefault();
                    runBrowserCommand(frontPage, command);
                  }
                : undefined
            }
          >
            <BrowserPages
              pages={browsers.pages.flatMap((id) => {
                const page = browserViews.get(id);
                return page === undefined
                  ? []
                  : [{ ...page, icon: browsers.icons.get(id) ?? null }];
              })}
              activeId={frontPage}
              focused={holder !== null && holder.group === open.focused}
              onActivate={browsers.activate}
              onClose={browsers.close}
              onMove={browsers.move}
              onNew={() => openBrowser({ project: null, focusAddress: true })}
            />
            {view === undefined && (
              <div className="min-h-0 flex-1">
                <BrowserEmpty
                  onOpen={() =>
                    openBrowser({ project: null, focusAddress: true })
                  }
                />
              </div>
            )}
            {view !== undefined && (
              <div className="min-h-0 flex-1">
                <BrowserPane
                  // Keyed on the page, so switching between two pages rebuilds
                  // the bar rather than leaving one page's address in the
                  // other's box.
                  key={view.id}
                  state={view}
                  entries={browsers.entries.get(view.id) ?? EMPTY_CONSOLE}
                  onSuggest={browsers.suggest}
                  onForget={browsers.forget}
                  onClearHistory={browsers.clearHistory}
                  focusRequest={
                    browserFocus?.page === view.id ? browserFocus.what : null
                  }
                  onFocusRequestDone={browserFocusDone}
                  searchEngine={browserSearchName(
                    settings?.browserSearch ?? DEFAULT_SETTINGS.browserSearch,
                  )}
                  still={browsers.stills.get(view.id) ?? null}
                  canShare={settings?.browserMcp ?? DEFAULT_SETTINGS.browserMcp}
                  onShareTargets={browsers.shareTargets}
                  onShare={(session) => browsers.share(view.id, session)}
                  onBounds={(rect) => browsers.sendBounds(view.id, rect, true)}
                  onNavigate={(input) => browsers.navigate(view.id, input)}
                  onBack={() => browsers.back(view.id)}
                  onForward={() => browsers.forward(view.id)}
                  onReload={(hard) => browsers.reload(view.id, hard)}
                  onStop={() => browsers.stop(view.id)}
                  onDevTools={() => browsers.devtools(view.id)}
                  onOpenExternal={(url) => void desktopOpenExternal(url)}
                  onFind={(query, forward) =>
                    browsers.find(view.id, query, forward)
                  }
                  onStopFind={() => browsers.stopFind(view.id)}
                  onZoom={(level) => browsers.zoom(view.id, level)}
                  onClearStorage={() => browsers.clearStorage(view.id)}
                  onEvaluate={(source) => browsers.evaluate(view.id, source)}
                  consoleOpen={consolePages.has(view.id)}
                  onToggleConsole={() => toggleConsole(view.id)}
                  // The bar's menus and suggestions hang over the page, drawn
                  // in the menu layer above it: nothing stands down for them.
                  layer={browsers.menuLayer}
                />
              </div>
            )}
          </div>
        );
      }
      case "agent":
      case "agent-draft":
        return renderAgent(ref);
      case "settings":
        return renderSettings();
      case "plugin": {
        const on = hostOf(ref);
        const plugin = pluginsOn(on).get(ref.plugin);
        const surface = plugin?.tabs[ref.tab];
        const unread = pluginsUnreadOn(on);
        if (plugin === undefined && unread !== null) {
          return (
            <PluginsUnavailable reason={unread} className="absolute inset-0" />
          );
        }
        if (plugin === undefined || surface === undefined) return null;
        return (
          <PluginFrame
            spec={{
              key: pluginTabKey(ref),
              plugin: ref.plugin,
              ...(on === LOCAL_HOST_KEY ? {} : { host: on }),
              revision: plugin.revision,
              url: surface.url,
              surface: "tab",
              name: ref.tab,
              params: ref.params,
              title: ref.title ?? surface.title,
            }}
            pluginName={plugin.name}
            onOpenSettings={() => openPluginSettings(on, plugin.path)}
            className="absolute inset-0"
          />
        );
      }
      case "plugin-pages":
        return renderPluginPages(ref);
      case "restore":
        if (restoreOffer === null && restoreUnread === null)
          // Kept only while it waits for the host; it fills in once it answers.
          return (
            <RestoreWaitingPane
              hostName={LOCAL_HOST_NAME}
              onNotNow={() =>
                commit((current) => closeTab(current, "restore"))
              }
            />
          );
        if (restoreOffer === null)
          return restoreUnread === null ? null : (
            <RestoreUnreadPane
              lostWith={LOCAL_HOST_NAME}
              message={restoreUnread}
              retrying={restoreState.retrying}
              onTryAgain={retryRestore}
              // Not now keeps it at the top of History, where Try again is too.
              onNotNow={() =>
                commit((current) => closeTab(current, "restore"))
              }
            />
          );
        return (
          <RestorePane
            // Opened again with what a lost tab asked for ticked.
            key={restoreChosen === null ? "every" : restoreChosen.join(",")}
            {...(restoreChosen === null ? {} : { preselected: restoreChosen })}
            lostWith={LOCAL_HOST_NAME}
            offer={restoreOffer}
            withoutAsking={
              settings?.restoreWithoutAsking ??
              DEFAULT_SETTINGS.restoreWithoutAsking
            }
            onWithoutAskingChange={(restoreWithoutAsking) =>
              writeSettings({ restoreWithoutAsking })
            }
            busy={restoreState.busy}
            onResume={(picks) => void resumeLost(picks)}
            onNotNow={notNow}
            now={now}
          />
        );
      case "session":
      case "terminal":
      case "file":
        // None is a page: a session or a terminal tab is its terminal and a
        // file its view, all drawn edge to edge by `renderGroup`.
        return null;
    }
  };

  /**
   * A file tab's view: the code on the pane itself, no page gutter around it -
   * or, for a note or an artifact, the document, with the code as its Source.
   */
  const renderFile = (ref: FileRef): JSX.Element => {
    const on = hostOf(ref);
    const key = fileKey(ref.path, on);
    const state = files.tabs.get(key);
    const reveal = fileReveals.get(key) ?? null;
    const code = (
      <FileView
        key={paneId(ref)}
        view={state?.view ?? null}
        error={state?.error ?? null}
        wrap={filesWrap}
        onWrapChange={setFilesWrap}
        reveal={reveal}
        onHighlight={desktopHighlight}
        onCaretChange={(caret) => fileCarets.current.set(key, caret.line)}
        onReveal={revealOn(on)}
        onOpenInEditor={
          // VS Code is this PC's: a file on another host has no editor here.
          files.editor === null || on !== LOCAL_HOST_KEY
            ? null
            : () => openInEditor(ref.path, fileCarets.current.get(key) ?? null)
        }
      />
    );
    const kind = documentKind(ref.path);
    if (kind === null) return code;
    return (
      <DocumentTab
        key={paneId(ref)}
        host={on}
        scopePath={scopeOf(ref)}
        path={ref.path}
        kind={kind}
        mode={docModes.get(key) ?? "preview"}
        source={code}
        highlight={reveal?.term ?? null}
        draftKey={key}
        readOnly={state?.view?.readOnly}
        onDirtyChange={(dirty) => markDocDirty(key, dirty)}
        onHighlight={desktopHighlight}
        // A wikilink opens beside it as a kept tab, in the same project.
        onOpenPath={(path) => openFileAt(ref.root, path, true, undefined, on)}
        onOpenExternal={openLink}
      />
    );
  };

  // ---------------------------------------------------------------------------
  // The frame
  // ---------------------------------------------------------------------------

  /**
   * The children a session tab holds in its family view, each with what it is
   * doing and for how long. Only this PC's sessions have a registry record to
   * say how long.
   */
  const kidsOf = (ref: { id: number; host?: string }): FamilyKid[] => {
    const host = ref.host ?? LOCAL_HOST_KEY;
    return (heldFamilies.get(host)?.get(ref.id) ?? []).flatMap((member) => {
      const there = sessionAt({ id: member.id, host });
      if (there === null) return [];
      return [
        {
          session: there.record,
          state: there.indicator,
          progress: there.progress,
          since:
            host === LOCAL_HOST_KEY
              ? (liveByHostSessionId.get(member.id)?.statusSinceMs ?? null)
              : null,
        },
      ];
    });
  };

  /** One pane, by its group's id: its strip, its crumb, its sessions' terminals, its front page and its drop zones. */
  const renderGroup = (id: number): JSX.Element | null => {
    const index = open.groups.findIndex((candidate) => candidate.id === id);
    const group = open.groups[index];
    if (group === undefined) return null;
    const groupFront = activeRef(group);
    const groupFrontId = groupFront === null ? null : paneId(groupFront);
    const attention = group.tabs.some((ref) =>
      ref.kind === "terminal"
        ? terminalState(terminalOfTab(ref, plainTerminals)) === "waiting"
        : ref.kind === "session" && sessionAt(ref)?.indicator === "waiting",
    );
    const single = open.groups.length === 1;
    return (
      <PaneGroup
        index={index}
        id={id}
        focused={id === open.focused}
        attention={attention}
        bodyRef={(element) => {
          if (element === null) bodyRefs.current.delete(id);
          else bodyRefs.current.set(id, element);
        }}
        onFocus={() => commit((current) => focusGroup(current, id))}
        drop={
          <PaneDrop
            active={draggingTab !== null}
            allows={(zone) => dropAllows(group, zone)}
            onDrop={(tab, zone) => dropTab(tab, id, zone)}
          />
        }
        strip={
          <TabBar
            tabs={group.tabs.flatMap(tabFor)}
            activeId={groupFrontId}
            focused={id === open.focused}
            onActivate={(id) => {
              commit((current) => activateTab(current, id));
              const ref = group.tabs.find((tab) => paneId(tab) === id);
              if (ref !== undefined) bringSidebarFor(ref);
            }}
            onClose={closeAny}
            onMove={(tab, toIndex) =>
              commit((current) => moveTab(current, tab, id, toIndex))
            }
            onRename={(tab, label) => {
              const ref = sessionTabRef(tab);
              if (ref === null) return;
              if (ref.host === LOCAL_HOST_KEY)
                void sessionState.rename(ref.id, label);
              else
                void bridgeFor(ref.host)
                  .invoke("session:rename", { id: ref.id, label })
                  .then((record) => adoptThere(ref.host, record));
            }}
            onKeep={keepTab}
            menuFor={tabMenuFor}
            onMenu={onTabMenu}
            onDragging={onTabDragging}
            onNewTab={(button) => toggleNewTab(id, button)}
            newTabOpen={newTab?.group === id}
            actions={
              <>
                {groupFront?.kind === "file" && (
                  <FileActions
                    path={groupFront.path}
                    onOpenInEditor={
                      files.editor === null ||
                      hostOf(groupFront) !== LOCAL_HOST_KEY
                        ? null
                        : () =>
                            openInEditor(
                              groupFront.path,
                              fileCarets.current.get(
                                fileKey(groupFront.path),
                              ) ?? null,
                            )
                    }
                    onReveal={revealOn(hostOf(groupFront))}
                    onCopyPath={copyPath}
                  />
                )}
                <PaneActions
                  split={
                    single ? (group.tabs.length > 1 ? "new" : null) : "other"
                  }
                  maximized={shownMax === id}
                  canMaximize={group.tabs.length > 0}
                  canClose={!single}
                  onSplit={() => {
                    commit((current) => sendBeside(focusGroup(current, id)));
                    setMaximized(null);
                  }}
                  onMaximize={() => {
                    commit((current) => focusGroup(current, id));
                    setMaximized((current) => (current === id ? null : id));
                  }}
                  onClose={() => {
                    commit((current) => closeGroup(current, id));
                    setMaximized(null);
                  }}
                />
              </>
            }
          />
        }
        crumb={crumbFor(groupFront)}
      >
        {/* Every terminal in the pane stays mounted and only the front one is
            shown. The terminal itself lives in terminals.ts and outlives any
            render, but a pane that is not mounted has nowhere to put it. */}
        {group.tabs.map((ref) => {
          if (ref.kind === "terminal") {
            const isFront = groupFrontId === paneId(ref);
            return (
              <div
                key={paneId(ref)}
                className={cn("absolute inset-0", isFront ? "block" : "hidden")}
                aria-hidden={!isFront}
              >
                <TerminalTabPane
                  id={ref.id}
                  path={ref.path}
                  pterm={ref.pterm}
                  startedAtMs={ref.startedAtMs}
                  onOpened={terminalOpened}
                  active={isFront}
                  windowsBuild={
                    hostOf(ref) === LOCAL_HOST_KEY
                      ? (info?.windowsBuild ?? null)
                      : null
                  }
                  {...(hostOf(ref) === LOCAL_HOST_KEY
                    ? {}
                    : { host: hostOf(ref), hostName: hostName(hostOf(ref)) })}
                  hostLost={hostAway(hostOf(ref)) ?? undefined}
                />
              </div>
            );
          }
          if (ref.kind !== "session") return null;
          if (hostOf(ref) !== LOCAL_HOST_KEY) {
            const there = remoteSessionOf(hostOf(ref), ref.id);
            if (!there) return null;
            const remoteFront = groupFrontId === paneId(ref);
            // A host that dropped keeps its tab's last screen, dimmed with input
            // off under a banner; the session is still running there, and the
            // terminal reattaches once it is back.
            return (
              <FamilyTab
                key={paneId(ref)}
                tab={paneId(ref)}
                host={hostOf(ref)}
                front={remoteFront}
                own={there}
                kids={kidsOf(ref)}
                family={familyOf(open, paneId(ref))}
                commandCards={commandCards}
                now={now}
                windowsBuild={info?.windowsBuild ?? null}
                hostLost={hostAway(hostOf(ref)) ?? undefined}
                arrange={commit}
                onStop={(id) => stopChild(hostOf(ref), id)}
                parent={
                  <TerminalPane
                    session={there}
                    host={hostOf(ref)}
                    active={remoteFront}
                    windowsBuild={info?.windowsBuild ?? null}
                    onClose={(id) => closeRemoteSession(hostOf(ref), id)}
                    {...resumeOf(hostOf(ref), there)}
                    hostLost={hostAway(hostOf(ref)) ?? undefined}
                  />
                }
              />
            );
          }
          const session = sessionsById.get(ref.id);
          if (!session) return null;
          const isFront = groupFrontId === paneId(ref);
          return (
            <FamilyTab
              key={paneId(ref)}
              tab={paneId(ref)}
              host={LOCAL_HOST_KEY}
              front={isFront}
              own={session}
              kids={kidsOf(ref)}
              family={familyOf(open, paneId(ref))}
              commandCards={commandCards}
              now={now}
              windowsBuild={info?.windowsBuild ?? null}
              hostGone={hostLink.lost !== null}
              arrange={commit}
              onStop={(id) => stopChild(LOCAL_HOST_KEY, id)}
              parent={
                <TerminalPane
                  session={session}
                  active={isFront}
                  windowsBuild={info?.windowsBuild ?? null}
                  onClose={closeSession}
                  {...resumeOf(LOCAL_HOST_KEY, session)}
                  hostGone={hostLink.lost !== null}
                  {...(session.status === "lost"
                    ? {
                        lost: {
                          hostName: LOCAL_HOST_NAME,
                          restoreReady:
                            hostLink.lost === null &&
                            (restoreOffer?.sessions.some(
                              (each) =>
                                each.id === session.id &&
                                each.blocked === null,
                            ) ??
                              false),
                          onRestore: () => restoreSession(session.id),
                        },
                      }
                    : {})}
                />
              }
            />
          );
        })}
        {groupFront?.kind === "file" && (
          <div className="absolute inset-0">{renderFile(groupFront)}</div>
        )}
        {groupFront !== null &&
          groupFront.kind !== "session" &&
          groupFront.kind !== "terminal" &&
          groupFront.kind !== "file" && (
            // On the pane itself: the pane is the island, and a page says what it
            // has in sections with hairlines rather than islands of its own.
            <div className="absolute inset-0">
              {renderPage(groupFront, narrow.has(id))}
            </div>
          )}
      </PaneGroup>
    );
  };

  // A fact about the machine that qualifies the whole window: the host's
  // default agent (its first, Claude Code) is missing, or it is a version
  // outside what this build was measured against.
  const defaultAgent = setup.agents?.[0] ?? null;
  const bannerKind = setup.bannerDismissed ? null : agentBanner(defaultAgent);

  const toggleView = (view: SidebarView): void => {
    if (sidebarShown && sidebarView === view) {
      setSidebarHidden(true);
      return;
    }
    setSidebarView(view);
    setSidebarHidden(false);
    setMaximized(null);
  };

  /** A plugin's rail panel, brought up - never put away, as pressing its icon again would. */
  const showPluginPanel = (id: string): void => {
    setSidebarView(pluginRailId(id));
    setSidebarHidden(false);
    setMaximized(null);
  };

  /**
   * Every plugin with a rail icon: this PC's, then each connected host's in
   * the order the hosts were added, each by the sidebar view it opens.
   */
  const railPluginEntries = [LOCAL_HOST_KEY, ...connectedHostIds].flatMap(
    (host) =>
      [...pluginsOn(host).entries()].flatMap(([id, plugin]) =>
        plugin.rail === null
          ? []
          : [
              {
                host,
                id,
                plugin,
                rail: plugin.rail,
                view: railViewOf(host, id),
              },
            ],
      ),
  );

  /** The plugin panel the sidebar is showing, when it is showing one, on its host. */
  const sidebarPanel = (() => {
    if (!sidebarView.startsWith("plugin:")) return null;
    const entry = railPluginEntries.find(
      (candidate) => candidate.view === sidebarView,
    );
    if (entry === undefined) return null;
    const { host, id, plugin } = entry;
    const spec = railPanelSpec(id, plugin, host);
    if (spec === null) return null;
    return {
      spec,
      host,
      name: plugin.name,
      path: plugin.path,
      actions: plugin.panels[spec.name]?.actions ?? [],
    };
  })();

  /** Each plugin's status item; pressing one opens its panel, or its Settings page when it has none. */
  const statusPlugins: StatusPluginItem[] = [...plugins.entries()].flatMap(
    ([id, plugin]) =>
      plugin.status === null
        ? []
        : [
            {
              id,
              name: plugin.name,
              text: plugin.status.text,
              tone: plugin.status.tone ?? "neutral",
              tooltip: plugin.status.tooltip ?? null,
              onSelect: () =>
                plugin.rail !== null
                  ? showPluginPanel(id)
                  : openSettings(pluginSection(plugin.path)),
            },
          ],
  );

  const paletteCommands: PaletteCommand[] = [
    // Floti's own: a key with no slash, which no plugin's has.
    {
      key: HISTORY_COMMAND,
      title: "History",
      source: "Ctrl+H",
      icon: <HistoryIcon width={13} height={13} />,
    },
    {
      key: REDRAW_COMMAND,
      title: "Redraw terminal",
      source: "Floti",
      icon: <RefreshIcon width={13} height={13} />,
    },
    ...[...plugins.entries()].flatMap(([id, plugin]) =>
      plugin.commands.map((command) => ({
        key: `${id}/${command.id}`,
        title: command.title,
        source: plugin.name,
        icon: <PluginIcon url={plugin.icon} size={13} />,
      })),
    ),
  ];

  /**
   * A command chosen in the palette. One with a tab opens it; one without is
   * an event for the plugin's background page when it has one, and otherwise
   * for its rail panel, which comes up to take it.
   */
  const runPluginCommand = (key: string): void => {
    setPaletteOpen(false);
    if (key === HISTORY_COMMAND) {
      openHistory();
      return;
    }
    // A user's way back when the terminals draw the wrong glyphs and nothing
    // Floti watches for spoiled them (`repaintTerminals`).
    if (key === REDRAW_COMMAND) {
      repaintTerminals();
      return;
    }
    const slash = key.indexOf("/");
    const id = key.slice(0, slash);
    const plugin = plugins.get(id);
    const command = plugin?.commands.find(
      (candidate) => candidate.id === key.slice(slash + 1),
    );
    if (plugin === undefined || command === undefined) return;
    if (command.tab !== null) {
      openPluginTab(id, command.tab, {}, null, false);
      return;
    }
    if (plugin.background !== null) {
      void desktop.invoke("plugins:command", { plugin: id, id: command.id });
      return;
    }
    const spec = railPanelSpec(id, plugin);
    if (spec === null) return;
    showPluginPanel(id);
    queueToPluginFrame(spec, "command", { id: command.id });
  };

  /** The plugins a secret asked for may be shared with: those on the asking plugin's host. */
  const secretChoices = secretChoicesOn(
    secretAsk?.host ?? LOCAL_HOST_KEY,
    pluginsOn,
  );

  const inFront = (...kinds: PaneRef["kind"][]): boolean =>
    front !== null && kinds.includes(front.kind);
  const page = (
    id: string,
    label: string,
    icon: JSX.Element,
    onSelect: () => void,
    current: boolean,
    hook: `data-${string}`,
  ): RailItem => ({
    id,
    label,
    icon,
    kind: "page",
    current,
    onSelect,
    hooks: { [hook]: true } as Record<`data-${string}`, boolean>,
  });

  const railHidden = settings?.railHidden ?? DEFAULT_SETTINGS.railHidden;
  /** A tick in the rail's right-click menu: hidden, or back where it was. */
  const toggleRailItem = (id: string): void => {
    const known: RailItemId | undefined =
      RAIL_DESTINATIONS.find((destination) => destination === id) ??
      (isPluginRailId(id) ? id : undefined);
    if (known === undefined) return;
    const hiding = !railHidden.includes(known);
    writeSettings({
      railHidden: hiding
        ? [...railHidden, known]
        : railHidden.filter((item) => item !== known),
    });
    // Hiding the view the sidebar is showing puts the sidebar away with it.
    if (hiding && sidebarShown && sidebarView === known) setSidebarHidden(true);
  };

  // Plugins with a rail icon, in a group of their own under a rule: each opens
  // its panel in the sidebar, the way Sessions and Files do.
  // Another host's say which host in their hover text.
  const pluginRailItems = railPluginEntries.map(
    ({ host, id, plugin, rail, view }): RailItem => ({
      id: view,
      label:
        host === LOCAL_HOST_KEY
          ? rail.title
          : `${rail.title} · ${hostName(host)}`,
      icon: <PluginIcon url={plugin.icon} size={RAIL_ICON.width} />,
      kind: "view",
      current: sidebarShown && sidebarView === view,
      badge: plugin.badge,
      onSelect: () => toggleView(view),
      hooks:
        host === LOCAL_HOST_KEY
          ? { "data-open-plugin": id }
          : { "data-open-plugin": id, "data-plugin-host": host },
    }),
  );
  const railPlugins = pluginRailItems.length === 0 ? [] : [pluginRailItems];

  // Ordered by how often each is reached for (DESIGN.md "The rail"): the
  // daily three - sessions, profiles and history - then the rest under a rule.
  const rail = (
    <Rail
      hidden={new Set<string>(railHidden)}
      onToggleHidden={toggleRailItem}
      groups={[
        [
          ...viewRailItems({
            shown: sidebarShown ? sidebarView : null,
            waiting: statusCounts.waiting > 0,
            onToggle: toggleView,
          }),
        ],
        [
          {
            id: "files",
            label: "Files",
            icon: <DocIcon {...RAIL_ICON} />,
            kind: "view",
            current: sidebarShown && sidebarView === "files",
            onSelect: () => toggleView("files"),
            hooks: { "data-open-files": true },
          },
          page(
            "artifacts",
            "Artifacts",
            <ArtifactIcon {...RAIL_ICON} />,
            showArtifacts,
            inFront("artifacts", "artifact"),
            "data-open-artifacts",
          ),
          page(
            "browser",
            "Browser",
            <GlobeIcon {...RAIL_ICON} />,
            showBrowser,
            inFront("browser"),
            "data-open-browser",
          ),
        ],
        ...railPlugins,
      ]}
      footer={[
        {
          id: "settings",
          label: "Settings",
          icon: <GearIcon {...RAIL_ICON} />,
          kind: "view",
          // A view, because its sections are: the sidebar lists them and the
          // pane shows the one picked. Pressed again it puts the sidebar away
          // and leaves the page open, as every view does.
          current: sidebarShown && sidebarView === "settings",
          hideable: false,
          onSelect: () =>
            sidebarShown && sidebarView === "settings"
              ? setSidebarHidden(true)
              : openSettings(),
          hooks: { "data-open-settings": true },
        },
      ]}
    />
  );

  const sidebar = !sidebarShown ? null : (
    <>
      <div
        className={cn("flex h-full", sidebarView !== "sessions" && "hidden")}
      >
        <Sidebar
          title="Sessions"
          actions={
            <>
              <SidebarAction
                label={`New session (${shortcutLabel("N")})`}
                onClick={openLauncher}
                data-new-session
              >
                <PlusIcon width={16} height={16} />
              </SidebarAction>
              <SidebarAction
                label="Rescan all folders"
                onClick={launcher.rescan}
                disabled={launcher.scanning}
              >
                <RefreshIcon
                  width={16}
                  height={16}
                  className={cn(launcher.scanning && "animate-spin")}
                />
              </SidebarAction>
              <SidebarAction
                label="Create a new workspace"
                onClick={() => setup.openDialog("new")}
                data-create-workspace
              >
                <WorkspaceIcon width={16} height={16} />
              </SidebarAction>
              <SidebarAction
                label="Add a folder to scan"
                onClick={launcher.addRoot}
                data-add-root
              >
                <FolderPlusIcon width={16} height={16} />
              </SidebarAction>
            </>
          }
          footer={
            <button
              type="button"
              data-open-sessions
              onClick={openSessions}
              title="Every session running on this PC"
              aria-current={inFront("sessions") ? "true" : undefined}
              className={cn(
                "flex h-7 w-full items-center gap-2 rounded-raised px-2 text-left text-secondary transition-colors",
                inFront("sessions")
                  ? "bg-chosen text-fg hover:bg-chosen-hover"
                  : "text-fg-muted hover:bg-fill-faint hover:text-fg active:bg-fill",
              )}
            >
              <TerminalIcon width={14} height={14} className="shrink-0" />
              <span className="min-w-0 truncate">{sessionsSummaryLine}</span>
            </button>
          }
        >
          <SessionTree
            discovery={discovery}
            scanning={launcher.scanning}
            scanError={launcher.scanError}
            sessionsListed={sessionsListed}
            sessionsListError={sessionState.listError}
            localHostUpdating={localHostUpdating}
            localHostWaiting={localHostWaiting}
            localHostStarting={startupTreeStep(localStep)}
            onRelistSessions={sessionState.relist}
            selectedPath={
              walkthroughShown && settings?.walkthrough?.workspace != null
                ? settings.walkthrough.workspace
                : front?.kind === "project"
                  ? front.path
                  : walkthroughHome.selected
            }
            pinnedPaths={
              settings?.pinnedProjects ?? DEFAULT_SETTINGS.pinnedProjects
            }
            onTogglePin={togglePin}
            sessionsByPath={tree.byPath}
            elsewhere={tree.elsewhere}
            onSelect={openProject}
            onLaunch={(project) => void launch(project)}
            launchBackends={launchBackendsOn(LOCAL_HOST_KEY)}
            onLaunchOn={(project, backend) =>
              void launchPicked(LOCAL_HOST_KEY, project, backend)
            }
            launchingPath={launchingPath}
            onOpenSession={openTreeSession}
            onNewSession={openLocalLauncher}
            reveal={treeReveal}
            hostActions={treeHostActions}
            localName={LOCAL_HOST_LABEL}
            localKey={LOCAL_HOST_KEY}
            noticeActions={noticeActions}
            peekingRow={
              peek.target === null || peek.target.anchor.kind !== "row"
                ? null
                : paneId(sessionRef(peek.target.id, peek.target.host))
            }
            {...sessionTreeHostProps({
              hosts: treeHosts,
              onAddHost: () => setAddingHost(true),
            })}
          />
        </Sidebar>
      </div>
      {/* The tree stays mounted while it is out of sight, so what is folded and
          what the filter holds survive a look at the profiles. The profile list
          is mounted only while it is the view: its rows are titled buttons
          inside the sidebar, and kept hidden in the DOM they would be counted
          by every `aside button[title]` that means "a project row". */}
      {sidebarView === "files" && (
        <Sidebar
          title="Files"
          scope={
            <FilesRootPicker
              roots={files.roots}
              value={files.root}
              onChange={files.setRoot}
              hostChoice={hostChoiceFor("files")}
            />
          }
          actions={
            files.root === null ? undefined : (
              <>
                {files.host === LOCAL_HOST_KEY && (
                  <SidebarAction
                    label={`Show project in ${fileManagerName()}`}
                    onClick={() => {
                      if (files.root !== null) launcher.reveal(files.root);
                    }}
                  >
                    <FolderIcon width={13} height={13} />
                  </SidebarAction>
                )}
                {files.editor !== null && files.host === LOCAL_HOST_KEY && (
                  <SidebarAction
                    label="Open project in VS Code"
                    onClick={() => {
                      if (files.root !== null) openInEditor(files.root, null);
                    }}
                  >
                    <CodeIcon width={13} height={13} />
                  </SidebarAction>
                )}
              </>
            )
          }
          footer={
            files.status !== null &&
            (files.status.repo === null || files.status.files === null) ? (
              <FilesStatusNote status={files.status} />
            ) : undefined
          }
        >
          {files.rootsError !== null && (
            <p
              data-files-roots-error
              role="alert"
              className="px-3.5 py-2 text-secondary text-danger"
            >
              {files.rootsError}
            </p>
          )}
          {files.root === null ? (
            files.rootsError === null && (
              <FilesEmpty
                roots={files.rootsListed ? files.roots : null}
                onNewWorkspace={() => setup.openDialog("new", files.host)}
              />
            )
          ) : (
            <FilesTree
              rootLabel={folderName(files.root)}
              dirs={files.dirs}
              expanded={files.expanded}
              loading={files.loadingDirs}
              status={files.status}
              selectedPath={
                front?.kind === "file" && hostOf(front) === files.host
                  ? front.path
                  : null
              }
              {...(filesRevealSeq === undefined
                ? {}
                : { revealSeq: filesRevealSeq })}
              onToggleDir={files.toggleDir}
              onOpen={(path, keep) => {
                if (files.root !== null)
                  openFileAt(files.root, path, keep, undefined, files.host);
              }}
              onReveal={revealOn(files.host)}
              onCopyPath={copyPath}
              onOpenInEditor={
                files.editor === null || files.host !== LOCAL_HOST_KEY
                  ? null
                  : (path) => openInEditor(path, null)
              }
              onGoToFile={openQuickOpen}
            />
          )}
        </Sidebar>
      )}
      {sidebarView === "settings" && (
        <Sidebar title="Settings">
          <SettingsSections
            current={settingsSection}
            host={{
              name: hostName(settingsHost),
              choice: hostChoiceFor("settings"),
            }}
            plugins={(shownPluginState.list ?? []).map((plugin) => ({
              path: plugin.path,
              name: plugin.name,
              state: !plugin.enabled
                ? "off"
                : plugin.error !== null
                  ? "error"
                  : "on",
            }))}
            onSelect={(section) => {
              setSettingsSection(section);
              openPane({ kind: "settings" });
            }}
          />
        </Sidebar>
      )}
      {sidebarView === "agents" && (
        <Sidebar
          title="Roles"
          scope={
            hostChoiceFor("agents") === undefined ? undefined : (
              <HostSwitch surface="Roles" {...hostChoiceFor("agents")} />
            )
          }
          actions={
            <NewAgentButton
              agents={agentList.listing?.agents.map((agent) => agent.name) ?? []}
              disabled={
                agentList.listing === null ||
                agentList.listing.readOnly !== null
              }
              onBlank={() => newAgent(null)}
              onCopy={(name) => newAgent(name)}
            />
          }
        >
          <AgentList
            listing={agentList.listing}
            error={agentList.addError ?? agentList.error}
            hostName={hostName(agentsHost)}
            remote={agentsHost !== LOCAL_HOST_KEY}
            selected={
              front?.kind === "agent" && hostOf(front) === agentsHost
                ? front.name
                : null
            }
            onOpen={(name) => openPane(agentRefOn(name, agentsHost))}
            onAdd={agentList.addShipped}
            onNew={() => newAgent(null)}
          />
        </Sidebar>
      )}
      {sidebarView === "profiles" && (
        <Sidebar
          title="Profiles"
          actions={
            <>
              <SidebarAction
                label="Import a profile"
                onClick={() => void profileState.importProfile()}
              >
                <ImportIcon width={13} height={13} />
              </SidebarAction>
              <SidebarAction
                label="New profile"
                onClick={() => {
                  setSaveProblems([]);
                  setEditing(blankProfile(discovery?.roots[0] ?? "", ""));
                }}
              >
                <PlusIcon width={13} height={13} />
              </SidebarAction>
            </>
          }
        >
          <ProfileList
            profiles={profileState.profiles}
            workspaces={discovery?.workspaces ?? []}
            launchingIds={profileState.launching}
            onLaunch={(profile) => void launchProfile(profile)}
            onEdit={(profile) => {
              setSaveProblems([]);
              setEditing(profile);
            }}
            onDelete={deleteProfile}
            onExport={(profile) => void profileState.exportProfile(profile.id)}
            onTogglePin={(profile) => void profileState.togglePin(profile)}
            onReorder={(ids) => void profileState.reorder(ids)}
            onNew={() => {
              setSaveProblems([]);
              setEditing(blankProfile(discovery?.roots[0] ?? "", ""));
            }}
            {...(listedHosts.length === 0
              ? {}
              : {
                  host: {
                    id: LOCAL_HOST_KEY,
                    name: LOCAL_HOST_LABEL,
                    remote: false,
                    connected: true,
                    onNew: () => {
                      setSaveProblems([]);
                      setEditing(blankProfile(discovery?.roots[0] ?? "", ""));
                    },
                  },
                })}
          />
          {listedHosts.map((host) => {
            const scanned = hostWork.byHost.get(host.id)?.discovery ?? null;
            return (
              <HostProfiles
                key={host.id}
                host={host.id}
                name={host.name}
                request={
                  profileRequest?.host === host.id ? profileRequest : null
                }
                connected={connectedHostIds.includes(host.id)}
                projects={scanned?.projects ?? EMPTY_PROJECTS}
                workspaces={scanned?.workspaces ?? []}
                blank={blankProfile}
                paneSize={() => bodyRefs.current.get(open.focused) ?? null}
                onLaunched={(record) => {
                  adoptThere(host.id, record);
                  placeSession(record.id, false, undefined, host.id);
                }}
              />
            );
          })}
        </Sidebar>
      )}
      {sidebarPanel === null &&
        sidebarView.startsWith("plugin:") &&
        pluginState.error !== null && (
          <Sidebar title="Plugin">
            <PluginsUnavailable
              reason={pluginState.error}
              className="min-h-0 flex-1"
            />
          </Sidebar>
        )}
      {sidebarPanel !== null && (
        <Sidebar
          title={sidebarPanel.spec.title}
          actions={
            sidebarPanel.actions.length === 0 ? undefined : (
              <>
                {sidebarPanel.actions.map((action) => {
                  const Glyph = PANEL_ACTION_ICON[action.icon];
                  return (
                    <SidebarAction
                      key={action.id}
                      label={action.title}
                      onClick={() =>
                        emitToPluginFrame(sidebarPanel.spec.key, "action", {
                          id: action.id,
                        })
                      }
                    >
                      <Glyph width={13} height={13} />
                    </SidebarAction>
                  );
                })}
              </>
            )
          }
        >
          <PluginFrame
            spec={sidebarPanel.spec}
            pluginName={sidebarPanel.name}
            onOpenSettings={() =>
              openPluginSettings(sidebarPanel.host, sidebarPanel.path)
            }
            className="min-h-0 flex-1"
          />
        </Sidebar>
      )}
    </>
  );

  /** The start-up steps, or a wait for a host that cannot be used, in place of the panes (`startupView`). */
  const startup = startupView(localStep, {
    layoutArrived: settingsLoaded,
    layoutEmpty: empty,
    hostUnusable: localHostWaiting,
  });

  /**
   * One line over the panes, for what a launch composed and anything that went
   * wrong doing it, first failure first. A launcher error is said in the
   * launcher while it is open; this is for a launch with nowhere else to say it
   * - a new workspace's first session, a profile from the sidebar.
   */
  const treeLaunch: TreeLaunchFailure | null = startFailure.failure;
  const frontGroup = groupById(open, open.focused);
  const treeNotice = treeLaunchNotice(
    treeLaunch,
    frontGroup === undefined ? null : activeRef(frontGroup),
    hostName,
  );
  const dismissTreeLaunch = startFailure.dismiss;
  const toast: { text: string; failed: boolean; dismiss: () => void } | null =
    browsers.error !== null
      ? { text: browsers.error, failed: true, dismiss: browsers.dismissError }
      : stopHostError !== null
        ? {
            text: stopHostError,
            failed: true,
            dismiss: () => setStopHostError(null),
          }
        : menuError !== null
          ? {
              text: menuError,
              failed: true,
              dismiss: () => setMenuError(null),
            }
          : !newSession.open && newTab === null && newSession.error !== null
          ? {
              text: newSession.error,
              failed: true,
              dismiss: newSession.dismissError,
            }
          : treeNotice !== null
            ? { text: treeNotice, failed: true, dismiss: dismissTreeLaunch }
            : restoreState.report !== null
              ? { ...restoreState.report, dismiss: restoreState.dismissReport }
              : profileState.error !== null
                ? {
                    text: profileState.error,
                    failed: true,
                    dismiss: profileState.dismissError,
                  }
                : newSession.warning !== null
                  ? {
                      text: newSession.warning,
                      failed: false,
                      dismiss: newSession.dismissWarning,
                    }
                  : resumeWarning !== null
                    ? {
                        text: resumeWarning,
                        failed: false,
                        dismiss: () => setResumeWarning(null),
                      }
                    : profileState.notice !== null
                      ? {
                          text: profileState.notice,
                          failed: false,
                          dismiss: profileState.dismissNotice,
                        }
                      : null;

  return (
    <AppShell
      rail={rail}
      sidebar={sidebar}
      banner={
        <>
          {bannerKind !== null && defaultAgent !== null ? (
            <VersionBanner
              kind={bannerKind}
              name={defaultAgent.name}
              error={defaultAgent.error}
              onDismiss={setup.dismissBanner}
              onLocate={() => setup.locateAgent(defaultAgent.id)}
            />
          ) : null}
          {ownData.unfinished !== null ? (
            <OwnDataBanner
              reason={ownData.unfinished}
              onDismiss={ownData.dismiss}
            />
          ) : null}
          {hostNotice !== null ? (
            <HostNotice
              hostName={LOCAL_HOST_NAME}
              notice={hostNotice}
              onTryAgain={reconnectLocalHost}
              onUpdateFloti={() => openSettings("hosts")}
            />
          ) : null}
        </>
      }
      statusBar={
        <StatusBar
          sessions={statusCounts}
          onShowWaiting={showWaiting}
          mode={info === null ? null : MODE_LABEL[info.mode]}
          version={info?.version ?? null}
          update={update}
          onOpenUpdate={() => openSettings("updates")}
          plugins={statusPlugins}
          // With sessions in this PC's host: each host, where they run and what
          // quitting does there, which opens the setting that decides.
          hosts={statusHosts}
        />
      }
    >
      <div className="relative h-full w-full">
        {/* From the first frame until the layout arrives: what Floti is doing, never empty panes. */}
        {startup === "steps" ? (
          <div className="h-full w-full">
            <StartupSteps step={localStep} />
          </div>
        ) : startup === "waiting" ? (
          <div className="h-full w-full">
            <StartupWaiting hostName={LOCAL_HOST_NAME} />
          </div>
        ) : walkthroughShown && settings?.walkthrough != null ? (
          <div className="h-full w-full">
            <ShellWalkthrough
              walkthrough={settings.walkthrough}
              bridge={desktop}
              write={writeSettings}
              onDone={walkthroughHome.finish}
            />
          </div>
        ) : empty ? (
          <div className="h-full w-full">
            <WelcomePane
              roots={settings?.scanRoots ?? []}
              projectCount={discovery?.projects.length ?? 0}
              onAddRoot={launcher.addRoot}
              onCreateWorkspace={() => setup.openDialog("new")}
              onNewSession={openLauncher}
            />
          </div>
        ) : (
          <PaneGrid
            root={open.root}
            maximized={shownMax}
            gap={settings?.paneGap ?? DEFAULT_SETTINGS.paneGap}
            panes={new Map(shownGroups.map((id) => [id, renderGroup(id)]))}
            onResize={(path, sizes) =>
              commit((current) => resizeSplit(current, path, sizes))
            }
            onResizing={onPaneResizing}
          />
        )}

        {childPeek}
        {attentionStack}
        {workspaceDialog}
        {templateDialogs}
        {confirmDialog}
        {restartDialog}
        {profileDialog}
        {addingHost && (
          <AddHostDialog
            actions={addHostActions}
            hosts={currentSettings.hosts}
            // Written at once for the new host: the status bar says it.
            onQuitChange={(id, choice) =>
              writeSettings({
                quitSessions: {
                  ...currentSettings.quitSessions,
                  [id]: choice,
                },
              })
            }
            onClose={() => setAddingHost(false)}
          />
        )}
        {quickOpenRoot !== null && (
          <QuickOpenDialog
            rootLabel={
              files.roots.find(
                (scope) =>
                  scope.path.toLowerCase() === quickOpenRoot.toLowerCase(),
              )?.label ?? folderName(quickOpenRoot)
            }
            listing={files.listing}
            recent={files.recentIn(quickOpenRoot)}
            initialMode={quickOpenMode}
            onSearchText={searchText}
            onOpen={(relPath, at) => {
              setQuickOpenRoot(null);
              openFileAt(
                quickOpenRoot,
                joinRoot(quickOpenRoot, relPath),
                true,
                at,
                files.host,
              );
            }}
            onDismiss={() => setQuickOpenRoot(null)}
          />
        )}
        {historyOpen && (
          <HistoryPalette
            key={historyHost}
            query={history.query}
            onQueryChange={history.setQuery}
            recent={history.recent}
            total={history.summary?.sessions ?? null}
            totalError={history.summaryError}
            foldersError={history.foldersError}
            readError={
              history.summary?.error === undefined
                ? null
                : {
                    file: history.summary.historyFile,
                    message: history.summary.error,
                  }
            }
            titles={history.titles}
            conversations={history.conversations}
            children={history.children}
            onUnfold={history.unfold}
            running={historyRunning.shown}
            agents={history.agents}
            profileName={(id) =>
              historyHost === LOCAL_HOST_KEY
                ? (profileState.profiles.find((profile) => profile.id === id)
                    ?.name ?? null)
                : null
            }
            stopped={historyHost === LOCAL_HOST_KEY ? stoppedShown : null}
            onResumeStopped={(sessions) => void resumeStopped(sessions)}
            stoppedUnread={
              historyHost === LOCAL_HOST_KEY ? restoreUnread : null
            }
            onRetryStopped={retryRestore}
            onDismissStopped={dismissStopped}
            onResume={(session, { withoutAgent }) =>
              void resumeOnce(session.sessionId, () =>
                resumeConversation(
                  historyHost,
                  session.sessionId,
                  withoutAgent ? undefined : session.agent,
                ),
              )?.then((refused) => {
                if (refused === null) closeHistory(false);
                else setHistoryError(refused);
              })
            }
            onShow={(session) => {
              const id = historyRunning.ids.get(
                session.sessionId.toLowerCase(),
              );
              if (id === undefined) return;
              closeHistory(false);
              if (historyHost === LOCAL_HOST_KEY) openSession(id);
              else openRemoteSession(historyHost, id);
            }}
            onRead={(session, at) => {
              closeHistory(false);
              openConversation(session, at);
            }}
            onRename={(session, name) =>
              void history.rename(session, name).then(setHistoryError)
            }
            onRetry={history.retry}
            onDismiss={() => closeHistory(true)}
            onNewSession={() => {
              closeHistory(false);
              showLauncher(
                historyHost === LOCAL_HOST_KEY ? frontFolder : null,
                historyHost,
              );
            }}
            hosts={hostChoiceFor("history")}
            hostName={
              hostChoiceFor("history") === undefined
                ? undefined
                : hostName(historyHost)
            }
            resumeError={historyError}
            resuming={historyResume.resuming}
          />
        )}
        {paletteOpen && (
          <CommandPalette
            commands={paletteCommands}
            onRun={runPluginCommand}
            onDismiss={() => setPaletteOpen(false)}
          />
        )}
        {frontSessionAsk !== null && (
          <PluginSessionDialog
            key={frontSessionAsk.requestId}
            pluginName={
              pluginsOn(frontSessionAsk.host).get(frontSessionAsk.plugin)
                ?.name ?? frontSessionAsk.plugin
            }
            cwd={frontSessionAsk.cwd}
            name={frontSessionAsk.name}
            prompt={frontSessionAsk.prompt}
            runsOn={
              frontSessionAsk.backend !== undefined &&
              frontSessionAsk.backendName !== undefined &&
              frontSessionAsk.program !== undefined
                ? {
                    backend: frontSessionAsk.backend,
                    name: frontSessionAsk.backendName,
                    program: frontSessionAsk.program,
                  }
                : null
            }
            busy={sessionAskState.busy}
            error={sessionAskState.error}
            onStart={() => void answerSessionAsk(true)}
            onCancel={() => void answerSessionAsk(false)}
          />
        )}
        {secretAsk !== null && (
          <SecretDialog
            key={secretAsk.requestId}
            existing={
              askSecrets.secrets?.secrets.find(
                (entry) => entry.key === secretAsk.key,
              ) ?? null
            }
            presetKey={secretAsk.key}
            requester={{
              id: secretAsk.plugin,
              name:
                pluginsOn(secretAsk.host).get(secretAsk.plugin)?.name ??
                secretAsk.plugin,
            }}
            plugins={secretChoices}
            available={askSecrets.secrets?.available ?? true}
            onSave={askSecrets.saveSecret}
            onClose={() => {
              bridgeFor(secretAsk.host).send("plugins:answer", {
                requestId: secretAsk.requestId,
              });
              setSecretAsks((current) => current.slice(1));
            }}
          />
        )}
        {newSession.open && (
          <NewSessionDialog
            // A host switched to is a new list of folders and profiles.
            key={newSession.host}
            {...(launcherHosts.length > 1
              ? {
                  hosts: launcherHosts,
                  host: newSession.host,
                  onHostChange: newSession.setHost,
                }
              : {})}
            projects={
              newSession.host === LOCAL_HOST_KEY
                ? (discovery?.projects ?? EMPTY_PROJECTS)
                : (hostWork.byHost.get(newSession.host)?.discovery?.projects ??
                  EMPTY_PROJECTS)
            }
            recency={newSession.recency}
            live={
              newSession.host === LOCAL_HOST_KEY
                ? machineSessions.sessions
                : EMPTY_LIVE
            }
            profiles={
              newSession.host === LOCAL_HOST_KEY
                ? profileState.profiles
                : launcherProfiles.profiles
            }
            home={info?.home ?? null}
            initialPath={newSession.initialPath}
            initialAgent={newSession.initialAgent}
            resumable={newSession.resumable}
            agents={newSession.agents}
            defaultBackend={defaultBackendOn(newSession.host)}
            onShowing={newSession.loadResumable}
            busy={newSession.busy}
            error={newSession.error}
            now={now}
            onStart={(choice) => void startChosen(choice)}
            onTerminal={(project, beside) => {
              openTerminal(project.path, beside);
              newSession.hide();
            }}
            onDismiss={newSession.hide}
          />
        )}
        {newTab !== null && groupById(open, newTab.group) !== undefined && (
          <NewTabMenu
            // A new `+` is a new menu, from its first step.
            key={newTab.group}
            anchor={newTab.anchor}
            {...(launcherHosts.length > 1
              ? {
                  hosts: launcherHosts,
                  host: newTab.host,
                  onHostChange: (next: string) => {
                    newSession.setHost(next);
                    setNewTab((current) =>
                      current === null
                        ? current
                        : { ...current, host: next, folder: null },
                    );
                  },
                }
              : {})}
            projects={
              newTab.host === LOCAL_HOST_KEY
                ? (discovery?.projects ?? EMPTY_PROJECTS)
                : (hostWork.byHost.get(newTab.host)?.discovery?.projects ??
                  EMPTY_PROJECTS)
            }
            recency={newSession.recency}
            live={
              newTab.host === LOCAL_HOST_KEY
                ? machineSessions.sessions
                : EMPTY_LIVE
            }
            profiles={
              newTab.host === LOCAL_HOST_KEY
                ? profileState.profiles
                : launcherProfiles.profiles
            }
            home={info?.home ?? null}
            initialPath={newTab.folder}
            resumable={newSession.resumable}
            agents={newSession.agents}
            defaultBackend={defaultBackendOn(newTab.host)}
            onShowing={newSession.loadResumable}
            busy={newSession.busy}
            error={newSession.error}
            now={now}
            onStart={(choice) => void startChosen(choice, newTab.group)}
            onProfile={(profile) =>
              void launchProfileOn(newTab.host, profile, newTab.group)
            }
            onBrowser={() =>
              openBrowser({
                project: null,
                into: newTab.group,
                focusAddress: true,
              })
            }
            onTerminal={(project) => {
              openTerminal(project.path, false, newTab.group, newTab.host);
              setNewTab(null);
            }}
            onDismiss={closeNewTab}
          />
        )}

        {/* What a launch composed, and anything that went wrong doing it. Over
            the panes rather than in one, because a profile is launched from the
            sidebar and whatever is on screen at the time is unrelated - and at
            the top, because a hosted TUI's composer lives along the bottom.

            A browser refusal that produced no tab shares it: there is no pane
            to say it in. Anything that *did* produce a tab says so on that
            tab's own problem line instead. */}
        {toast !== null && (
          <div className="pointer-events-none absolute inset-x-0 top-0 z-40 flex justify-center p-3">
            <div
              role="status"
              className={cn(
                "pointer-events-auto flex max-w-2xl items-start gap-3 popup py-2.5 pr-2.5 pl-3.5 text-secondary",
                toast.failed ? "text-danger" : "text-fg",
              )}
            >
              <span className="min-w-0 py-px">{toast.text}</span>
              <IconButton
                size="xs"
                label="Dismiss"
                onClick={toast.dismiss}
              >
                <CloseIcon width={12} height={12} />
              </IconButton>
            </div>
          </div>
        )}

        {editing !== null && (
          <ProfileEditor
            initial={editing}
            backends={profileBackends}
            defaultBackend={defaultBackendOn(LOCAL_HOST_KEY)}
            projects={discovery?.projects ?? []}
            predict={predictProfile}
            problems={saveProblems}
            saving={saving}
            onSave={(draft) => void saveProfile(draft)}
            onCancel={() => setEditing(null)}
            // Only for a profile that exists. The editor closes and the
            // question takes its place; Cancel there deletes nothing.
            {...("id" in editing
              ? {
                  onDelete: () => {
                    deleteProfile(editing);
                    setEditing(null);
                  },
                }
              : {})}
          />
        )}
      </div>
    </AppShell>
  );
}
