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
import type { Published } from "@floti/core/chat";
import {
  browserSearchName,
  DEFAULT_SETTINGS,
  historyTitle,
  bringTab,
  floatTab,
  holdsPanel,
  hostOf,
  isLoopbackUrl,
  isSessionOn,
  isProjectPinned,
  isScanRoot,
  liveSessionId,
  liveSessionsIn,
  paneId,
  isSameSession,
  sessionLabel,
  sessionsOf,
  type Arrangement,
  sessionRef,
  withProjectPinned,
  isPluginRailId,
  pluginRailId,
  RAIL_DESTINATIONS,
  LOCAL_HOST_KEY,
  walkthroughInShell,
  LOCAL_HOST_LABEL,
  agentState,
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
  type TrailWay,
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
  type PaneRef,
  describeFileChanges,
  panelKeyIn,
  panelKeyLabel,
  type Profile,
  type ProfileDraft,
  type Project,
  type RailItemId,
  type RestoreOffer,
  type ServerShare,
  type SessionRecord,
  pendingSessions,
  type FamilyRow,
  type PanelRef,
  type PaneEdge,
  type SessionRef,
  type TerminalRef,
  panelsOf,
  focusedPanel,
  drawnPanels,
  focusPanel,
  forgetWebPages,
  hasPanel,
  isTiled,
  isPage,
  keepPanel,
  refreshPanels,
  resizePanels,
  sessionFamilies,
  sessionInFocus,
  EMPTY_ARRANGEMENT,
  OPEN_BEFORE_OWNER,
  standingPanels,
  dockPanel,
  floatPanel,
  zoomPanel,
} from "@floti/core/types";
import {
  AppShell,
  BROWSER_ZOOM,
  BrowserOff,
  browserPageBlank,
  AwayList,
  NeedsYouToast,
  AgentList,
  HostSwitch,
  NewAgentButton,
  UndoToast,
  HistoryToast,
  LineToast,
  cn,
  type ScreenPoint,
  CommandPalette,
  EyeIcon,
  ExternalIcon,
  LinkIcon,
  ListIcon,
  PencilIcon,
  PinIcon,
  PluginIcon,
  PluginPage,
  PiPage,
  PluginsPage,
  SearchIcon,
  PluginSessionDialog,
  SecretDialog,
  SecretsPage,
  TrashIcon,
  pluginSection,
  type MenuEntry,
  type PaletteCommand,
  type StatusPluginItem,
  ConfirmSessionDialog,
  DeleteProfileDialog,
  SettingsFrame,
  focusSettingsSearch,
  TitlePath,
  ZoomTitle,
  FileView,
  GearIcon,
  ArtifactIcon,
  HistoryIcon,
  ImportIcon,
  NewWorkspaceDialog,
  NewSessionDialog,
  hasPrimaryModifier,
  hostOs,
  isMac,
  PlusIcon,
  ProfileEditor,
  ProfileList,
  ProjectPane,
  QuickOpenDialog,
  Rail,
  RAIL_ICON,
  RefreshIcon,
  RestorePane,
  RestoreUnreadPane,
  RestoreWaitingPane,
  SaveAsTemplateDialog,
  HistoryPalette,
  Switcher,
  DropTarget,
  EmptyState,
  GroupBar,
  GroupEmpty,
  SessionsSidebar,
  type DraggedSession,
  type SessionsSidebarProps,
  type HostLineProps,
  type HostPhase,
  type LauncherProjectActions,
  SettingsPane,
  Sidebar,
  shortcutLabel,
  SidebarAction,
  StartupSteps,
  StartupWaiting,
  startupView,
  startupTreeStep,
  StatusBar,
  TemplateManager,
  VersionBanner,
  agentBanner,
  OwnDataBanner,
  HostNotice,
  WelcomePane,
  type LaunchChoice,
  type ProfilePrediction,
  type LinkPlace,
  type QuickOpenAt,
  type QuickOpenMode,
  type RailItem,
  type RestorePick,
  type HistoryRunning,
  type SettingsPaneProps,
  settingsSectionNamed,
  type SettingsSectionId,
  type SessionState,
  OpenPicker,
  type LauncherHost,
  type HostChoice,
  type HostChoiceHost,
  type HostSharing,
  AddHostDialog,
  type PanelModes,
  PageHeader,
  panelName,
  showInFileManager,
} from "@floti/ui";
import type { SidebarView } from "./sidebarView";
import { viewRailItems } from "./railViews";
import { AgentPane } from "./agents/AgentPane";
import { forgetAgentDraft } from "./agents/useAgentDraft";
import { useAgentToast } from "./agents/useAgentToast";
import { useAgentArranging, useArrangingTools } from "./arranging/useAgentArranging";
import { agentOutcomeIn, agentRefOn } from "./agents/agentOutcome";
import { useAgentList } from "./agents/useAgentList";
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
  hostSessionPanels,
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
import { forwardedAddress, useForwardedPorts } from "./useForwardedPorts";
import { useLearnStarts } from "./useLearnStarts";
import { LOCAL_HOST_NAME } from "./host/sessions";
import {
  SessionDetailsDialog,
  type SessionDetailsDialogProps,
} from "./SessionDetailsDialog";
import type { PlainTerminal } from "../../../shared/host/protocol";
import {
  hasTerminal,
  panelOfRow,
  terminalOfRow,
  terminalOfPanel,
  terminalRows,
  TERMINAL_MENU,
  terminalAsks,
  terminalState,
  terminalPanels,
  waitingTerminals,
} from "./plainTerminals";
import {
  getShell,
  holdsShell,
  shellNumber,
  terminalShellKey,
} from "./pterms";
import { keepSettingsPage, lastSettingsPage } from "./settingsPage";
import { useSpeechSettings } from "./speech/useSpeechSettings";
import { copyWords, given as speechGiven } from "./speech";
import { TerminalTalk } from "./speech/TerminalTalk";
import { useSpeechSetup } from "./speech/useTalk";
import { disposeTerminal, estimateGrid, getTerminal } from "./terminals";
import { readable } from "./errors";
import type { HostLost } from "./TerminalPane";
import { PlainTerminalPane } from "./PlainTerminalPane";
import {
  findInFocusedTerminal,
  repaintTerminals,
  terminalFontStack,
} from "../terminal";
import {
  indicatorOf,
  statusCounts as countSessionStates,
  statusHint,
  useNow,
} from "./sessionView";
import {
  END_SESSION,
  notifyChoice,
  serverChoice,
  SESSION_DETAILS,
  TAKE_OUT,
  sessionMenu,
} from "./sessionMenu";
import {
  DocumentPane,
  documentModes,
  documentKind,
  type DocumentMode,
} from "./DocumentPane";
import { changesModes, FileChangesPane } from "./files/FileChangesPane";
import { FilesPane } from "./files/FilesPane";
import { folderRoot } from "./files/folderRoot";
import { openFolder } from "./files/openFolders";
import { fileKey, isWhole, joinRoot } from "./files/paths";
import { useFileChanges } from "./files/useFileChanges";
import { useFiles, type FilesRoot } from "./files/useFiles";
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
  retryForAgent,
  statusForAgent,
  type DesktopDiagnosisWindow,
} from "./desktopDiagnosis";
import { restorePlugin, showAgentDid, undoLocalModels } from "./agentDid";
import { HOST_WORKSPACE_KEYS } from "../../../shared/host/records";
import { focusByHost, stillTold } from "./focusByHost";
import { useHistoryPalette } from "./useHistoryPalette";
import { useStoppedGroup } from "./useStoppedGroup";
import {
  endedConversation,
  type EndedConversation,
  goOnInPlace,
  rowsLeft,
  wentOnAs,
} from "./resumeEnded";
import { useConversationResume } from "./useConversationResume";
import { useArchiveStats } from "./useArchiveStats";
import { secretChoicesOn, settingsHostFor } from "./settingsHost";
import { useAgentsOn } from "./useAgentsOn";
import { ConversationPane } from "./ConversationPane";
import { useLauncher } from "./useLauncher";
import { useProfiles } from "./useProfiles";
import { useInstalledBackends } from "./useInstalledBackends";
import { undoPi, usePiSettings } from "./usePiSettings";
import { useLocalModels } from "./useLocalModels";
import { startOrder } from "./launchBackends";
import { useLaunchBackends } from "./useLaunchBackends";
import { useStartFailure } from "./useStartFailure";
import { launchTarget } from "./launchTarget";
import { useLiveSessions } from "./useLiveSessions";
import { useNewSession } from "./useNewSession";
import {
  restoredPairs,
  restoredToShow,
  restoreKept,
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
import { useHostReach } from "./useHostReach";
import { serversOf, useShares } from "./useShares";
import { useHasAnswered, useHostStates } from "./useHostStates";
import { NOT_SENT, useFirstTurn } from "./useFirstTurn";
import { ArtifactPane } from "./ArtifactPane";
import { isPublic, publicArtifacts, shareActions, publicTitles } from "./ArtifactShare";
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
import { hostPhase } from "./hostPhase";
import { HostLocalModels } from "./HostLocalModels";
import { HostProfiles } from "./HostProfiles";
import { useTemplates } from "./useTemplates";
import { useThemes } from "./useThemes";
import { useBrowsers } from "./useBrowsers";
import { useShells } from "./useShells";
import { findChoices, type PickerTarget } from "./picker/choices";
import { useRecentPanels } from "./picker/useRecentPanels";
import { whereOn, type FolderAt } from "./picker/where";
import { treeLaunchNotice, type TreeLaunchFailure } from "./launchNotice";
import {
  besideSession,
  changeOnShow,
  closeEverywhere,
  closePage,
  isHeld,
  openFromPage,
  openPage,
  type PageRef,
} from "./arrangements";
import { useArrangements } from "./useArrangements";
import { useSessionOwners } from "./sessionOwners";
import { retitled } from "./pluginPanels";
import { useKeyboardToPanel } from "./panels/panelKeyboard";
import { PanelKeysHelp } from "./panels/PanelKeysHelp";
import { stripRoom } from "./panels/panelRoom";
import { PanelApart } from "./panels/PanelApart";
import { PanelBody } from "./panels/panelBody";
import { panelWindowName } from "./panels/flotiWindows";
import {
  allOut,
  minimizedPanels,
  panelViews,
  tabToward,
  type DrawnAt,
  type ViewOf,
} from "./panels/panelViews";
import { followDrag } from "./panels/followDrag";
import { usePanelWindows, useWindowsFollow } from "./panels/usePanelWindows";
import { useStandIns } from "./panels/useStandIns";
import { useLearnAddresses, useTrails, type TrailAt } from "./panels/trails";
import { usePointerTrail } from "./panels/usePointerTrail";
import { comeHome, keysTaken, useWindowKeys } from "./panels/useWindowKeys";
import { usePanelKeys } from "./panels/usePanelKeys";
import { usedBefore } from "./switcher/stops";
import { useSwitcher } from "./switcher/useSwitcher";
import { useKeyboardReturn } from "./panels/useKeyboardReturn";
import { takeTabPress, useTabPress } from "./panels/tabPress";
import { useSplitPlace } from "./panels/useSplitPlace";
import { useStartBeside, type PlaceStarted } from "./picker/useStartBeside";
import { InOwnWindow, PanelArea } from "./panels/PanelArea";
import { panelAfter } from "./panels/panelMoves";
import { panelSubject, type PanelFacts } from "./panels/panelSubject";
import { pageHead } from "./panels/pageHead";
import { layoutMap, titleParts } from "./panels/windowTitle";
import { requestOn, useHostAnswers } from "./panels/useAnswers";
import {
  overRequests,
  inNoGroup,
  sidebarGroups,
  besidePanels,
  sidebarSessions,
  type HostSessions,
  type LoosePanel,
} from "./sidebar/sessionRows";
import { canJoinGroup } from "./sidebar/joinsGroup";
import { rowMenu } from "./sidebar/rowMenu";
import { rootOfFile, type HostFacts } from "./groups/listed";
import {
  groupsWith,
  useGroupLists,
  useGroups,
  type Groups,
} from "./groups/useGroups";
import { useNewcomers } from "./groups/useNewcomers";
import { useTogether } from "./groups/useTogether";
import { useGroupResume } from "./groups/useGroupResume";
import { chatFile } from "./chat/chatFile";
import { shownPanels } from "./panels/shownPanels";
import { SessionPanel, sideSwitch, viewSwitch, type SessionPanelProps } from "./panels/SessionPanel";
import { useChatSides } from "./panels/useChatSides";
import { hasChat, useSessionViews } from "./panels/useSessionViews";
import { sessionChats } from "./chat/useSessionChat";
import { useFailedCommands } from "./panels/useFailedCommands";
import { lostSubject, sessionSubject, type SessionNow } from "./panels/sessionSubject";
import { useHeldFrames } from "./useHeldFrames";
import { BrowserPage } from "./BrowserPage";
import { useBrowserShowing } from "./useBrowserShowing";
import { useClosing } from "./useClosing";
import { NO_RESOURCES, useResourceWatch } from "./useResourceWatch";
import { drivenPages, NO_PAGES, usePagePanels } from "./usePagePanels";
import { useAgentViews } from "./useAgentViews";
import {
  keepRemotePanel,
  confirmChildren,
  confirmRows,
  hostQuestionMessage,
  useSessionConfirm,
  useCarriedSessions,
} from "./hostPanels";
import { useUpdate } from "./useUpdate";
import { useOwnDataCopy } from "./useOwnDataCopy";
import { useHostPlugins, usePlugins } from "./usePlugins";
import { PluginFrame, PluginsUnavailable } from "./PluginFrame";
import {
  disposePluginFrames,
  emitToPluginFrame,
  pluginTabKey,
  queueToPluginFrame,
  setPluginFrameHooks,
} from "./pluginFrames";
import { usePluginSettings } from "./usePluginSettings";
import type { SurfaceSpec } from "../plugins/relay";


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

/** The browser's command copied to the clipboard; true once it is there. */
const copyCommand = async (command: string): Promise<boolean> =>
  (await desktop.invoke("clipboard:write", command)).outcome === "copied";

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
 * The folder a panel is about, for a launcher to open on: a project panel's, a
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
  if (ref?.kind === "file" || ref?.kind === "files") return ref.root;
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

/** `settings` is every page of Settings whose values a computer keeps, Plugins and Secrets among them. */
type HostSurface = "history" | "settings" | "agents";
const LOCAL_SURFACES: Readonly<Record<HostSurface, string>> = {
  history: LOCAL_HOST_KEY,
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

const sendTurn = (
  host: string,
  session: number,
  text: string,
): Promise<string | null> => giveTurn(bridgeFor(host), session, text);

/** The session id inside a `session:12` panel id. */
const sessionIdOf = (id: string): number => Number(id.slice("session:".length));

/** Every host's bridge, for the question a host asks before a running session's panel closes. */
const HOST_BRIDGES = { each: eachHostBridge, bridgeFor };

/** What a host with nothing heard from it yet has standing. */
const NO_NOTICES: NoticesView = { notices: [], away: [], atConnect: new Set() };

/** The last segment of a path, for a session in no project the scan found. */
/** The page that shows a past session of a host, to read. */
const conversationPage = (session: HistorySession, host: string): ConversationRef => ({
  kind: "conversation",
  sessionId: session.sessionId,
  title: historyTitle(session),
  project: session.project,
  ...(session.agent === undefined ? {} : { agent: session.agent }),
  ...(session.backend === undefined ? {} : { backend: session.backend }),
  ...(host === LOCAL_HOST_KEY ? {} : { host }),
});
const folderName = (path: string): string =>
  path
    .split(/[\\/]+/)
    .filter((part) => part !== "")
    .at(-1) ?? path;

/** Settings > Computers & phones' reach: the devices and phones stores and the window's own connection to each host. */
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

/** How large a panel's window is that was dragged out, and where in it the pointer let go. */
const FLOAT_SIZE = { width: 900, height: 640 };
const FLOAT_GRIP = { x: 40, y: 24 };

/** The window's own connection to a host. */
const connectionTo = (host: string): ReturnType<typeof localHostConnection> =>
  host === LOCAL_HOST_KEY
    ? localHostConnection()
    : remoteHostLinks.connection(host);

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

  /** What the picker is open for, by its label, or null. */
  const [picking, setPicking] = useState<string | null>(null);
  /** The session whose Details are open, by its row in the sidebar. */
  const [details, setDetails] = useState<{ host: string; id: string } | null>(
    null,
  );
  /** Ctrl+P, open on this project, or null. */
  const [quickOpen, setQuickOpen] = useState<Required<FilesRoot> | null>(null);
  /** Which half of it: names (Ctrl+P) or text (Ctrl+Shift+F). */
  const [quickOpenMode, setQuickOpenMode] = useState<QuickOpenMode>("files");
  /**
   * A note's Preview / Source / Edit, by file key. Absent is Preview. Kept per
   * file rather than per panel, so a note closed in Source opens in Source.
   */
  const [docModes, setDocModes] = useState<ReadonlyMap<string, DocumentMode>>(
    new Map(),
  );
  /** The files opened on what a session changed in them. */
  const fileChanges = useFileChanges();
  const { forget: showItself, open: showChanges } = fileChanges;
  /** Notes with a draft that is not on disk - its panel's dot. */
  const [docDirty, setDocDirty] = useState<ReadonlySet<string>>(new Set());
  /** Agent pages whose file the host cannot load (Not loaded): the page's warn glyph. */
  const [badAgentPages, setBadAgentPages] = useState<ReadonlySet<string>>(
    new Set(),
  );
  /** What was done without asking, each with its Undo until it is closed. */
  const agentToasts = useAgentToast();
  const arrangingTools = useArrangingTools();
  /** The History an agent offers (`desktop_open`), until the user opens or closes it. */
  const [historyOffer, setHistoryOffer] = useState<{
    host: string;
    session: number;
    search: string;
    conversation?: string;
  } | null>(null);
  /**
   * Where a file opened from a text search lands, by file key: the line and
   * the words; or the line a session's agent or a link opened it at, which
   * leaves the keyboard where it is; or the heading of a note.
   */
  const [fileReveals, setFileReveals] = useState<
    ReadonlyMap<
      string,
      | QuickOpenAt
      | { line: number; term: null; focus: false }
      | { heading: string }
    >
  >(new Map());
  /** Why a link pressed in a note opened nothing. */
  const [linkProblem, setLinkProblem] = useState<string | null>(null);
  /** The section of Settings in the panel; the sidebar lists the rest. */
  const [settingsSection, setSettingsSection] =
    useState<SettingsSectionId>(() => lastSettingsPage(settingsSectionNamed));
  useEffect(() => keepSettingsPage(settingsSection), [settingsSection]);
  /** Whether Settings is searched, whose results are of every page. */
  const [settingsSearching, setSettingsSearching] = useState(false);
  /** How often a page of Settings was opened from outside it, which ends a search there. */
  const [settingsOpened, setSettingsOpened] = useState(0);
  /** A host whose floti the sidebar asked to update, which Settings > Computers & phones starts on. */
  const [hostUpdateRequest, setHostUpdateRequest] = useState<{
    id: string;
    nonce: number;
  } | null>(null);
  /** Whether the add-a-host dialog is open, from Settings > Computers & phones or the sidebar. */
  const [addingHost, setAddingHost] = useState(false);
  /** Where each file panel's caret is, so VS Code opens at the same line. */
  const fileCarets = useRef(new Map<string, number>());
  const [sidebarView, setSidebarView] = useState<SidebarView>("sessions");
  const pluginState = usePlugins();
  /** The plugins that are on, by id: only these have pages, panels and rail icons. */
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
  /** The sentence History's last resume or rename was refused with. */
  const [historyError, setHistoryError] = useState<string | null>(null);
  /** The rail's current view, pressed again, puts the sidebar away. */
  const [sidebarHidden, setSidebarHidden] = useState(false);
  /** The row the Sessions tree is to bring into view. */
  /** The project a session is starting in, from its page or its `+`. */
  const [launchingPath, setLaunchingPath] = useState<string | null>(null);
  /** The room a panel alone has, measured to open a pty at roughly the right grid. */
  const launchBox = useRef<HTMLDivElement>(null);
  /** Each panel's body on screen, by its `paneId`. */
  const panelBodies = useRef(new Map<string, HTMLElement>());
  /** The windows of the panels that are out in one, and where every panel's body is drawn. */
  const panelWindows = usePanelWindows();
  const { bodies, inFront, inFrontNow, open: windowsOpen, raise: raiseWindow } =
    panelWindows;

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
  /** Whether this PC has said which it keeps, or that it cannot. */
  const artifactsAnswered = useHasAnswered("artifacts:list", LOCAL_HOST_KEY);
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
  /** Whether the restore offer stays: it has something to show, or waits for the host (`restoreKept`). */
  const restoreShown = restoreKept({
    offer: restoreOffer,
    unread: restoreUnread,
    answered: restoreAnswered,
    hostWaiting: localHostWaiting,
  });
  /**
   * The host History, Agents and the pages of Settings a computer keeps each show:
   * kept in this window only and sent to no host, This PC until switched. A
   * host removed from this device's list falls back to This PC; one that is
   * listed but not connected stays chosen, and its surface says why it cannot
   * be read rather than showing another host's.
   */
  const [surfaceHosts, setSurfaceHosts] =
    useState<Readonly<Record<HostSurface, string>>>(LOCAL_SURFACES);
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
  /** The computer Settings' picker picks, for every page whose values a computer keeps. */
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
   * computer this device lists, in Settings' order, each saying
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
  /** Settings' computers: one out of reach is picked too, its values Unknown. Absent with one computer. */
  const settingsChoice: HostChoice | undefined =
    choiceHosts.length < 2
      ? undefined
      : {
          hosts: choiceHosts,
          host: settingsHost,
          onHostChange: (next) => showHostOn("settings", next),
        };
  const history = useHistoryPalette(historyHost, historyOpen, historySeed);
  const check = useUpdate(UPDATE_DEPS, info?.version ?? null);
  const ownData = useOwnDataCopy();
  const themes = useThemes();
  /*
   * Every live session on the machine, and what the desktop's own are holding. Held
   * here because the tree, a session's Details and the launch warning all need
   * it.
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
   * the panels, and setup is read before they exist. */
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
  /**
   * The browser pane's views, which live in the main process, as does the
   * history the address bar suggests from: main is the side that knows a
   * navigation succeeded.
   */
  const browsers = useBrowsers();
  const browserViews = browsers.views;
  const browserAvailable = browsers.availability.available;

  /**
   * What the Terminal group shows. Each reaches the terminals through `settings:write`.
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
    }),
    [settings],
  );

  const { writeSettings } = launcher;
  const sessionViews = useSessionViews(settings, writeSettings);
  const { show: showSessionView, wentOn } = sessionViews;
  const chatSides = useChatSides();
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
  // The panels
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

  // Also for the chats that are not on show, whose agents go on.
  useEffect(() => {
    sessionChats.does(LOCAL_HOST_KEY, sessionActivity);
    for (const [host, { activity }] of hostWork.byHost)
      sessionChats.does(host, activity);
  }, [sessionActivity, hostWork.byHost]);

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
  /** A session panel's record and what it is doing, on whichever host it runs. */
  const sessionAt = (ref: {
    id: number;
    host?: string;
  }): {
    record: SessionRecord;
    indicator: SessionState;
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
   * Whether a panel's thing still exists. A rescan that no longer sees a project
   * closes its panel; a view main has dropped takes its panel; a session main no
   * longer hosts takes its panel.
   */
  const exists = useCallback(
    (ref: PaneRef): boolean => {
      // Another host's folder, session or plugin panel: kept while that host is
      // away, until its own word says its thing is gone (`hostPanels.ts`).
      const remote = keepRemotePanel(ref, {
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
      // One drawn here stays until its shell exits (`useClosing`), a lost one
      // too, and while a new shell opens in place of that; one from the last
      // run is there while its host still has its terminal.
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
      if (ref.kind === "browser")
        return ref.page === undefined
          ? !browserAvailable
          : browserViews.has(ref.page);
      // Until the first list, nothing has said which sessions there are: a
      // saved panel is kept rather than taken for a session that has gone.
      if (ref.kind === "session")
        return !sessionsListed || sessionsById.has(ref.id);
      // Answered, it has nothing left to show; a read that failed says so,
      // and one that waits for the host says that.
      if (ref.kind === "restore") return restoreShown;
      // Kept while the list is still being read, so a restored panel is not
      // dropped before its plugin has had a chance to load.
      if (ref.kind === "plugin") {
        return (
          pluginState.list === null ||
          plugins.get(ref.plugin)?.tabs[ref.tab] !== undefined
        );
      }
      return true;
    },
    [
      discovery,
      projectsByPath,
      browserViews,
      browserAvailable,
      sessionsById,
      sessionsListed,
      restoreShown,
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

  /** This PC and the other computers that are connected. */
  const startableHosts = useMemo(
    () => [LOCAL_HOST_KEY, ...connectedHostIds],
    [connectedHostIds],
  );
  /** The arrangements of this window, what is on show and the page over it (`useArrangements`). */
  const { ownerOf, sessionOf, earlier } = useSessionOwners({
    sessions,
    activity: sessionActivity,
    byHost: hostWork.byHost,
    saved: savedLayout,
    artifacts,
    artifactsAnswered,
    lost: restoreOffer,
    read: settingsLoaded && sessionsListed && restoreAnswered,
  });
  const groupLists = useGroupLists(startableHosts);
  /** Whether the restore offer is read: until then any session may be in it. */
  const isOfferRead = restoreAnswered && restoreUnread === null;
  const mayReturn = useCallback(
    (ref: PaneRef): boolean =>
      isSessionOn(ref, LOCAL_HOST_KEY) &&
      (!isOfferRead ||
        (restoreOffer?.sessions.some(({ id }) => id === ref.id) ?? false)),
    [isOfferRead, restoreOffer],
  );
  /** Whether a host has said which sessions it has. */
  const hasListed = (host: string): boolean =>
    host === LOCAL_HOST_KEY
      ? sessionsListed && isOfferRead
      : (hostWork.byHost.get(host)?.listed ?? false);
  /** Whether it has said which sessions and terminals it has. */
  const hasToldAll = useCallback(
    (host: string): boolean =>
      (plainTerminals.get(host)?.open ?? null) !== null &&
      (host === LOCAL_HOST_KEY
        ? sessionsListed && isOfferRead
        : (hostWork.byHost.get(host)?.listed ?? false)),
    [plainTerminals, sessionsListed, isOfferRead, hostWork.byHost],
  );
  const hasGroup = useCallback(
    (host: string, group: string): boolean =>
      (!settingsLoaded ||
        host === LOCAL_HOST_KEY ||
        listedHostIds.includes(host)) &&
      groupLists.has(host, group),
    [settingsLoaded, listedHostIds, groupLists],
  );
  const paneGap = settings?.paneGap ?? DEFAULT_SETTINGS.paneGap;
  const roomOf = useCallback(() => {
    const box = launchBox.current;
    return box === null || box.clientWidth === 0
      ? null
      : { width: box.clientWidth, height: box.clientHeight, gap: paneGap };
  }, [paneGap]);
  /** A session a panel shows, as its host lists it. */
  const recordOf = useCallback(
    ({ id, host = LOCAL_HOST_KEY }: SessionRef): SessionRecord | undefined =>
      host === LOCAL_HOST_KEY
        ? sessionsById.get(id)
        : hostWork.byHost.get(host)?.sessions.find((each) => each.id === id),
    [sessionsById, hostWork.byHost],
  );
  const parentOf = useCallback(
    (ref: SessionRef): SessionRef | null | undefined => {
      const record = recordOf(ref);
      if (record === undefined) return undefined;
      return record.parentId == null
        ? null
        : sessionRef(record.parentId, hostOf(ref));
    },
    [recordOf],
  );
  const { adopt: adoptSession, recordOf: recordOrNewcomer } = useNewcomers(
    recordOf,
    { here: sessionState.adopt, there: hostWork.adopt },
  );
  /** The groups as they were drawn last, for what is above them here. */
  const latestGroups = useRef<Groups | null>(null);
  const arrangements = useArrangements({
    exists,
    groupsOf: useCallback(
      (ref: SessionRef) =>
        groupsWith(groupLists, {
          host: hostOf(ref),
          id: ref.id,
          thread: recordOrNewcomer(ref)?.thread,
        }),
      [groupLists, recordOrNewcomer],
    ),
    settleGroup: useCallback(
      (host: string, group: string, arrangement: Arrangement) =>
        latestGroups.current?.settled(host, group, arrangement) ?? arrangement,
      [],
    ),
    parentOf,
    mayReturn,
    hasTold: ({ host, group }) =>
      group === undefined
        ? hasListed(host)
        : hasToldAll(host) && groupLists.known.has(host),
    hasGroup,
    ownerOf,
    sessionOf,
    earlier,
    roomOf,
    raise: raiseWindow,
    windowInFront: useCallback(
      () => inFrontNow()?.panel ?? null,
      [inFrontNow],
    ),
  });
  const { onShow, held, live, out, page, change, commit, commitAt, commitHeld } =
    arrangements;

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

  /** The panels held of sessions that ended. */
  const heldEnded = useMemo(
    () =>
      held.filter((ref) => {
        if (ref.kind !== "session") return false;
        const there =
          hostOf(ref) === LOCAL_HOST_KEY
            ? sessions
            : hostWork.byHost.get(hostOf(ref))?.sessions;
        const status = there?.find(({ id }) => id === ref.id)?.status;
        return status !== undefined && status !== "running";
      }),
    [held, sessions, hostWork.byHost],
  );
  useCarriedSessions(live, heldEnded, connectedHostIds, hostSessionPanels.show);

  /** One panel, or a page, has the room of them all. */
  const zoomed = page === null && onShow.zoomed !== null;
  const sidebarShown = !sidebarHidden && !zoomed;
  /** The panel whose own window somebody is in. */
  const inFrontPanel = inFront?.panel ?? null;
  const apart = useMemo(
    () => out.find(({ id }) => id === inFrontPanel),
    [out, inFrontPanel],
  );
  const apartRef = apart?.ref ?? null;
  /** What the keyboard is in: a panel in its own window, the page, or the panel in focus. */
  const front = useMemo<PaneRef | null>(
    () => apartRef ?? page ?? focusedPanel(onShow),
    [apartRef, page, onShow],
  );
  const frontId = front === null ? null : paneId(front);
  /** What is drawn in this window. */
  const drawnHere = useMemo<readonly PaneRef[]>(
    () =>
      page === null
        ? drawnPanels(onShow).filter(
            (ref) => !out.some(({ id }) => id === paneId(ref)),
          )
        : [page],
    [page, onShow, out],
  );
  /** What is on screen, in this window or its own. */
  const visible = useMemo<readonly PaneRef[]>(
    () => [...drawnHere, ...out.map(({ ref }) => ref)],
    [drawnHere, out],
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
  /** A plugin's Settings page, with the plugin's host picked. */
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
  /** Whether one of `sections` of Settings is on screen, itself or in its search, and what only it shows is to be read. */
  const isSettingsShown = (...sections: SettingsSectionId[]): boolean =>
    settingsOnScreen &&
    (settingsSearching || sections.includes(settingsSection));
  /** Who reaches each computer, read only while it is on screen. */
  const devicesSettings = useDevicesSettings(
    DEVICES_DEPS,
    isSettingsShown("computers"),
    listedHosts,
    remoteView,
  );

  /** Opens a panel in the arrangement on show, or a page over it. */
  const splitPlace = useSplitPlace(onShow, arrangements.open);
  const { open: openPanelHere, next: placeNext } = splitPlace;
  useTabPress();
  const {
    openFor,
    isOnShowFor,
    show: showSessionHere,
    reveal,
    at: arrangementAt,
  } = arrangements;
  const openPane = useCallback(
    (ref: PaneRef) => {
      if (isPage(ref)) change((current) => openPage(current, ref));
      else openPanelHere(ref, { host: hostOf(ref) });
    },
    [openPanelHere, change],
  );

  /**
   * What the window does with what a plugin page says to it: a key the page
   * did not take is pressed again here, on its frame, so the desktop's shortcuts work
   * from inside a plugin as from anywhere else; a page's title goes on
   * its panel. Set once - the relay outlives renders,
   * and `commitHeld` is stable.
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
          commitHeld((current) => retitled(current, spec.key, title));
      },
      // The page asked to stay: the next one leaves it.
      keep: (spec) => {
        if (spec.surface === "tab")
          commitHeld((current) => keepPanel(current, spec.key));
      },
    });
  }, [commitHeld]);

  /** Whether a plugin's page goes in the one panel its plugin has for its pages: this PC's plugins' only. */
  const hasOwnPanel = useCallback(
    (ref: PanelRef, host: string): boolean =>
      ref.kind === "plugin" &&
      host === LOCAL_HOST_KEY &&
      plugins.get(ref.plugin)?.pageStrip === true,
    [plugins],
  );

  /**
   * Opens one of a plugin's tabs, or brings it forward: in the plugin's own
   * panel when it declares `pageStrip`, and where the session reads when it
   * does not. Either way, the title it was asked for this time is the one it
   * shows, and `asPreview` leaves it where the next one takes its place.
   */
  const openPluginTab = useCallback(
    (
      plugin: string,
      tab: string,
      params: PluginParams,
      title: string | null,
      asPreview: boolean,
      host: string = LOCAL_HOST_KEY,
      maker?: SessionRef,
    ) => {
      const ref: PanelRef =
        host === LOCAL_HOST_KEY
          ? { kind: "plugin", plugin, tab, params, title }
          : { kind: "plugin", plugin, tab, params, title, host };
      openPanelHere(ref, {
        host,
        keep: !asPreview,
        ...(maker === undefined ? {} : { maker }),
        strip: hasOwnPanel(ref, host),
      });
      if (title !== null)
        commitHeld((current) => retitled(current, paneId(ref), title));
    },
    [hasOwnPanel, commitHeld, openPanelHere],
  );

  const openLinkedPage = useCallback<SessionPanelProps["onOpenLink"]>(
    (host, session, { plugin, tab, params, title }) =>
      openPluginTab(
        plugin,
        tab,
        params as PluginParams,
        title,
        false,
        host,
        sessionRef(session, host),
      ),
    [openPluginTab],
  );
  const pluginIconOf = useCallback(
    (host: string, plugin: string): string | null =>
      pluginsOn(host).get(plugin)?.icon ?? null,
    [pluginsOn],
  );

  useHeldFrames(held);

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

  /** Has a session's host look at its processes and ports while something here shows them. */
  const lookAtPorts = useResourceWatch(
    machineSessions.watch,
    remoteHostLinks.watch,
  );

  /** The web pages on screen. */
  const pagesOnShow = useMemo(
    () =>
      new Set(
        visible.flatMap((ref) =>
          ref.kind === "browser" && ref.page !== undefined ? [ref.page] : [],
        ),
      ),
    [visible],
  );
  useBrowserShowing(browsers, pagesOnShow);

  // Each host decides whether one of its sessions ending is worth a
  // notification, and which window a session's desktop tools open in, and
  // both turn on which of its sessions are actually on screen - which only
  // this side knows (`focusByHost.ts`).
  // Somebody in one window looks at what is in that one, whatever the others show.
  const watched =
    inFront === null ? visible : inFront.panel === null ? drawnHere : [apartRef];
  const visibleSessionKey = JSON.stringify(
    watched.flatMap((ref) =>
      ref?.kind === "session" ? [[hostOf(ref), ref.id] as const] : [],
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
   * The project the focused panel is about, for a web page opened beside it.
   *
   * Derived from `open` inside a memo rather than from `front` in the render
   * body: `front` is an object handed on to helpers further down, and the
   * React Compiler treats anything derived from it as possibly mutated, which
   * costs `openBrowser` its memoization.
   */
  const frontProject = useMemo(() => {
    const ref = apartRef ?? page ?? focusedPanel(onShow);
    if (ref?.kind === "project" || ref?.kind === "terminal") return ref.path;
    if (ref?.kind === "file" || ref?.kind === "files") return ref.root;
    if (ref?.kind === "session" && hostOf(ref) !== LOCAL_HOST_KEY) return null;
    if (ref?.kind === "session")
      return sessionsById.get(ref.id)?.projectPath ?? null;
    return null;
  }, [apartRef, page, onShow, sessionsById]);

  // ---------------------------------------------------------------------------
  // Opening things
  // ---------------------------------------------------------------------------

  const openProject = useCallback(
    (project: Project | null) => {
      if (project) openPane({ kind: "project", path: project.path });
    },
    [openPane],
  );
  /** Gives the keyboard to the panel in focus, once what changed with it is drawn. */
  const keyboardToPanel = useKeyboardToPanel((id) => {
    const shown = browserViews.get(id);
    if (shown === undefined || browserPageBlank(shown)) return false;
    // Somebody who is in a panel's window stays there.
    if (inFrontNow()?.panel != null) return false;
    desktop.send("browser:focus", { id });
    return true;
  });
  /** Gives a panel on show, or one tab of it, a window of its own: where it was let go, or in the middle of the screen. */
  const floatOut = async (
    id: string,
    at?: ScreenPoint,
    float: typeof floatTab = floatPanel,
  ): Promise<void> => {
    const key = arrangements.shown;
    if (key === null) return;
    if (at !== undefined && (await desktop.invoke("panelWindow:dragCancelled")))
      return;
    await panelWindows.float(
      id,
      {
        bounds:
          at === undefined
            ? null
            : { ...FLOAT_SIZE, x: at.x - FLOAT_GRIP.x, y: at.y - FLOAT_GRIP.y },
        state: "normal",
      },
      () => commitAt(key, (current) => float(current, id)),
    );
  };
  /** Puts a panel back from its window, and goes with it. */
  const returnPanel = (id: string): void => {
    void panelWindows.giveBack(id).then(() => {
      desktop.send("panelWindow:show", { name: null });
      keyboardToPanel();
    });
  };
  /** Each gives the keyboard back to where it was when it closes with nothing chosen. */
  const { note: noteForHistory, end: endHistory } =
    useKeyboardReturn(keyboardToPanel);
  const { note: noteForPicker, end: endPicker } =
    useKeyboardReturn(keyboardToPanel);
  const switcherKeyboard = useKeyboardReturn(keyboardToPanel);
  /** A row takes the keyboard as it is pressed, before it is known to be dragged. */
  const rowDragKeyboard = useKeyboardReturn(keyboardToPanel);
  const openHistory = useCallback(() => {
    setHistorySeed("");
    noteForHistory();
    setHistoryError(null);
    setHistoryOpen(true);
  }, [setHistoryError, noteForHistory]);
  /** History closed: on Escape or a press outside the keyboard goes back where it was, or to the panel in focus when that is gone. */
  const closeHistory = useCallback((giveBack: boolean) => {
    setHistoryOpen(false);
    endHistory(giveBack);
  }, [endHistory]);
  /**
   * Settings is a page like any other rather than a modal: it is a place, and a dialog over the window would be one
   * more thing to dismiss before looking at what a setting changed.
   */
  const openSettings = useCallback(
    (section?: SettingsSectionId, host?: string) => {
      if (section !== undefined) {
        setSettingsSection(section);
        setSettingsOpened((count) => count + 1);
      }
      if (host !== undefined) showHostOn("settings", host);
      openPane({ kind: "settings" });
    },
    [openPane, showHostOn],
  );
  /** A local model chosen in the New session dialog before llama.cpp is there: its page takes the dialog's place. */
  const setUpLocalModelsFromLauncher = (): void => {
    newSession.hide();
    openSettings("local-models", newSession.host);
  };

  /**
   * Where the caret should go in the browser - a page's address bar (Ctrl+L,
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

  /** Shows a web page somebody asked for. The page they are in stays, whatever spot it is in. */
  const showWebPage = useCallback(
    (page: number, keep = false) => {
      commit((current) => {
        const inFocus = focusedPanel(current);
        return inFocus?.kind === "browser"
          ? keepPanel(current, paneId(inFocus))
          : current;
      });
      openPanelHere({ kind: "browser", page }, { host: LOCAL_HOST_KEY, keep });
    },
    [commit, openPanelHere],
  );
  /**
   * A new web page, on whichever project the panel in focus is about, so it
   * arrives on that project's last address rather than empty. Main decides
   * that from `browserProjectUrls`; nothing here reads it.
   *
   * A `project` of null asks for an empty page on purpose.
   * `focusAddress` gives the address bar the caret once the page is up, which
   * is what a new empty page is for.
   */
  const openBrowser = useCallback(
    (
      request: {
        url?: string;
        project?: string | null;
        focusAddress?: boolean;
        keep?: boolean;
      } = {},
    ) => {
      const { url, project, focusAddress, keep } = request;
      // Without Chromium's sandbox no page opens, and a panel says how to turn it on.
      if (!browserAvailable) {
        openPane({ kind: "browser" });
        return;
      }
      void browsers
        .open({
          ...(url === undefined ? {} : { url }),
          project: project === undefined ? frontProject : project,
        })
        .then((state) => {
          if (state === null) return;
          showWebPage(state.id, keep);
          if (focusAddress === true || browserPageBlank(state))
            setBrowserFocus({ page: state.id, what: "address" });
        });
    },
    [browsers, browserAvailable, openPane, showWebPage, frontProject],
  );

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
   * it to this PC's loopback, and the browser opens that address.
   */
  const ports = useForwardedPorts(
    useCallback(
      (request: { url: string; project: null }) => {
        setDetails(null);
        openBrowser(request);
      },
      [openBrowser],
    ),
  );

  /**
   * What a plugin asked main for that needs the window: a panel of its own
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
          // Pressed in the plugin's own page, which says itself what stays.
          takeTabPress();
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
            // web page should come back to.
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

  /** Shows a session that was started: in an arrangement of its own, or beside what is on show. */
  const placeSession = useCallback(
    (id: number, beside = false, host: string = LOCAL_HOST_KEY) => {
      const ref = sessionRef(id, host);
      if (beside && arrangements.shown !== null) openPanelHere(ref, { host });
      else showSessionHere(ref);
    },
    [arrangements.shown, openPanelHere, showSessionHere],
  );

  /** Shows a session, or the child of one beside it (`showChildOf`). */
  const openSessionOn = useCallback(
    (host: string, id: number) => {
      const records =
        host === LOCAL_HOST_KEY
          ? sessions
          : (hostWork.byHost.get(host)?.sessions ?? []);
      const session = records.find((each) => each.id === id);
      if (session === undefined) return;
      const parent = records.find((each) => each.id === session.parentId);
      // One whose parent has ended stands on its own, as it does in the list.
      if (parent?.status !== "running") showSessionHere(sessionRef(id, host));
      else
        arrangements.showBeside(
          sessionRef(id, host),
          sessionRef(parent.id, host),
        );
      keyboardToPanel();
    },
    [
      sessions,
      hostWork.byHost,
      showSessionHere,
      arrangements,
      keyboardToPanel,
    ],
  );
  const openSession = useCallback(
    (id: number) => openSessionOn(LOCAL_HOST_KEY, id),
    [openSessionOn],
  );
  useEffect(() => {
    focusSessionRef.current = openSession;
  }, [openSession]);

  /**
   * A terminal in `path`: a plain shell, no `claude`, beside what is on show.
   * The id is this window's; the shell is opened when its panel first draws, or
   * joined where `terminal` names one that is open on the host already.
   */
  const nextTerminalId = useRef(1);
  const terminalOpened = useCallback(
    (id: number, pterm: number) =>
      commitHeld((current) =>
        refreshPanels(current, (ref) =>
          ref.kind === "terminal" && ref.id === id ? { ...ref, pterm } : ref,
        ),
      ),
    [commitHeld],
  );
  // What a panel is saved by, once its host has listed the terminal it shows.
  useLearnStarts(held, commitHeld, plainTerminals);
  const nextTerminalNumber = useCallback((): number => {
    // Panels the last run left have numbers of its own.
    const id = Math.max(
      nextTerminalId.current,
      ...terminalPanels(held).map((panel) => panel.id + 1),
    );
    nextTerminalId.current = id + 1;
    return id;
  }, [held]);
  const openTerminal = useCallback(
    (
      path: string,
      host: string = LOCAL_HOST_KEY,
      terminal?: Pick<PlainTerminal, "id" | "startedAtMs">,
    ) => {
      const id = nextTerminalNumber();
      const ref: PanelRef = {
        kind: "terminal",
        id,
        path,
        ...(terminal === undefined ? {} : { pterm: terminal.id }),
        ...(terminal?.startedAtMs == null
          ? {}
          : { startedAtMs: terminal.startedAtMs }),
        ...(host === LOCAL_HOST_KEY ? {} : { host }),
      };
      openPanelHere(ref, { host });
    },
    [openPanelHere, nextTerminalNumber],
  );

  /** What the last start from a project's row or page left: each start clears what the one before it did. */
  const startFailure = useStartFailure({
    error: sessionState.launchError,
    dismiss: sessionState.dismissLaunchError,
  });
  const { begin: beginStart, fail: failStart } = startFailure;
  const launch = useCallback(
    async (project: Project, place: PlaceStarted = placeSession) => {
      beginStart({ path: project.path, name: project.name });
      setLaunchingPath(project.path);
      try {
        const id = await sessionState.launch(
          project,
          launchBox.current,
        );
        if (id !== null) place(id);
      } finally {
        setLaunchingPath(null);
      }
    },
    [sessionState, placeSession, beginStart],
  );

  /**
   * A project's `+` or Start on a host on another computer: started there
   * through its own bridge, and given a panel here like any launch.
   */
  const { adopt: adoptThere, forget: forgetThere } = hostWork;
  const launchOn = useCallback(
    async (
      host: string,
      project: Project,
      place: PlaceStarted = placeSession,
    ) => {
      if (host === LOCAL_HOST_KEY) {
        await launch(project, place);
        return;
      }
      setLaunchingPath(project.path);
      beginStart();
      try {
        const { cols, rows } = estimateGrid(
          launchBox.current,
        );
        const record = await bridgeFor(host).invoke("session:start", {
          cwd: project.path,
          projectPath: project.path,
          name: project.name,
          cols,
          rows,
        });
        adoptThere(host, record);
        place(record.id, false, host);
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
    [launch, adoptThere, placeSession, beginStart, failStart],
  );

  /**
   * A project's `+` menu or its page's chevron: a session there on the agent
   * CLI picked, named in the request. A failure is said over the panels, and
   * on the project's page, as a plain start's is.
   */
  const launchPicked = useCallback(
    async (
      host: string,
      project: Project,
      backend: string,
      place: PlaceStarted = placeSession,
    ) => {
      setLaunchingPath(project.path);
      beginStart();
      try {
        const { cols, rows } = estimateGrid(
          launchBox.current,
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
        adoptSession(host, launched.session);
        place(launched.session.id, false, host);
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
    [adoptSession, placeSession, beginStart, failStart],
  );

  /**
   * The user's answer to the front session request. Main launches what it
   * holds for the request; the window sends only the answer and the grid of
   * the panel the session lands in, and places what comes back like any launch.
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
          launchBox.current,
        );
        const on = frontSessionAsk.host;
        const record = await bridgeFor(on).invoke("plugins:session", {
          requestId,
          start: true,
          cols,
          rows,
        });
        if (record !== null) {
          adoptSession(on, record);
          placeSession(record.id, false, on);
        }
        next();
      } catch (err: unknown) {
        setSessionAskState({ busy: false, error: readable(err) });
      }
    },
    [
      frontSessionAsk,
      sessionAskState.error,
      adoptSession,
      placeSession,
    ],
  );

  /** A profile launch lands exactly the way a project launch does, or beside what is on show. */
  const launchProfile = useCallback(
    async (profile: Profile, beside = false) => {
      const session = await profileState.launch(
        profile,
        launchBox.current,
      );
      if (!session) return;
      sessionState.adopt(session);
      placeSession(session.id, beside);
    },
    [profileState, sessionState, placeSession],
  );

  /**
   * A conversation from History resumed on host `on`, in the folder it ran in:
   * a session like any other once it exists, placed in a new panel. The host
   * decided whether it could be reopened and built its `--resume`. Resolves
   * to the sentence a refusal gave, or null.
   */
  const historyGrid = useCallback(
    () => estimateGrid(launchBox.current),
    [],
  );
  const adoptResumed = useCallback(
    (on: string, record: SessionRecord) => {
      adoptSession(on, record);
      placeSession(record.id, false, on);
    },
    [adoptSession, placeSession],
  );
  /**
   * A background session's Open and Stop, in its Details. Open shows
   * it in a new panel running its agent's own attach, placed like a resume;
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
  /** One resume at a time, from the palette, its Stopped group or a conversation page. */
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
          here: isHeld(held, paneId(sessionRef(record.id, host))),
        });
        ids.set(key, record.id);
      }
      return { shown, ids };
    },
    [hostWork.byHost, sessionState.sessions, sessionState.activity, held],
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

  /** A conversation read-only in a page, at `at` when a matched line was chosen. */
  const openConversation = useCallback(
    (session: HistorySession, at: HistoryMatchLine | null) => {
      const find = history.query.trim();
      openPane({
        ...conversationPage(session, historyHost),
        ...(at === null ? {} : { at: at.uuid }),
        ...(find === "" ? {} : { find }),
      });
    },
    [openPane, history.query, historyHost],
  );

  /** A child's conversation, from its parent's, as a page of its own on the parent's host. */
  const readChild = useCallback(
    (page: ConversationRef, child: HistorySession) => {
      openPane({
        kind: "conversation",
        sessionId: child.sessionId,
        title: historyTitle(child),
        project: child.project,
        ...(child.agent === undefined ? {} : { agent: child.agent }),
        ...(child.backend === undefined ? {} : { backend: child.backend }),
        ...(page.host === undefined ? {} : { host: page.host }),
      });
    },
    [openPane],
  );

  /** The session running a conversation now on the host of `page`, by its sessions' records, or undefined. */
  const conversationRecord = useCallback(
    (page: ConversationRef, conversationId: string) => {
      const host = hostOf(page);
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
    (page: ConversationRef, conversationId: string) =>
      conversationRecord(page, conversationId) !== undefined,
    [conversationRecord],
  );
  /** A conversation page's Show: the session running its conversation, where it is, or in its own arrangement. */
  const showConversation = useCallback(
    (page: ConversationRef) => {
      const id = conversationRecord(page, page.sessionId);
      if (id === undefined) return;
      openSessionOn(hostOf(page), id);
    },
    [conversationRecord, openSessionOn],
  );

  /** A conversation page's Rename: named on its host, and the page takes the name. Resolves to the sentence a refusal gave, or null. */
  const renameConversation = useCallback(
    (page: ConversationRef, name: string | null): Promise<string | null> =>
      bridgeFor(hostOf(page))
        .invoke("history:rename", { sessionId: page.sessionId, name })
        .then(
          (updated) => {
            if (updated !== null) {
              change((current) =>
                current.page?.kind === "conversation" &&
                paneId(current.page) === paneId(page)
                  ? openPage(current, {
                      ...current.page,
                      title: historyTitle(updated),
                    })
                  : current,
              );
            }
            return null;
          },
          (err: unknown) => readable(err),
        ),
    [change],
  );

  /** Where the launcher's session goes: beside what is on show once the picker opened it. */
  const { ask: askBeside, take: takePlace } = useStartBeside({
    launcherOpen: newSession.open,
    hold: splitPlace.hold,
    clear: placeNext,
    place: placeSession,
  });
  /** What the launcher was showing when Start was pressed. */
  const startChosen = useCallback(
    async (choice: LaunchChoice) => {
      const on = newSession.host;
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
        launchBox.current,
      );
      if (launched === null) return;
      adoptSession(on, launched.session);
      takePlace()(launched.session.id, choice.beside, on);
      firstTurn.launched(on, launched.session.id);
      newSession.hide();
    },
    [
      newSession,
      adoptSession,
      takePlace,
      firstTurn,
    ],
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
          launchBox.current,
          host,
        )
        .then((launched) => {
          if (launched === null) return;
          adoptSession(host, launched.session);
          placeSession(launched.session.id, false, host);
        });
    };
  }, [
    newSession,
    adoptSession,
    placeSession,
  ]);

  /** Whether step 5 of the walkthrough holds the main area. */
  const walkthroughShown = walkthroughInShell(settings?.walkthrough ?? null);
  /** Nothing is on show: the home screen, in place of the panels. */
  const empty =
    arrangements.settled && arrangements.shown === null && page === null;
  /** The sessions a lost session's Restore asked for, ticked when the restore offer opens. */
  const [restoreChosen, setRestoreChosen] = useState<readonly number[] | null>(
    null,
  );

  /**
   * Reopens sessions a crash took, each where it was in every arrangement that
   * has it. Unasked is the `restoreWithoutAsking` path, which
   * also says afterwards that it happened. Only a pick from the offer comes
   * back without its agent (`withoutAgent`): nobody chose that for one restored
   * unasked, so the host refuses it, naming its agent's problem.
   */
  const resumeLost = useCallback(
    async (chosen: readonly RestorePick[], unasked = false) => {
      if (restoreOffer === null) return;
      const picks = chosen.map(({ id, withoutAgent, withoutProfile }) => ({
        id,
        ...estimateGrid(launchBox.current),
        ...(withoutAgent === true ? { withoutAgent } : {}),
        ...(withoutProfile === true ? { withoutProfile } : {}),
      }));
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
      wentOn(pairs, LOCAL_HOST_KEY);
      arrangements.replace(pairs, LOCAL_HOST_KEY);
      change((current) =>
        current.page?.kind === "restore" ? closePage(current) : current,
      );
      const [first] = restoredToShow(result, sessions);
      if (first !== undefined) arrangements.showLast(sessionRef(first));
    },
    [
      restoreOffer,
      restoreLost,
      sessionState,
      sessions,
      arrangements,
      wentOn,
      change,
      keepStopped,
    ],
  );

  /*
   * The offer, acted on once settings say how: a page over the
   * arrangement, or - with `restoreWithoutAsking` - every session reopened straight
   * away and the offer never drawn. Those that cannot come back are asked for
   * too, so main says why in the same answer.
   */
  const restoreUnasked =
    settings === null ? null : settings.restoreWithoutAsking;
  const actedOn = useRef<RestoreOffer | null>(null);

  /**
   * A lost session's Restore: the restore offer, with only that session
   * ticked, through the one restore path there is.
   */
  const restoreSession = useCallback(
    (id: number) => {
      setRestoreChosen([id]);
      openPane({ kind: "restore" });
    },
    [openPane],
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
    else openPane({ kind: "restore" });
  }, [restoreOffer, restoreUnasked, resumeLost, openPane]);
  /*
   * A read of the offer that failed opens the same page, saying so, whatever
   * `restoreWithoutAsking` says: nothing can be reopened unasked from an
   * offer nobody could read. Once per failure: a Try again that fails again
   * leaves the page where it is, or closed if it was set aside.
   */
  const openRestore = useCallback(
    () => openPane({ kind: "restore" }),
    [openPane],
  );
  useOpenOnFailedRead(restoreUnread, settingsLoaded, openRestore);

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
    [blankProfile, setProfileRequest, setSidebarHidden, setSidebarView],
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
   * A session's panel. The process gets a say: main confirms before ending a live
   * session, and the panel stays if the answer is no.
   */
  const closeSession = useCallback(
    (id: number) => {
      const leaveGroups = latestGroups.current?.closing(sessionRef(id));
      void sessionState.close(id).then((closed) => {
        if (!closed) return;
        leaveGroups?.();
        sessionChats.close(LOCAL_HOST_KEY, id);
        change((current) => closeEverywhere(current, paneId(sessionRef(id))));
      });
    },
    [sessionState, change],
  );

  /** Ends and forgets a session on a host on another computer; false where the answer was no. */
  const endRemoteSession = useCallback(
    async (host: string, id: number): Promise<boolean> => {
      const { closed } = await bridgeFor(host).invoke("session:close", { id });
      if (!closed) return false;
      disposeTerminal(id, host);
      sessionChats.close(host, id);
      forgetThere(host, id);
      return true;
    },
    [forgetThere],
  );

  /**
   * A session's panel on a host on another computer. That host asks first,
   * naming itself, through the window's confirmation; the panel stays if the
   * answer is no.
   */
  const closeRemoteSession = useCallback(
    (host: string, id: number) => {
      const leaveGroups = latestGroups.current?.closing(sessionRef(id, host));
      void endRemoteSession(host, id).then((closed) => {
        if (!closed) return;
        leaveGroups?.();
        change((current) =>
          closeEverywhere(current, paneId(sessionRef(id, host))),
        );
      });
    },
    [endRemoteSession, change],
  );

  /** The version picked in each open artifact that does not show its newest, by panel. */
  const [pickedVersions, setPickedVersions] = useState<
    ReadonlyMap<string, number>
  >(new Map());
  const pickVersion = useCallback(
    (panel: string, version: number | null) =>
      setPickedVersions((current) => {
        const next = new Map(current);
        if (version === null) next.delete(panel);
        else next.set(panel, version);
        return next;
      }),
    [],
  );
  const artifactOf = (ref: ArtifactRef): KeptArtifact | undefined =>
    artifacts.get(hostOf(ref))?.find((each) => each.id === ref.artifact);
  /** Opens a page a session's chat names beside it, at the version named. */
  const openPublished = useCallback(
    (host: string, session: number, { id, version }: Published) => {
      const ref = artifactRef(host, id);
      const newest = artifacts.get(host)?.find((each) => each.id === id);
      pickVersion(paneId(ref), newest?.version === version ? null : version);
      openPanelHere(ref, { host, maker: sessionRef(session, host) });
    },
    [artifacts, pickVersion, openPanelHere],
  );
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
   * new session in the same panel, sized for it, and the ended one is
   * closed. The sentence a refusal gave, or null; null itself while another
   * resume is in flight.
   */
  const resumeEnded = useCallback(
    (host: string, ended: SessionRecord, conversation: EndedConversation) => {
      const panel = paneId(sessionRef(ended.id, host));
      return resumeOnce(panel, () =>
        resumeConversation(host, conversation.id, conversation.agent, {
          ended: ended.id,
          warn: (warnings) => setResumeWarning(warnings.join(" ")),
          grid: () =>
            estimateGrid(
              panelBodies.current.get(panel) ??
                windowsOpen.get(panel)?.slot ??
                launchBox.current,
            ),
          adopt: (_, record) => {
            const local = host === LOCAL_HOST_KEY;
            goOnInPlace(host, ended.id, record, {
              adopt: (resumed) => adoptSession(host, resumed),
              isHeld: isHeld(held, panel),
              replace: (pairs, on) => {
                wentOn(pairs, on);
                arrangements.replace(pairs, on);
              },
              show: showSessionHere,
              close: (id) =>
                local ? sessionState.close(id) : endRemoteSession(host, id),
            });
          },
        }),
      );
    },
    [
      held,
      resumeOnce,
      resumeConversation,
      sessionState,
      adoptSession,
      arrangements,
      wentOn,
      showSessionHere,
      endRemoteSession,
      setResumeWarning,
      windowsOpen,
    ],
  );
  /** What an ended session's panel is given for its Resume: nothing where there is no conversation to resume. */
  const resumeOf = (host: string, session: SessionRecord) => {
    const conversation = endedConversation(session);
    if (conversation === null) return {};
    return { onResume: () => resumeEnded(host, session, conversation) };
  };

  /** The session a panel ref names, as this window has it. */
  const sessionOfRef = useCallback(
    (ref: { id: number; host: string }): SessionRecord | undefined =>
      ref.host === LOCAL_HOST_KEY
        ? sessionsById.get(ref.id)
        : remoteSessionOf(ref.host, ref.id),
    [sessionsById, remoteSessionOf],
  );
  /** A session and those it was started by, nearest first, for as long as each one runs. */
  const sessionLine = useCallback(
    (host: string, session: number): SessionRef[] => {
      const line = [sessionRef(session, host)];
      let above = sessionOfRef({ id: session, host })?.parentId;
      while (
        above != null &&
        !line.some(({ id }) => id === above) &&
        sessionOfRef({ id: above, host })?.status === "running"
      ) {
        line.push(sessionRef(above, host));
        above = sessionOfRef({ id: above, host })?.parentId;
      }
      return line;
    },
    [sessionOfRef],
  );
  /** What an agent closed whose Undo still stands, and how many are opening pages that have no panel yet: agents, and Back or Forward. */
  const [closedByAgent, setClosedByAgent] = useState<readonly PanelRef[]>([]);
  const [pagesOpening, setPagesOpening] = useState(0);
  const setOpening = useCallback(
    (isOpening: boolean) =>
      setPagesOpening((count) => count + (isOpening ? 1 : -1)),
    [],
  );
  const heldForPages = useMemo(
    () => (closedByAgent.length === 0 ? held : [...held, ...closedByAgent]),
    [held, closedByAgent],
  );
  usePagePanels({
    views: browserViews,
    openings: browsers.openings,
    held: heldForPages,
    settled: arrangements.settled && pagesOpening === 0,
    place: (page, opening) => {
      const ref = { kind: "browser", page: page.id } as const;
      const from =
        opening?.from == null
          ? null
          : paneId({ kind: "browser", page: opening.from });
      if (from !== null && isHeld(held, from))
        change((current) =>
          openFromPage(current, ref, from, opening?.background === false),
        );
      else if (page.openerSession !== null && page.openerRunning)
        openFor(ref, sessionLine(LOCAL_HOST_KEY, page.openerSession));
      else openPanelHere(ref, { host: LOCAL_HOST_KEY, focus: false });
    },
    close: browsers.close,
  });
  // A page's window that closed gives the keyboard back to the page, and a
  // press in a page is one in its panel, which the window itself never sees.
  useEffect(() => {
    const focus = (page: number): void => {
      const id = paneId({ kind: "browser", page });
      commit((current) => (holdsPanel(current, id) ? focusPanel(current, id) : current));
    };
    const offs = [
      desktop.on("browser:pressed", ({ id }) => focus(id)),
      desktop.on("browser:opened", ({ state, background }) => {
        if (!background) focus(state.id);
      }),
    ];
    return () => {
      for (const off of offs) off();
    };
  }, [commit]);
  const markAgentBad = useCallback((key: string, bad: boolean) => {
    setBadAgentPages((current) => {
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

  const forgetAgentPage = useCallback(
    (page: string) => {
      forgetAgentDraft(page);
      markAgentBad(page, false);
      markDocDirty(page, false);
    },
    [markAgentBad, markDocDirty],
  );
  const endSession = useCallback(
    (host: string, id: number) =>
      host === LOCAL_HOST_KEY ? closeSession(id) : closeRemoteSession(host, id),
    [closeSession, closeRemoteSession],
  );
  /** Why the last choice in a panel's menu was not done. */
  const [menuError, setMenuError] = useState<string | null>(null);
  /**
   * Opens `program`'s own sign-in on `host` in a terminal panel, once the host
   * has started it: `leave` then takes away what would cover it.
   */
  const connectProvider = useCallback(
    (host: string, program: string, leave?: () => void) => {
      void connectionTo(host)
        .then((connection) =>
          connection.request("agents:connectProvider", {
            backend: program,
            cols: 100,
            rows: 30,
          }),
        )
        .then(
          ({ terminal }) => {
            leave?.();
            openTerminal(terminal.folder, host, terminal);
          },
          (error: unknown) => {
            leave?.();
            setMenuError(readable(error));
          },
        );
    },
    [openTerminal],
  );
  /** The group a session stands for itself in, by the key of its arrangement, or null. */
  const groupIn = (
    key: string | null | undefined,
    ref: SessionRef,
  ): { host: string; group: string } | null => {
    const at = key == null ? undefined : arrangements.all.get(key);
    return at?.group === undefined ||
      !sessionsOf(at.arrangement, parentOf).some((each) =>
        isSameSession(each, ref),
      )
      ? null
      : { host: at.host, group: at.group };
  };
  const closing = useClosing({
    arrangements,
    takeOut: (key, ref) => {
      const at = groupIn(key, ref);
      if (at !== null) latestGroups.current?.takeOut(at.host, at.group, ref);
      return at !== null;
    },
    hasEnded: useCallback(
      (ref: SessionRef) =>
        sessionOfRef({ id: ref.id, host: hostOf(ref) })?.status !== "running",
      [sessionOfRef],
    ),
    forget: useCallback(
      (ref: SessionRef) => endSession(hostOf(ref), ref.id),
      [endSession],
    ),
    closePage: browsers.close,
    notNow,
    forgetAgentPage,
    onProblem: setMenuError,
  });
  const panelKeys = usePanelKeys({
    onShow,
    covered: page !== null,
    commit,
    close: closing.close,
    float: (id) => void floatOut(id),
    keyboardToPanel,
    onSplit: (edge) =>
      openPicker(edge === "right" ? "Open beside" : "Open below", edge),
    gap: settings?.paneGap ?? DEFAULT_SETTINGS.paneGap,
  });
  const panelKey = panelKeyIn(settings?.panelKey ?? null, isMac());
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
    [setMenuError],
  );
  const setSessionNotify = sessionState.setNotify;
  /** What a choice in a session's own menu does. */
  const onSessionMenu = useCallback(
    (ref: { id: number; host: string }, item: string) => {
      if (item === END_SESSION) {
        endSession(ref.host, ref.id);
        return;
      }
      if (item === SESSION_DETAILS) {
        setDetails({ host: ref.host, id: paneId(sessionRef(ref.id, ref.host)) });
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
      endSession,
      sessionOfRef,
      setSessionNotify,
      adoptThere,
      serversUnder,
      askToShare,
      openLink,
      setMenuError,
    ],
  );

  /** A panel's drag starting or ending. */
  const { setSuppressed: suppressBrowsers, setDividerHeld } = browsers;
  // A native view paints over where it would land and over what follows the
  // pointer, so it stands down for the length of the gesture.
  const onPanelDragging = useCallback(
    (dragging: boolean) => suppressBrowsers("panel-drag", dragging),
    [suppressBrowsers],
  );

  const endDrag = useRef<(() => void) | null>(null);
  /** A panel is dragged by its header, which may be let go outside the window. */
  const onHeaderDragging = useCallback(
    (dragging: boolean) => {
      onPanelDragging(dragging);
      endDrag.current?.();
      endDrag.current = dragging ? followDrag(window) : null;
    },
    [onPanelDragging],
  );

  // ---------------------------------------------------------------------------
  // The keyboard
  // ---------------------------------------------------------------------------

  /** What the header's arrows do, for the keys and the mouse (`goInPanel`). */
  const goInPanelRef = useRef<(id: string | null, way: TrailWay) => boolean>(
    () => false,
  );
  /** What Ctrl+Tab does, for a web page that has the keyboard. */
  const goToTabRef = useRef<(step: 1 | -1) => void>(() => undefined);
  const trails = useTrails({
    browsers,
    scroll: panelWindows.scroll,
    setOpening,
    keyboardToPanel,
    // It comes back where it was read, and not where it was first opened at.
    onBack: useCallback((ref: PanelRef) => {
      if (ref.kind !== "file") return;
      setFileReveals((current) => {
        const next = new Map(current);
        return next.delete(fileKey(ref.path, hostOf(ref))) ? next : current;
      });
    }, []),
  });
  useLearnAddresses(held, browserViews, commitHeld);

  /**
   * What a browser key does, from wherever it was pressed: here with the caret
   * in a page's bar, or in a page, where main reads it and sends
   * `browser:command`. One place, so the two cannot differ. `id` is the page
   * the key was meant for: the one in focus, or the page it was pressed in.
   */
  const runBrowserCommand = useCallback(
    (id: number | null, command: BrowserCommand) => {
      if (command === "new-page") {
        openBrowser({ project: null, focusAddress: true });
        return;
      }
      if (command === "reopen-page") {
        void browsers.reopen().then((state) => {
          if (state !== null) showWebPage(state.id);
        });
        return;
      }
      const page = id === null ? undefined : browserViews.get(id);
      if (page === undefined) return;
      switch (command) {
        case "next-tab":
        case "previous-tab":
          goToTabRef.current(command === "next-tab" ? 1 : -1);
          return;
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
          goInPanelRef.current(paneId({ kind: "browser", page: page.id }), "back");
          return;
        case "forward":
          goInPanelRef.current(
            paneId({ kind: "browser", page: page.id }),
            "forward",
          );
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
    [openBrowser, browsers, browserViews, showWebPage, toggleConsole],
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
   * panel in focus is a web page (`shared/browserKeys.ts` has
   * the list). In capture so a focused terminal does not eat them - but gated,
   * because Ctrl+L is *clear the screen* in every shell the desktop hosts and
   * stealing it from a session would be a worse bug than not having the
   * shortcut. A menu or a dialog open has the keys to itself.
   */
  /** The web page in focus, or null. */
  const frontPage = front?.kind === "browser" ? (front.page ?? null) : null;
  useWindowKeys((event, view) => {
    if (frontPage === null) return;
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
    if (command === null || keysTaken(view)) return;
    // Escape here is the focused field's: the address bar's, the find field's.
    if (COMMANDS_FOR_THE_PAGE_ONLY.has(command)) return;
    if (view.document.activeElement?.closest(".xterm")) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat && !COMMANDS_THAT_REPEAT.has(command)) return;
    runBrowserCommand(frontPage, command);
  });

  /** Where a panel that is drawn stands, its own window before this one. */
  const trailAt = (id: string): { ref: PanelRef; at: TrailAt } | null => {
    const away = out.find((panel) => panel.id === id);
    if (away !== undefined)
      return {
        ref: away.ref,
        at: {
          arrangement: arrangementAt(away.key),
          commit: (op) => commitAt(away.key, op),
          isOut: true,
        },
      };
    const ref = drawnPanels(onShow).find((each) => paneId(each) === id);
    return ref === undefined || page !== null
      ? null
      : { ref, at: { arrangement: onShow, commit, isOut: false } };
  };
  /** One step along a panel's trail. False for a panel that has none. */
  const goInPanel = (id: string | null, way: TrailWay): boolean => {
    const there = id === null ? null : trailAt(id);
    const trail = there && trails.of(there.ref, there.at);
    if (trail == null) return false;
    (way === "back" ? trail.onBack : trail.onForward)?.();
    return true;
  };
  useEffect(() => {
    goInPanelRef.current = goInPanel;
  });
  usePointerTrail((at, way) => {
    goInPanel(
      at === null
        ? frontId
        : "under" in at
          ? at.under
          : ([...windowsOpen].find(([, { view }]) => view === at.window)?.[0] ??
            null),
      way,
    );
  });
  // A web page's keys are the browser's, above.
  useWindowKeys((event, view) => {
    if (front === null || (front.kind === "browser" && front.page !== undefined))
      return;
    const way = browserKeyCommand(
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
    if ((way !== "back" && way !== "forward") || keysTaken(view)) return;
    // Text that is not saved has the keys while they are in it.
    if (
      front.kind === "file" &&
      docDirty.has(fileKey(front.path, hostOf(front))) &&
      view.document.activeElement?.tagName === "TEXTAREA"
    )
      return;
    if (!goInPanel(frontId, way)) return;
    event.preventDefault();
    event.stopPropagation();
  });

  /** The folder the panel in focus is about, or the session it belongs to, and the host it is on. */
  const frontPlace = useMemo((): FolderAt | null => {
    for (const ref of [front, sessionInFocus(onShow)]) {
      const path = folderOf(ref, sessionsById, remoteSessionOf);
      if (ref !== null && path !== null) return { host: hostOf(ref), path };
    }
    return null;
  }, [front, onShow, sessionsById, remoteSessionOf]);
  const frontFolder = frontPlace?.path ?? null;
  /** The host of what is in front, connected or not. */
  const frontRefHost = front === null ? LOCAL_HOST_KEY : hostOf(front);
  /** That host while the window is connected to it; this PC otherwise. */
  const frontHost = connectedHostIds.includes(frontRefHost)
    ? frontRefHost
    : LOCAL_HOST_KEY;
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
              adoptSession(host, started);
              placeSession(started.id, true, host);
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

  // ---------------------------------------------------------------------------
  // Files
  // ---------------------------------------------------------------------------

  /** The panels that were in front, the latest first. */
  const recentPanels = useRecentPanels(front);
  /** The file last in front, which the tree marks. */
  const lastFile = recentPanels.find((ref) => ref.kind === "file");

  /** The file panels on screen: the ones read, re-read and watched. */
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
  /** This PC's empty states' New session: this PC's launcher, whatever host is in front. */
  const openLocalLauncher = useCallback(() => {
    const { folder, host } = launchTarget(LOCAL_HOST_KEY, {
      host: frontRefHost,
      folder: frontFolder,
    });
    showLauncher(folder, host);
  }, [showLauncher, frontRefHost, frontFolder]);
  /** The folder trees on screen. */
  const shownTrees = useMemo(
    () =>
      visible.flatMap((ref) =>
        ref.kind === "files" ? [{ root: ref.root, host: hostOf(ref) }] : [],
      ),
    [visible],
  );
  const files = useFiles({
    front:
      frontPlace === null
        ? null
        : { root: frontPlace.path, host: frontPlace.host },
    shown: shownFiles,
    trees: shownTrees,
    hosts: startableHosts,
    revision: discovery,
  });
  const { noteOpened, loadListing } = files;

  /** Whether long lines wrap in a file - a setting, so it holds for the next file and the next start. */
  const filesWrap = settings?.filesWrap ?? DEFAULT_SETTINGS.filesWrap;
  const setFilesWrap = useCallback(
    (wrap: boolean) => writeSettings({ filesWrap: wrap }),
    [writeSettings],
  );

  /** A project's folder tree, in a panel. */
  const openFilesAt = useCallback(
    (project: Pick<Project, "path">, host: string = LOCAL_HOST_KEY) =>
      openPanelHere(
        {
          kind: "files",
          root: project.path,
          ...(host === LOCAL_HOST_KEY ? {} : { host }),
        },
        { host, keep: true },
      ),
    [openPanelHere],
  );

  /**
   * The folder a note is saved, snapshotted and wikilinked as part of: the
   * deepest one the desktop knows that holds it. A README under a workspace's
   * `repos/app` belongs to `app` - the workspace's own write guard refuses
   * `repos/` outright, for exactly that reason.
   */
  const scopeOf = useCallback(
    (ref: FileRef): string => {
      const lower = ref.path.toLowerCase();
      let best = ref.root;
      for (const scope of files.scopes.get(hostOf(ref)) ?? []) {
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
    [files.scopes],
  );

  const setDocMode = (ref: FileRef, mode: DocumentMode): void => {
    setDocModes((current) =>
      new Map(current).set(fileKey(ref.path, hostOf(ref)), mode),
    );
    // Editing a file keeps it, as every editor does: the next single click
    // must not replace a panel with a draft in it.
    if (mode === "edit")
      commit((current) => keepPanel(current, paneId(ref)));
  };
  /**
   * A file, opened to be read beside the session changing it: a single click
   * leaves it where the next one takes its place, a double click or Ctrl+P
   * keeps it.
   */
  const openFileAt = useCallback(
    (
      root: string,
      path: string,
      keep: boolean,
      at?: QuickOpenAt | { line: number; term: null; focus: false },
      host: string = LOCAL_HOST_KEY,
    ) => {
      // A file of another host's carries it, so its panel reads and writes there.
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
      showItself(host, path);
      openPanelHere(ref, { host, keep });
      noteOpened({ root, path, host });
    },
    [openPanelHere, noteOpened, showItself],
  );

  /** Opens what a link in the note `from` leads to: a file beside it, at the place the link says, or a folder in Files. */
  const openLinked = (
    from: FileRef,
    host: string,
    linked: string,
    { heading, line, isFolder }: LinkPlace,
  ): void => {
    setLinkProblem(null);
    const scopes = (): Promise<ReadonlyArray<{ path: string }>> =>
      bridgeFor(host).invoke("content:scopes");
    if (isFolder) {
      void scopes()
        .catch(() => [])
        .then((known) => {
          const root = folderRoot(
            linked,
            known.map(({ path }) => path),
          );
          if (root === null) {
            setLinkProblem("Files shows only folders in your projects.");
            return;
          }
          openFolder(root, host, linked);
          openFilesAt({ path: root }, host);
        });
      return;
    }
    void chatFile(linked, from.root, scopes).then(({ root, path }) => {
      const ref: FileRef = {
        kind: "file",
        root,
        path,
        ...(host === LOCAL_HOST_KEY ? {} : { host }),
      };
      const key = fileKey(path, host);
      // Only the text has lines, and only the page has headings.
      const mode = docModes.get(key) ?? "preview";
      if (documentKind(path) !== null) {
        if (line !== null && mode === "preview") setDocMode(ref, "source");
        if (line === null && heading !== null && mode === "source")
          setDocMode(ref, "preview");
      }
      setFileReveals((current) => {
        const next = new Map(current);
        if (line !== null) next.set(key, { line, term: null, focus: false });
        else if (heading !== null) next.set(key, { heading });
        else next.delete(key);
        return next;
      });
      showItself(host, path);
      openPanelHere(ref, { host, keep: true });
      noteOpened({ root, path, host });
    });
  };

  /**
   * Opens a file of a session beside it: one its chat names, at the changed
   * line where one is known, or on what was changed in `edited`, a path of its
   * list of changed files.
   */
  const openSessionFile = useCallback(
    (
      host: string,
      { id, cwd }: Pick<SessionRecord, "id" | "cwd">,
      named: string,
      line: number | null,
      edited: string | null,
    ) => {
      void chatFile(named, cwd, () =>
        bridgeFor(host).invoke("content:scopes"),
      ).then(({ root, path }) => {
        setFileReveals((current) => {
          const next = new Map(current);
          if (line === null) next.delete(fileKey(path, host));
          else next.set(fileKey(path, host), { line, term: null, focus: false });
          return next;
        });
        if (edited === null) showItself(host, path);
        else showChanges(host, path, { session: id, path: edited });
        openPanelHere(
          {
            kind: "file",
            root,
            path,
            ...(host === LOCAL_HOST_KEY ? {} : { host }),
          },
          { host, maker: sessionRef(id, host) },
        );
      });
    },
    [openPanelHere, showChanges, showItself],
  );
  const openChatFile = useCallback<SessionPanelProps["onOpenFile"]>(
    (host, session, named, line) =>
      openSessionFile(host, session, named, line, null),
    [openSessionFile],
  );
  const openEdits = useCallback<SessionPanelProps["onOpenEdits"]>(
    (host, session, { path, file }) =>
      openSessionFile(host, session, file ?? path, null, path),
    [openSessionFile],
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
  const sessionNameOn = useCallback(
    (host: string, id: number): string => {
      const record =
        host === LOCAL_HOST_KEY
          ? sessionsById.get(id)
          : remoteSessionOf(host, id);
      return record === undefined
        ? `Session ${String(id)}`
        : sessionLabel(record);
    },
    [sessionsById, remoteSessionOf],
  );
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
      locateProgram: async (host, backend, path) => {
        const { error } = await bridgeFor(host).invoke("setup:locateBackend", {
          backend,
          path,
        });
        if (error !== null) throw new Error(error);
      },
      setPlugin: async (host, path, which, on) => {
        await bridgeFor(host).invoke(
          which === "on" ? "plugins:setEnabled" : "plugins:setTools",
          { path, enabled: on },
        );
      },
      heldStarts: (host) =>
        (hostNoticesSource.get().get(host)?.notices ?? [])
          .filter((notice) => notice.limit === "starts")
          .map((notice) => notice.parentId),
      allowMore: async (host, session) => {
        if ((await hostNoticesSource.allowMore(host, session)) === 0)
          throw new Error("no limit on its starts holds it now");
      },
      setPluginSetting: async (host, plugin, key, value) => {
        await bridgeFor(host).invoke("plugins:setSetting", { plugin, key, value });
      },
      sessionName: sessionNameOn,
      raise: (title, detail, undo, about) =>
        raiseAgentToast(title, detail, undo, undefined, "Undo", about),
    };
    return {
      desktop_settings: (call) => listSettings(call, window),
      desktop_set: (call) => setSettings(call, window),
    };
  }, [
    launcherHosts,
    saveSettings,
    sessionNameOn,
    raiseAgentToast,
  ]);

  /** What a session's agent did for the user with its session tools (`agentDid.ts`). */
  const openSessionNow = useRef(openSessionOn);
  useEffect(() => {
    // The session is newer than the toast's raising, so Show reads the list as it is when pressed.
    openSessionNow.current = openSessionOn;
  }, [openSessionOn]);
  const didTools = useMemo(
    (): DesktopToolHandlers => ({
      agent_did: (call) =>
        showAgentDid(call, {
          sessionName: sessionNameOn,
          show: (host, id) => openSessionNow.current(host, id),
          isNamed: async (host, sessionId, name) => {
            const { sessions } = await bridgeFor(host).invoke(
              "history:sessions",
              { search: name, limit: 10_000 },
            );
            return sessions.some(
              (each) => each.sessionId === sessionId && each.label === name,
            );
          },
          rename: (host, sessionId, name) =>
            bridgeFor(host)
              .invoke("history:rename", { sessionId, name })
              .then(
                (updated) =>
                  updated === null
                    ? "That session is no longer in History."
                    : null,
                readable,
              ),
          choices: async (host, id) => {
            const record = (await bridgeFor(host).invoke("session:list")).find(
              (each) => each.id === id,
            );
            return record === undefined
              ? null
              : { label: record.label ?? null, notify: record.notify?.isDefault === false ? record.notify.level : null };
          },
          renameRunning: (host, id, name) =>
            bridgeFor(host)
              .invoke("session:rename", { id, label: name })
              .then(() => null, readable),
          setNotify: (host, session, level) =>
            bridgeFor(host)
              .invoke("session:setNotify", { session, level })
              .then(() => null, readable),
          resume: async (host, ended, conversation, agent) => {
            const asLaunched = await resumeConversation(host, conversation, agent, {
              ended,
              warn: (warnings) => setResumeWarning(warnings.join(" ")),
              grid: historyGrid,
              adopt: adoptResumed,
            });
            // Its profile or its record may be gone: History still has it.
            return asLaunched === null
              ? null
              : resumeConversation(host, conversation, agent);
          },
          removePlugin: (host, path) =>
            bridgeFor(host)
              .invoke("plugins:remove", { path, deleteSecrets: [] })
              .then(() => null, readable),
          restorePlugin: (host, plugin, tools) =>
            restorePlugin(bridgeFor(host), plugin, tools),
          profiles: (host) => bridgeFor(host).invoke("profile:list"),
          saveProfile: (host, id, draft) =>
            bridgeFor(host)
              .invoke("profile:save", { id, draft })
              .then(
                (saved) => (saved.profile === null ? saved.problems.join(" ") : null),
                readable,
              ),
          restoreProfile: (host, profile) =>
            bridgeFor(host)
              .invoke("profile:restore", profile)
              .then(
                (back) => (back.profile === null ? back.problems.join(" ") : null),
                readable,
              ),
          deleteProfile: (host, id) =>
            bridgeFor(host)
              .invoke("profile:delete", { id })
              .then(
                ({ deleted }) => (deleted ? null : "That profile is gone already."),
                readable,
              ),
          restoreArtifact: (host, artifact) =>
            bridgeFor(host)
              .invoke("artifacts:restore", { artifact })
              .then(() => null, readable),
          undoPi: (host, undo) => undoPi(connectionTo(host), undo),
          undoLocalModels: (host, undo) => undoLocalModels(connectionTo(host), undo),
          openProject: (host, path) =>
            openPane({ kind: "project", path, ...(host === LOCAL_HOST_KEY ? {} : { host }) }),
          raise: raiseAgentToast,
        }),
    }),
    [sessionNameOn, raiseAgentToast, openPane, resumeConversation, historyGrid, adoptResumed],
  );

  /**
   * What a session's agent asks here with `desktop_status`, `desktop_log` and
   * `desktop_retry` (`desktopDiagnosis.ts`): this desktop's version, how the window's link to
   * each host stands and its last error, and main's own log, which only main
   * reads (`ownLog:tail`). The host answers the rest itself.
   */
  const localHostLost = hostLink.lost;
  const diagnosedHosts = useCallback(
    () => [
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
    [localStep, localHostLost, seenLocalVersion, listedHosts, remoteView],
  );
  const diagnosisTools = useMemo((): DesktopToolHandlers => {
    const window: DesktopDiagnosisWindow = {
      version: () => info?.version ?? null,
      hosts: diagnosedHosts,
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
  }, [info, diagnosedHosts]);

  /** Opens History on a host with a search typed in. */
  const { setQuery: setHistoryQuery } = history;
  const openHistoryOn = (host: string, search: string): void => {
    showHostOn("history", host);
    setHistorySeed(search);
    if (historyOpen) {
      setHistoryQuery(search);
      return;
    }
    noteForHistory();
    setHistoryError(null);
    setHistoryOpen(true);
  };
  /** Opens the past session an agent offered, or History where it is no longer listed. */
  const openPastOn = async (host: string, sessionId: string, search: string): Promise<void> => {
    try {
      const { sessions } = await bridgeFor(host).invoke("history:sessions", { limit: 10_000 });
      const session = sessions.find((each) => each.sessionId === sessionId);
      if (session !== undefined) {
        openPane({ ...conversationPage(session, host), ...(search === "" ? {} : { find: search }) });
        return;
      }
    } catch {
      // History says itself why it cannot be read.
    }
    openHistoryOn(host, search);
  };
  const showAgentView = useAgentViews({
    isOnShow: useCallback(
      (host: string, session: number) =>
        isOnShowFor(sessionLine(host, session)),
      [isOnShowFor, sessionLine],
    ),
    show: (view) => {
      switch (view.view) {
        case "line":
          setFileReveals((current) =>
            new Map(current).set(fileKey(view.path, view.host), {
              line: view.line,
              term: null,
              focus: false,
            }),
          );
          return;
        case "changes":
          showChanges(view.host, view.path, {
            session: view.session,
            path: view.path,
          });
          return;
        case "newest":
          pickVersion(paneId(view.ref), null);
          return;
        case "folder":
          openFolder(view.root, view.host, view.path);
          return;
        case "history":
          setHistoryOffer(view);
          return;
        case "section":
          setSettingsSection(view.section);
          setSettingsOpened((count) => count + 1);
      }
    },
  });

  /**
   * What a session's agent opens here with `desktop_open` (`desktopOpen.ts`):
   * beside the session that asked, on show or not, the focus left where it is,
   * so the person goes on typing. Registered again on every change to what it
   * reads, so a call reads the window as it is.
   */
  useEffect(() => {
    const opener: DesktopOpenWindow = {
      openBeside: (ref, host, session) => {
        if (ref.kind === "file") showItself(host, ref.path);
        openFor(ref, sessionLine(host, session), hasOwnPanel(ref, host));
      },
      show: showAgentView,
      isOnShow: (host, session) => isOnShowFor(sessionLine(host, session)),
    };
    return desktopTools.answerWith({
      desktop_open: (call) => openForAgent(call, opener),
      desktop_retry: (call) =>
        retryForAgent(call, {
          hosts: diagnosedHosts,
          reconnect: (host) => remoteHostLinks.reconnect(host),
          sessionName: sessionNameOn,
          tell: (title, detail, shows) => {
            const show = (): Promise<null> => {
              if (shows === "plugins") showHostOn("settings", call.host);
              openSettings(shows);
              return Promise.resolve(null);
            };
            raiseAgentToast(title, detail, show, undefined, "Show");
          },
        }),
      ...settingsTools,
      ...diagnosisTools,
      ...arrangingTools.handlers,
      ...didTools,
    });
  }, [
    arrangingTools,
    settingsTools,
    diagnosisTools,
    didTools,
    diagnosedHosts,
    sessionNameOn,
    raiseAgentToast,
    showHostOn,
    openSettings,
    openFor,
    hasOwnPanel,
    isOnShowFor,
    sessionLine,
    showAgentView,
    showItself,
  ]);

  const openInEditor = useCallback((path: string, line: number | null) => {
    void desktop.invoke("files:openInEditor", { path, line });
  }, []);
  /** True unless the clipboard refused it; a copy a later one replaced counts as done. */
  const copyPath = useCallback(
    async (path: string) =>
      (await desktop.invoke("clipboard:write", path)).outcome !== "refused",
    [],
  );

  /** Ctrl+P: a file in the project what is in front is about, or the one before it. */
  const { searched } = files;
  const openQuickOpen = useCallback(
    (mode: QuickOpenMode = "files", at: Required<FilesRoot> | null = searched) => {
      if (at === null) return;
      loadListing(at);
      setQuickOpenMode(mode);
      setQuickOpen(at);
    },
    [searched, loadListing],
  );
  /** Ctrl+Shift+F's half: the text of the project Ctrl+P is on. */
  const searchText = useCallback(
    (query: string) =>
      quickOpen === null
        ? Promise.resolve(null)
        : bridgeFor(quickOpen.host)
            .invoke("content:search", { scopePath: quickOpen.root, query })
            .catch(() => null),
    [quickOpen],
  );

  /**
   * Ctrl+N opens the launcher from anywhere in the window, a focused terminal
   * included - in capture, as Ctrl+Tab is, so xterm never sees it. Claude Code
   * binds nothing to it; a shell would read it as "next history line", and the
   * arrow keys say the same thing there. Not over another dialog, and not
   * during first run.
   *
   * A web page is the exception: keys typed into it go to that page's
   * own process, not this window, so Ctrl+N there is the page's.
   */
  useWindowKeys((event, view) => {
    if (!hasPrimaryModifier(event) || event.altKey || event.shiftKey) return;
    if (event.key.toLowerCase() !== "n") return;
    event.preventDefault();
    event.stopPropagation();
    if (keysTaken(view)) return;
    comeHome(view);
    openLauncher();
  });

  /**
   * Ctrl+P, from anywhere in the window, a focused terminal included - in
   * capture, as Ctrl+N is. Claude Code binds it to the same things it binds
   * Ctrl+N to - the previous line, the previous choice - and the arrow keys
   * do each of those, which is the argument Ctrl+N's handler makes too.
   * Ctrl+Shift+F opens the same dialog on its text half, or finds in the
   * terminal that has the keyboard; nothing in Claude Code or a shell binds
   * it, as they do Ctrl+F.
   */
  useWindowKeys((event, view) => {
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
    if (keysTaken(view)) return;
    if (mode === "text" && findInFocusedTerminal(view)) return;
    comeHome(view);
    openQuickOpen(mode);
  });

  /**
   * Ctrl+Shift+P, the plugins' commands - in capture, as Ctrl+P is. Nothing in
   * Claude Code or a shell binds it.
   */
  useWindowKeys((event, view) => {
    if (!hasPrimaryModifier(event) || !event.shiftKey || event.altKey) return;
    if (event.key.toLowerCase() !== "p") return;
    event.preventDefault();
    event.stopPropagation();
    if (keysTaken(view)) return;
    comeHome(view);
    setPaletteOpen(true);
  });

  /**
   * Ctrl+H, History - in capture, as Ctrl+P is, so a focused terminal never
   * gets it. Ctrl on every OS: Cmd+H hides the app on macOS. Backspace is its
   * own key and still sends a terminal what it sends.
   */
  useWindowKeys((event, view) => {
    if (!event.ctrlKey || event.metaKey || event.shiftKey || event.altKey)
      return;
    if (event.key.toLowerCase() !== "h") return;
    event.preventDefault();
    event.stopPropagation();
    if (keysTaken(view)) return;
    comeHome(view);
    openHistory();
  });

  // ---------------------------------------------------------------------------
  // What the tree, the panels and the status bar say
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

  const stateOf = (session: SessionRecord): SessionState =>
    indicatorOf(
      session,
      session.status === "running"
        ? sessionActivity.get(session.id)
        : undefined,
      pending.has(session.id),
    );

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
   * The sessions on `host` whose panel is in front on screen: one that ended
   * keeps its row in the tree while it is, so the end is seen.
   */
  const onScreenOn = (host: string): Set<number> =>
    new Set(visible.flatMap((ref) => (isSessionOn(ref, host) ? [ref.id] : [])));
  /** The sessions on `host` with a panel here, on show or not. */
  const tabbedOn = (host: string): Set<number> =>
    new Set(held.flatMap((ref) => (isSessionOn(ref, host) ? [ref.id] : [])));
  /** How each other computer's host stands, in the order they were added. */
  const otherHosts = listedHosts.map((host) => {
    const work = hostWork.byHost.get(host.id);
    const connection = remoteView[host.id]?.connection ?? null;
    return {
      id: host.id,
      name: host.name,
      phase: hostPhase(host, connection, {
        listed: work?.listed ?? false,
        listError: work?.listError,
      }),
      floti: hostFlotiVerdict(connection),
    };
  });

  /** The sessions each host lists, which this window's panels and notices are read against. */
  const sessionsByHost = useMemo(
    () =>
      new Map<string, readonly SessionRecord[]>([
        [LOCAL_HOST_KEY, sessions],
        ...listedHostIds.map((host): [string, readonly SessionRecord[]] => {
          const there = hostWork.byHost.get(host)?.sessions ?? [];
          const left = rowsLeft(there, wentOnAs(there));
          return [host, there.filter(({ id }) => !left.has(id))];
        }),
      ]),
    [sessions, listedHostIds, hostWork.byHost],
  );
  // One resumed takes the place of the row it ended in, by whoever and however it was resumed.
  const { replace: replaceSessionsHere } = arrangements;
  const { forget: forgetSessions } = sessionState;
  useEffect(() => {
    const pairs = wentOnAs(sessions);
    if (pairs.size === 0) return;
    wentOn(pairs, LOCAL_HOST_KEY);
    replaceSessionsHere(pairs, LOCAL_HOST_KEY);
    forgetSessions(rowsLeft(sessions, pairs));
  }, [sessions, wentOn, replaceSessionsHere, forgetSessions]);
  useEffect(() => {
    for (const host of listedHostIds) {
      const pairs = wentOnAs(hostWork.byHost.get(host)?.sessions ?? []);
      if (pairs.size === 0) continue;
      wentOn(pairs, host);
      replaceSessionsHere(pairs, host);
    }
  }, [listedHostIds, hostWork.byHost, wentOn, replaceSessionsHere]);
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
  const shownAs = (id: string): "focused" | "visible" | null =>
    id === frontId ? "focused" : visibleIds.has(id) ? "visible" : null;
  /** What a terminal's folder is called. */
  const terminalFolder = (host: string, path: string): string =>
    (host === LOCAL_HOST_KEY
      ? projectsByPath.get(path)
      : remoteProjectOf(host, path)
    )?.name ?? folderName(path);
  const terminalPanelsOn = (host: string): TerminalRef[] =>
    terminalPanels(held).filter((ref) => hostOf(ref) === host);
  /** The terminals of the sessions a host lists: one whose session is gone is its own again. */
  const ownedTerminalsOn = (host: string) =>
    arrangements.terminalsOfSessions.filter(
      ({ maker }) =>
        hostOf(maker) === host &&
        sessionsByHost.get(host)?.some(({ id }) => id === maker.id),
    );
  /** A host's plain terminals of no session as rows of the sidebar, open here or not. */
  const terminalRowsOn = (host: string) =>
    terminalRows(
      plainTerminals.get(host),
      terminalPanelsOn(host),
      {
        folderName: (path) => terminalFolder(host, path),
        shown: shownAs,
      },
      ownedTerminalsOn(host),
    );
  /** Whether a child is on screen: its panel, or its capsule in the session that started it. */
  const isInView = (host: string, child: SessionRecord): boolean => {
    const there = onScreenOn(host);
    return (
      there.has(child.id) ||
      (typeof child.parentId === "number" && there.has(child.parentId))
    );
  };
  const needsYou = useNeedsYou({
    hosts: attentionHosts,
    isInView,
    inFront: (host, child) => {
      const at = inFrontNow();
      if (at === null || at.panel === null) return at !== null;
      return [child.id, child.parentId].some(
        (id) => typeof id === "number" && at.panel === paneId(sessionRef(id, host)),
      );
    },
    notify: ({ host, id, title, body }) =>
      desktop.send("windowSessions:needsYou", { host, id, title, body }),
  });

  const showChildRef = useRef(openSessionOn);
  useEffect(() => {
    showChildRef.current = openSessionOn;
  }, [openSessionOn]);
  // A click on the notification of a child that needs a person.
  useEffect(
    () =>
      desktop.on("windowSessions:showChild", ({ host, id }) =>
        showChildRef.current(host, id),
      ),
    [],
  );

  /** The limit notice under a parent's children: Allow more, Settings › Agents and Dismiss. */
  const noticeActions: SessionsSidebarProps["noticeActions"] = (() => {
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
  // computer names itself in what it asks (`hostPanels.ts`).
  const { ask: confirmAsk, answer: answerConfirm } =
    useSessionConfirm(HOST_BRIDGES);

  /**
   * The needs-you toasts and While you were away, in one stack at the window's
   * left edge over the rail and the sidebar, where no browser view reaches. With
   * the sidebar hidden the stack is over the panels, so the pages under it stand down.
   * It is not drawn while a question is up: that is what the person is looking
   * at, and a notice about another child waits behind it.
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
        show: (id) => openSessionOn(host, id),
        dismiss: (id) => {
          void hostNoticesSource.dismiss(host, id).catch(() => undefined);
        },
      }),
    }));
  const historyFrom =
    historyOffer === null
      ? undefined
      : sessionOfRef({ id: historyOffer.session, host: historyOffer.host });
  const attentionShowing =
    (needsYou.toasts.length > 0 ||
      awayLists.length > 0 ||
      agentToasts.toasts.length > 0 ||
      historyOffer !== null) &&
    confirmAsk === null;
  // With the sidebar hidden the stack is over the panes, where a page would paint over it.
  const noticeOverPanes = attentionShowing && !sidebarShown;
  useEffect(
    () => suppressBrowsers("notice", noticeOverPanes),
    [suppressBrowsers, noticeOverPanes],
  );
  const stackMaxWidth = useStackWidth(sidebarShown, attentionShowing);
  const stripTakes = page === null ? stripRoom(onShow, paneGap) : 0;
  const attentionStack = attentionShowing ? (
    // Taller than the window, it scrolls from its newest at the bottom. The
    // padding is room for the shadows, which a box that scrolls cuts off, and
    // its scrollbar would stand on the panes. With no sidebar under it, it
    // stands over the strip of the minimized panels and never on it.
    <div
      className="pointer-events-none fixed left-0 z-40 flex flex-col-reverse overflow-y-auto [scrollbar-width:none]! pt-4 pr-4 pb-8 pl-2"
      style={{
        bottom: sidebarShown ? 0 : stripTakes,
        maxHeight: `calc(100vh - ${String(36 + (sidebarShown ? 0 : stripTakes))}px)`,
      }}
    >
      <div
        data-attention-stack
        className="flex flex-col gap-2"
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
            onShow={() => {
              openSessionOn(toast.host, toast.childId);
              needsYou.closeToast(toast.key);
            }}
            onClose={() => needsYou.closeToast(toast.key)}
          />
        ))}
        {historyOffer !== null && (
          <HistoryToast
            name={historyFrom === undefined ? "a session" : sessionLabel(historyFrom)}
            search={historyOffer.search}
            past={historyOffer.conversation !== undefined}
            onShow={() => {
              const { host, search, conversation } = historyOffer;
              setHistoryOffer(null);
              if (conversation === undefined) openHistoryOn(host, search);
              else void openPastOn(host, conversation, search);
            }}
            onClose={() => setHistoryOffer(null)}
          />
        )}
        {agentToasts.toasts.map((toast) => (
          <UndoToast
            key={toast.key}
            title={toast.title}
            detail={toast.detail}
            undoing={toast.undoing}
            error={toast.error}
            action={toast.undo === null ? null : toast.action}
            onUndo={() => void agentToasts.runUndo(toast.key)}
            onClose={() => agentToasts.close(toast.key)}
          />
        ))}
      </div>
    </div>
  ) : null;

  /** A plain terminal's row, pressed: its panel comes forward, or one opens for it. False for any other row. */
  const openTreeTerminal = useCallback(
    (host: string, id: string): boolean => {
      if (panelOfRow(id, terminalPanels(held)) !== undefined) {
        reveal(id);
        return true;
      }
      const pterm = terminalOfRow(id);
      if (pterm === null) return false;
      const there = plainTerminals
        .get(host)
        ?.open?.find((each) => each.id === pterm);
      if (there !== undefined) openTerminal(there.folder, host, there);
      return true;
    },
    [held, reveal, openTerminal, plainTerminals],
  );
  const openTreeSession = useCallback(
    (id: string) => {
      if (openTreeTerminal(LOCAL_HOST_KEY, id)) return;
      if (id.startsWith("session:")) {
        openSession(sessionIdOf(id));
        return;
      }
      // A session outside Floti has no panel: its Details say what is known of it.
      setDetails({ host: LOCAL_HOST_KEY, id });
    },
    [openSession, openTreeTerminal],
  );

  /** A host's older floti or floti too old, pressed in the tree: its yes-first update, in Settings > Computers & phones. */
  const updateFlotiOn = (id: string): void => {
    openSettings("computers", id);
    setHostUpdateRequest((last) => ({
      id,
      nonce: (last?.nonce ?? 0) + 1,
    }));
  };

  /** A panel of what is open on a host with no session, by its row in the sidebar. */
  const looseOfRow = (host: string, id: string): PanelRef | undefined => {
    const pterm = terminalOfRow(id);
    return panelsOf(arrangements.loose.get(host) ?? EMPTY_ARRANGEMENT).find(
      (ref) =>
        ref.kind !== "session" &&
        (paneId(ref) === id ||
          (pterm !== null && ref.kind === "terminal" && ref.pterm === pterm)),
    );
  };
  /** A row of the sidebar, pressed: one under a group goes to the session there. */
  const openRow = (host: string, id: string, group?: string): void => {
    const inGroup = group === undefined ? undefined : recordOfRow(host, id);
    if (group !== undefined && inGroup !== undefined) {
      latestGroups.current?.show(host, group, sessionRef(inGroup.id, host));
      keyboardToPanel();
      return;
    }
    const loose = looseOfRow(host, id);
    if (loose !== undefined) {
      arrangements.showLoose(host, paneId(loose));
      return;
    }
    if (host === LOCAL_HOST_KEY) {
      openTreeSession(id);
      return;
    }
    if (openTreeTerminal(host, id)) return;
    const session = hostWork.byHost
      .get(host)
      ?.sessions.find((each) => paneId(sessionRef(each.id, host)) === id);
    if (session !== undefined) openSessionOn(host, session.id);
  };
  /** The session a row of the sidebar stands for, or undefined for a terminal's. */
  const recordOfRow = (host: string, id: string): SessionRecord | undefined =>
    (host === LOCAL_HOST_KEY
      ? sessionState.sessions
      : (hostWork.byHost.get(host)?.sessions ?? [])
    ).find((each) => paneId(sessionRef(each.id, host)) === id);
  const togglePinOn = (host: string, path: string): void =>
    host === LOCAL_HOST_KEY ? togglePin(path) : hostWork.togglePin(host, path);
  /** What the launcher does with a project of the host it is on. */
  const launcherActions = (host: string): LauncherProjectActions => ({
    pinned:
      (host === LOCAL_HOST_KEY
        ? settings?.pinnedProjects
        : hostWork.byHost.get(host)?.pinnedProjects) ??
      DEFAULT_SETTINGS.pinnedProjects,
    onTogglePin: (path) => togglePinOn(host, path),
    onOpen: (project) => {
      newSession.hide();
      if (host === LOCAL_HOST_KEY) openProject(project);
      else openPane({ kind: "project", path: project.path, host });
    },
    onFiles: (project) => {
      newSession.hide();
      openFilesAt(project, host);
    },
    onLaunch: (project, backend) => {
      // Before the launcher closes, which gives up the side asked for.
      const place = takePlace();
      newSession.hide();
      if (backend !== undefined)
        void launchPicked(host, project, backend, place);
      else void launchOn(host, project, place);
    },
  });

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
      terminalPanels(held).filter((ref) => hostOf(ref) === LOCAL_HOST_KEY),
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
    if (terminal === undefined) openSession(sessionIdOf(next));
    else openTreeTerminal(LOCAL_HOST_KEY, next);
  };

  /**
   * The Agents view and its pages (the design's A1-A16 and A25): one host's
   * agents at a time, read only while the view is on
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
    isSettingsShown("agents"),
  );
  /**
   * The computer Settings' picker picks: whether the window can
   * reach it, its settings as it keeps them (null is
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
  /** Settings > Programs > Pi, read while it is on screen. */
  const piSettings = usePiSettings(
    {
      connection: connectionTo,
      models: async (host) => {
        const { backends } = await bridgeFor(host).invoke("agents:list");
        return backends.find((backend) => backend.id === "pi") ?? null;
      },
      openTerminal: (host, terminal) =>
        openTerminal(terminal.folder, host, terminal),
      undoable: (title, undo) => raiseAgentToast(title, null, undo),
    },
    settingsOnScreen && settingsSection === "pi" && settingsHostReached
      ? settingsHost
      : null,
  );
  /** Settings > Programs > Local models, followed while Settings is on screen. */
  const settingsLocalModels = useLocalModels({
    host: settingsOnScreen && settingsHostReached ? settingsHost : null,
    settings: settingsHostValues,
    write: (host, patch) =>
      host === LOCAL_HOST_KEY
        ? launcher.saveSettings(patch).then(() => null, readable)
        : writeSettingsOn(host, patch),
  });
  const settingsShells = useShells(
    settingsHostLocal || settingsHostReached ? settingsHost : null,
  );
  /** How the picked computer is reached from anywhere, followed while it is on screen. */
  const hostReach = useHostReach(
    isSettingsShown("computers") && settingsHostReached
      ? [settingsHost]
      : NO_HOST_IDS,
    (host) =>
      host === LOCAL_HOST_KEY
        ? settings
        : (hostWork.byHost.get(host)?.settings ?? null),
  );
  /** Whether a host shares web pages; null while it does not say. */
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
  /** What the archive on the picked computer holds. */
  const settingsArchiveStats = useArchiveStats(settingsHost);
  const speechSettings = useSpeechSettings({
    settings: settings ?? DEFAULT_SETTINGS,
    onChange: writeSettings,
    shown: isSettingsShown("speech"),
  });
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
  /** A new agent's page, or the one left with something typed in it for the same start. */
  const newAgent = (copyOf: string | null, host: string = agentsHost): void => {
    const pageOf = (id: number): PageRef => ({
      kind: "agent-draft",
      id,
      copyOf,
      ...(host === LOCAL_HOST_KEY ? {} : { host }),
    });
    const left = Array.from({ length: agentDraftSeq.current }, (_, at) =>
      pageOf(at + 1),
    ).find((ref) => docDirty.has(paneId(ref)));
    if (left === undefined) agentDraftSeq.current += 1;
    openPane(left ?? pageOf(agentDraftSeq.current));
  };
  /** What a page's save, rename, delete or reload does to it, and the toast it leaves. */
  const agentOutcome = (id: string, host: string) =>
    agentOutcomeIn(
      {
        replacePage: (from, to) =>
          change((current) =>
            current.page === null || paneId(current.page) !== from
              ? current
              : { ...current, page: to },
          ),
        markDocDirty,
        raise: agentToasts.raise,
      },
      id,
      host,
    );
  const renderAgent = (
    ref: Extract<PaneRef, { kind: "agent" | "agent-draft" }>,
  ): JSX.Element => {
    const on = hostOf(ref);
    const id = paneId(ref);
    return (
      <AgentPane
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
          forgetAgentPage(id);
          change(closePage);
        }}
        onStartSession={(name) => showLauncher(null, on, name)}
        onSetUpLocalModels={() => openSettings("local-models", on)}
        onConnectProvider={(program) => connectProvider(on, program)}
      />
    );
  };

  /** What a session is doing, for its panel and its capsule. */
  const activityOf = (
    host: string,
    record: SessionRecord,
  ): SessionActivityState | undefined =>
    record.status !== "running"
      ? undefined
      : host === LOCAL_HOST_KEY
        ? sessionActivity.get(record.id)
        : hostWork.byHost.get(host)?.activity.get(record.id);

  const isSpeechAvailable = useSpeechSetup({
    microphone: settings?.speechMicrophone ?? null,
    onLost: (words) =>
      agentToasts.raise(
        "Your words were not written",
        null,
        async () => {
          const isCopied = await copyWords(words).catch(() => false);
          return isCopied ? null : "They could not be copied.";
        },
        undefined,
        "Copy",
      ),
    sessionNow: (host, id) => {
      const record =
        host === LOCAL_HOST_KEY ? sessionsById.get(id) : remoteSessionOf(host, id);
      return record?.status !== "running"
        ? { run: null, activity: undefined }
        : { run: `${String(id)} ${String(record.startedAt)}`, activity: activityOf(host, record) };
    },
  });

  const nowOf = (host: string, record: SessionRecord): SessionNow => {
    const activity = activityOf(host, record);
    return {
      state: sessionAt({ id: record.id, host })?.indicator ?? "running",
      since:
        host === LOCAL_HOST_KEY
          ? (liveByHostSessionId.get(record.id)?.statusSinceMs ?? null)
          : null,
      progress: activity?.progress,
      message: activity?.message ?? null,
      prompt: activity?.prompt,
    };
  };
  const projectNameOn = (host: string, path: string): string =>
    (host === LOCAL_HOST_KEY
      ? projectsByPath.get(path)
      : remoteProjectOf(host, path)
    )?.name ?? folderName(path);
  /** The session the restore offer has for this panel. */
  const lostAt = (ref: SessionRef) =>
    hostOf(ref) === LOCAL_HOST_KEY
      ? restoreOffer?.sessions.find(({ id }) => id === ref.id)
      : undefined;
  const panelFacts: PanelFacts = {
    sessionOf: (ref) => {
      const host = hostOf(ref);
      const record = sessionAt(ref)?.record;
      if (record === undefined) {
        const lost = lostAt(ref);
        return (
          lost && lostSubject(lost, projectNameOn(LOCAL_HOST_KEY, lost.cwd))
        );
      }
      return sessionSubject(record, nowOf(host, record), {
        name: sessionLabel(record),
        project: projectNameOn(host, record.projectPath ?? record.cwd),
        host: host === LOCAL_HOST_KEY ? null : hostName(host),
      });
    },
    hostName,
    projectOf: projectNameOn,
    projectAt: (host, path) =>
      host === LOCAL_HOST_KEY
        ? projectsByPath.get(path)
        : remoteProjectOf(host, path),
    terminalOf: (ref) => terminalOfPanel(ref, plainTerminals),
    artifactOf,
    isPublic: (ref) => isPublic(shares.get(hostOf(ref)), ref.artifact),
    pluginOf: (host, id) => pluginsOn(host).get(id),
    pageOf: (page) => {
      const view = browserViews.get(page);
      return view && { ...view, icon: browsers.icons.get(page) ?? null };
    },
    isUnsaved: (ref) => docDirty.has(fileKey(ref.path, hostOf(ref))),
    loosePathOf: (ref) => {
      const shown = files.open.get(fileKey(ref.path, hostOf(ref)))?.view?.relPath;
      return shown !== undefined && isWhole(shown) ? shown : null;
    },
    changesOf: (ref) => {
      const changes = files.open.get(fileKey(ref.path, hostOf(ref)))?.view?.changes;
      if (changes === undefined) return null;
      const said = describeFileChanges(changes);
      return said.marked || changes.kind === "unknown" ? said.short : null;
    },
  };
  /** What the window knows of a host, to say its groups' panels here. */
  const terminalNumbers = useRef(new Map<string, number>());
  const factsOf = useCallback(
    (host: string): HostFacts => ({
      host,
      sessions: sessionsByHost.get(host) ?? [],
      terminals: plainTerminals.get(host)?.open ?? [],
      awaited:
        host === LOCAL_HOST_KEY ? (restoreOffer?.sessions ?? []) : [],
      rootOf: (path) =>
        rootOfFile(
          path,
          (host === LOCAL_HOST_KEY
            ? discovery
            : hostWork.byHost.get(host)?.discovery
          )?.projects.map((project) => project.path) ?? [],
        ),
      terminalId: (terminal) => {
        const key = `${host} ${String(terminal.id)} ${String(terminal.startedAtMs)}`;
        const known = terminalNumbers.current.get(key);
        if (known !== undefined) return known;
        const id = nextTerminalNumber();
        terminalNumbers.current.set(key, id);
        return id;
      },
    }),
    [
      sessionsByHost,
      plainTerminals,
      restoreOffer,
      discovery,
      hostWork.byHost,
      nextTerminalNumber,
    ],
  );
  const nameOfSession = useCallback(
    (ref: SessionRef): string => {
      const record = recordOf(ref);
      return record === undefined ? "" : sessionLabel(record);
    },
    [recordOf],
  );
  /** What a host's sessions are called, but those another started. */
  const sessionNames = (host: string): string[] =>
    (sessionsByHost.get(host) ?? [])
      .filter(({ parentId }) => parentId == null)
      .map(sessionLabel);
  const groups = useGroups({
    lists: groupLists,
    hasTold: hasToldAll,
    factsOf,
    arrangements,
    sessionNames,
    nameOf: nameOfSession,
    onProblem: setMenuError,
  });
  useLayoutEffect(() => {
    latestGroups.current = groups;
  });
  const together = useTogether({
    lists: groupLists,
    hasTold: hasToldAll,
    arrangements,
    threadOf: useCallback(
      (ref: SessionRef) => recordOf(ref)?.thread,
      [recordOf],
    ),
    nameOf: nameOfSession,
    onProblem: setMenuError,
  });
  /** What a session's agent sees and changes of the panels and groups (`arranging/`). */
  useAgentArranging(arrangingTools, {
    arrangements,
    groups,
    lists: groupLists,
    closing,
    browsers,
    windows: panelWindows,
    facts: panelFacts,
    sessionOf: sessionOfRef,
    sessionNames,
    lineOf: sessionLine,
    hasArtifact: (ref) => artifactOf(ref) !== undefined,
    nextTerminal: nextTerminalNumber,
    pluginOf: (host, id) => pluginsOn(host).get(id),
    settings: settings ?? DEFAULT_SETTINGS,
    keyboardToPanel,
    raiseToast: raiseAgentToast,
    setOpening,
    setClosed: setClosedByAgent,
    showFile: showItself,
  });
  const resumeInGroup = useGroupResume({
    resume: historyResume,
    groups,
    grid: historyGrid,
    adopt: adoptSession,
    warn: (warnings) => setResumeWarning(warnings.join(" ")),
    onProblem: setMenuError,
  });
  /** What a row of the sidebar is as a panel, or undefined for what has none. A terminal with no panel here is `undrawn`: it gets its number once it is opened. */
  const refOfRow = (
    host: string,
    id: string,
  ): PanelRef | { undrawn: PlainTerminal } | undefined => {
    const open = panelOfRow(id, terminalPanelsOn(host)) ?? looseOfRow(host, id);
    if (open !== undefined) return open;
    const pterm = terminalOfRow(id);
    if (pterm === null)
      return sessionsByHost
        .get(host)
        ?.map((each) => sessionRef(each.id, host))
        .find((ref) => paneId(ref) === id);
    const terminal = plainTerminals
      .get(host)
      ?.open?.find((each) => each.id === pterm);
    return terminal && { undrawn: terminal };
  };
  const refOfTerminal = (host: string, terminal: PlainTerminal): TerminalRef => ({
    kind: "terminal",
    id: factsOf(host).terminalId(terminal),
    path: terminal.folder,
    pterm: terminal.id,
    ...(terminal.startedAtMs === null
      ? {}
      : { startedAtMs: terminal.startedAtMs }),
    ...(host === LOCAL_HOST_KEY ? {} : { host }),
  });
  /** The row being dragged from the sidebar. */
  const [carried, setCarried] = useState<DraggedSession | null>(null);
  /** Whether a row's panel has a place beside another: on show are panels of its own computer, and it is not among them. */
  const canPlaceRow = (host: string, id: string): boolean => {
    if (page !== null || arrangements.host !== host) return false;
    const found = refOfRow(host, id);
    return (
      found !== undefined &&
      ("undrawn" in found || !hasPanel(onShow, paneId(found)))
    );
  };
  /** Puts a row's panel beside another. */
  const placeRow = (
    { host, id }: { host: string; id: string },
    beside: string | null,
    edge: PaneEdge,
  ): void => {
    const found = refOfRow(host, id);
    if (found === undefined || !canPlaceRow(host, id)) return;
    const ref = "undrawn" in found ? refOfTerminal(host, found.undrawn) : found;
    arrangements.place(ref, beside, edge);
  };
  /** The dragged row, while it has a place on show. */
  const dropping =
    carried !== null && canPlaceRow(carried.host, carried.id) ? carried : null;

  /**
   * The sessions a host's part of the sidebar has: those that run, those
   * that exited as `inSessionTree` has it, and one lost while it may come back
   * or there is something left of it here, a panel or the session that started it.
   */
  const familiesOn = (host: string): FamilyRow<SessionRecord>[] => {
    const there = sessionsByHost.get(host) ?? [];
    const opened = tabbedOn(host);
    const isRunning = (id: number | null | undefined): boolean =>
      there.some((each) => each.id === id && each.status === "running");
    return sessionFamilies(
      there.filter(
        ({ id, status, parentId }) =>
          status !== "lost" ||
          opened.has(id) ||
          isRunning(parentId) ||
          mayReturn(sessionRef(id, host)),
      ),
      onScreenOn(host),
    );
  };
  /** What is open on a host with no session, but for sessions and terminals, which have rows of their own. */
  const looseOn = (host: string): LoosePanel[] =>
    panelsOf(arrangements.loose.get(host) ?? EMPTY_ARRANGEMENT).flatMap(
      (ref) => {
        const subject =
          ref.kind === "session" || ref.kind === "terminal"
            ? undefined
            : panelSubject(ref, null, panelFacts);
        return subject === undefined
          ? []
          : [
              {
                id: paneId(ref),
                subject,
                project:
                  ref.kind === "file" ? projectNameOn(host, ref.root) : "",
              },
            ];
      },
    );
  const onOtherComputers = otherHosts.map(
    ({ id, name, phase }): HostSessions => ({
      host: id,
      computer: name,
      away: phase.kind !== "live",
      families: familiesOn(id),
      terminals: terminalRowsOn(id),
      loose: looseOn(id),
      outside: [],
    }),
  );
  const hasSeveralComputers =
    connectedHostIds.length > 0 ||
    onOtherComputers.some(({ families }) => families.length > 0);
  const sidebarRows = sidebarSessions(
    [
      {
        host: LOCAL_HOST_KEY,
        computer: hasSeveralComputers ? LOCAL_HOST_NAME : null,
        away: false,
        families: familiesOn(LOCAL_HOST_KEY),
        terminals: terminalRowsOn(LOCAL_HOST_KEY),
        loose: looseOn(LOCAL_HOST_KEY),
        outside: machineSessions.sessions.filter(
          ({ hostSessionId }) => hostSessionId === null,
        ),
      },
      ...onOtherComputers,
    ],
    {
      now,
      nowOf,
      statusOf: (host, { id, status }) =>
        status !== "running"
          ? null
          : statusHint(
              host === LOCAL_HOST_KEY
                ? sessionActivity.get(id)
                : hostWork.byHost.get(host)?.activity.get(id),
            ),
      projectOf: projectNameOn,
      subjectOf: (host, { id }) =>
        panelFacts.sessionOf(sessionRef(id, host)) ?? null,
      shownOf: shownAs,
      besideOf: (host, { id }) => {
        const ref = sessionRef(id, host);
        const own = arrangements.ownOf(ref, ownerOf(ref));
        return own === undefined
          ? []
          : besidePanels(
              besideSession(own, ref, exists, mayReturn),
              panelFacts,
            );
      },
      terminalsAsking: (host, id) =>
        terminalAsks(
          plainTerminals.get(host),
          terminalPanelsOn(host),
          ownedTerminalsOn(host),
          sessionRef(id, host),
          (path) => terminalFolder(host, path),
        ),
      requestOf: requestOn,
      noticeOf: (host, id) => limitNotices.get(host)?.get(id),
      publicOf: (host, session) =>
        publicTitles(shares.get(host), artifacts.get(host), session),
    },
  );
  /** What waits for an answer in the sidebar, in its order. */
  const sidebarPrompts = sidebarRows.flatMap(({ host, asks }) =>
    asks.flatMap(({ id }) => {
      const session = sessionsByHost
        .get(host)
        ?.find((each) => paneId(sessionRef(each.id, host)) === id);
      const { state, prompt } =
        session === undefined ? {} : nowOf(host, session);
      return session === undefined || state !== "waiting" || !prompt
        ? []
        : [{ host, id, session: session.id, prompt }];
    }),
  );
  const canGroup =
    arrangements.host !== null &&
    arrangements.group === null &&
    page === null &&
    groupLists.of.has(arrangements.host);
  const sessionsOnShow = sessionsOf(onShow, parentOf);
  const groupRows = sidebarGroups(
    [LOCAL_HOST_KEY, ...listedHostIds].map((host) => ({
      host,
      computer: hasSeveralComputers
        ? host === LOCAL_HOST_KEY
          ? LOCAL_HOST_NAME
          : hostName(host)
        : null,
      away: !startableHosts.includes(host),
      groups: (groupLists.known.get(host)?.groups ?? []).map(
        ({ id, name }) => ({ id, name, ...groups.inside(host, id) }),
      ),
      openBefore: arrangements.openBefore.get(host),
    })),
    sidebarRows,
    arrangements.host === null || arrangements.group === null || page !== null
      ? null
      : { host: arrangements.host, group: arrangements.group },
  );
  const switcher = useSwitcher({
    groups: groupRows,
    sessions: sidebarRows,
    inside: groups.inside,
    recordOf: recordOfRow,
    arrangements,
    ownerOf,
    stays: (ref) => exists(ref) || mayReturn(ref),
    facts: panelFacts,
    covered: page !== null,
    now,
    go: ({ kind, host, id }, panel) => {
      const record = kind === "session" ? recordOfRow(host, id) : undefined;
      if (kind === "group") {
        groups.show(host, id);
        if (panel !== null) arrangements.reveal(panel);
      } else if (panel !== null && record !== undefined)
        arrangements.showPanelOf(sessionRef(record.id, host), panel);
      else openRow(host, id);
      keyboardToPanel();
    },
    keyboard: switcherKeyboard,
  });
  /** Where a new group goes: the computer on show, or else this PC, or else any that keeps groups. */
  const groupHost = [
    arrangements.host,
    LOCAL_HOST_KEY,
    ...groupLists.of.keys(),
  ].find((host) => host !== null && groupLists.of.has(host));
  /** Makes a group of the sessions on show, or an empty one where they are in one already or there are none. */
  const addGroup = (host: string, name: string): void => {
    if (canGroup && sessionsOnShow.length > 0) together.makeOf(name);
    else void groups.makeEmpty(host, name);
  };
  const giveAnswer = useHostAnswers(
    [
      overRequests(groupRows, inNoGroup(sidebarRows, groupRows)),
      ...sidebarPrompts.map(
        ({ host, id, prompt }) => `${host} ${id} ${prompt.id}`,
      ),
    ].join("\n"),
  );
  /** How this PC's host stands until it has listed its sessions. */
  const localPhase = ((): HostPhase => {
    if (sessionsListed) return { kind: "live" };
    if (localHostUpdating) return { kind: "updating" };
    if (localHostWaiting) return { kind: "waiting" };
    if (sessionState.listError !== null)
      return { kind: "unknown", reason: sessionState.listError };
    const step = startupTreeStep(localStep);
    if (step === null) return { kind: "loading" };
    return {
      kind: "connecting",
      ...(step === "connecting"
        ? {}
        : {
            note:
              step === "preparing"
                ? "Installing the host…"
                : "Starting the host…",
          }),
    };
  })();
  const hostLines = otherHosts.map(
    (host): HostLineProps => ({
      ...host,
      onReconnect: () => remoteHostLinks.reconnect(host.id),
      onRelist: () => hostWork.relist(host.id),
      onUpdateFloti: () => updateFlotiOn(host.id),
    }),
  );

  /** The ways a file can be shown, for its header; undefined for one that is only its text. */
  const modesOf = (ref: FileRef): PanelModes | undefined => {
    const key = fileKey(ref.path, hostOf(ref));
    const kind = documentKind(ref.path);
    const view = files.open.get(key)?.view ?? null;
    const own =
      kind === null
        ? undefined
        : documentModes({
            kind,
            mode: docModes.get(key) ?? "preview",
            readOnly: view?.readOnly,
            onChange: (mode) => setDocMode(ref, mode),
          });
    const changes = fileChanges.of(ref);
    return changes === undefined
      ? own
      : changesModes(
          changes.shown,
          view !== null && view.exists && view.error === null,
          own,
          (shown) => fileChanges.show(ref, shown),
        );
  };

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
  }, [setStopHostError]);
  const stopHost = useCallback(() => {
    setStopHostAsk(null);
    desktop
      .invoke("windowSessions:stopHost")
      .catch((error: unknown) =>
        setStopHostError(
          error instanceof Error ? error.message : String(error),
        ),
      );
  }, [setStopHostError]);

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
    [setStopHostError],
  );
  const restartHostFlow = useRestartHost(restartHostDeps);
  const restartHostAsk = restartHostFlow.offer;
  const { ask: askRestart } = restartHostFlow;
  const askRestartHost = useCallback(() => {
    setStopHostError(null);
    askRestart();
  }, [askRestart, setStopHostError]);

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
          onOpenTerminal={(p) => openTerminal(p.path)}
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
                onRemoveRoot: (p: Project) => launcher.removeRoot(p.path),
              }
            : {})}
        />
    );
  };

  const currentSettings = settings ?? DEFAULT_SETTINGS;
  const remoteHosts = listedHosts;
  /** What the status bar says about each host, this PC first: what quitting does there, and the setting that decides. */
  const statusHosts = [
          {
            id: LOCAL_HOST_KEY,
            name: LOCAL_HOST_LABEL,
            quitEnds: quitEndsSessions(currentSettings),
            versions: localVersions,
            updating: localHostUpdating,
            onOpen: () =>
              openSettings(localVersions === null ? "sessions" : "computers", LOCAL_HOST_KEY),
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
              onOpen: () => openSettings("computers", host.id),
            };
          }),
        ];
  /** Plugins, each plugin's page, Secrets and Pi settings; every other page is `SettingsPane`'s. */
  const renderSettings = (data: SettingsPaneProps): JSX.Element => {
    if (settingsSection === "secrets") {
      return (
        <SecretsPage
          // A secret open for one computer is not another's.
          key={settingsHost}
          state={pluginSettings.secrets}
          plugins={secretChoicesOn(settingsHost, pluginsOn)}
          onSave={pluginSettings.saveSecret}
          onRemove={pluginSettings.removeSecret}
          hostName={hostName(settingsHost)}
          away={settingsHostView.unknown?.kind === "away"}
        />
      );
    }
    if (settingsSection === "pi") {
      return (
        <PiPage
          // A form open for one host's server is not another's.
          key={settingsHost}
          {...piSettings}
          hostName={hostName(settingsHost)}
          away={settingsHostView.unknown?.kind === "away"}
          onOpenFile={(path, line) =>
            openFileAt(
              path.replace(/[\\/][^\\/]*$/, ""),
              path,
              true,
              line === null ? undefined : { line, term: null, focus: false },
              settingsHost,
            )
          }
        />
      );
    }
    if (settingsPlugin !== null) {
      const { path, id } = settingsPlugin;
      return (
        <PluginPage
          // The same folder on another computer is another plugin.
          key={JSON.stringify([settingsHost, path])}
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
          away={settingsHostView.unknown?.kind === "away"}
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
          away={settingsHostView.unknown?.kind === "away"}
          secretCount={pluginSettings.secrets?.secrets.length ?? null}
          onSecrets={() => setSettingsSection("secrets")}
          {...(settingsHost === LOCAL_HOST_KEY
            ? {}
            : { remoteHost: hostName(settingsHost) })}
        />
      );
    }
    return <SettingsPane {...data} />;
  };

  /**
   * What every other page is drawn from. What a computer keeps is the picked
   * one's (`settingsHostValues`, written with `writeHostSettings`); this
   * desktop's own are `settings`. While the host's are Unknown, the panel draws
   * Unknown in their place, so the defaults laid under here are never shown.
   */
  const settingsData = (): SettingsPaneProps => {
    const kept = settingsHostValues ?? DEFAULT_SETTINGS;
    const remoteWork = settingsHostLocal
      ? undefined
      : hostWork.byHost.get(settingsHost);
    return {
        section: settingsSection,
        host: settingsHostView,
        onPickHost: (host) => showHostOn("settings", host),
        onCopy: copyCommand,
        speech: isSpeechAvailable ? speechSettings : undefined,
        localModels: settingsLocalModels,
        plugins: shownPluginState.list,
        onShowSection: (section) => setSettingsSection(section),
        agentsOverview: {
          count: settingsAgents.listing?.agents.length ?? null,
          onOpen: () => {
            showHostOn("agents", settingsHost);
            setSidebarView("agents");
            setSidebarHidden(false);
          },
        },
        agents: settingsHostLocal ? setup.agents : settingsAgentsOn.agents,
        statusError: settingsHostLocal ? setup.statusError : settingsAgentsOn.statusError,
        checking: settingsHostLocal ? setup.checking : settingsAgentsOn.checking,
        onRecheck: settingsHostLocal ? setup.recheck : settingsAgentsOn.recheck,
        // This PC's picker browses this PC: a host on another computer finds its own.
        onLocateAgent: settingsHostLocal ? setup.locateAgent : undefined,
        onClearAgentOverride: settingsHostLocal
            ? launcher.clearAgentPath
            : (backend) => {
                void writeSettingsOn(settingsHost, {
                  backendPaths: { [backend]: null },
                }).then(settingsAgentsOn.recheck);
              },
        onShowWalkthrough: () => void desktop.invoke("walkthrough:open", { step: 1 }),
        roots: kept.scanRoots,
        projectCount: settingsHostLocal
            ? (discovery?.projects.length ?? 0)
            : (remoteWork?.discovery?.projects.length ?? 0),
        scanning: settingsHostLocal ? launcher.scanning : (remoteWork?.scanning ?? false),
        onAddRoot: launcher.addRoot,
        onAddRootPath: settingsHostLocal ? undefined : addRootOn,
        onRemoveRoot: settingsHostLocal
            ? launcher.removeRoot
            : (path) => {
                void bridgeFor(settingsHost)
                  .invoke("roots:remove", { path })
                  .then(
                    () => rescanOn(settingsHost),
                    () => undefined,
                  );
              },
        pinnedProjects: kept.pinnedProjects,
        // The same writer the tree's star goes through, so the two surfaces
        // cannot hold different ideas of what is pinned.
        onUnpinProject: (path) => togglePinOn(settingsHost, path),
        appearance: {
          theme: settings?.theme ?? DEFAULT_SETTINGS.theme,
          themeDark: settings?.themeDark ?? DEFAULT_SETTINGS.themeDark,
          themeLight: settings?.themeLight ?? DEFAULT_SETTINGS.themeLight,
          paneGap: settings?.paneGap ?? DEFAULT_SETTINGS.paneGap,
          cornerRadius: settings?.cornerRadius ?? DEFAULT_SETTINGS.cornerRadius,
          density: settings?.density ?? DEFAULT_SETTINGS.density,
          accentColor: settings?.accentColor ?? DEFAULT_SETTINGS.accentColor,
          messageColor: settings?.messageColor ?? DEFAULT_SETTINGS.messageColor,
        },
        onAppearanceChange: writeSettings,
        themes: themes.listing,
        themeState: themes.state,
        onOpenThemesFolder: themes.openFolder,
        onDuplicateTheme: themes.duplicate,
        updateCheck: kept.updateCheck,
        onUpdateCheckChange: (updateCheck) => writeHostSettings({ updateCheck }),
        appVersion: info?.version ?? null,
        // From `app:info` rather than from a check's result: the states that
        // produce no result are exactly the ones where somebody wants this link.
        releasesUrl: info?.releasesUrl ?? null,
        update: check.view,
        updateError: check.error,
        updateChecking: check.checking,
        onCheckForUpdate: check.check,
        onInstallUpdate: check.install,
        onOpenReleases: () => {
          if (info?.releasesUrl !== undefined)
            void desktopOpenExternal(info.releasesUrl);
        },
        terminal: terminalSettings,
        onTerminalChange: launcher.writeSettings,
        // The stack the terminals are actually running, so the preview well
        // cannot show a font the panes are not using.
        terminalFontStack: terminalFontStack(terminalSettings.terminalFontFamily),
        terminalShell: kept.terminalShell,
        onTerminalShellChange: (terminalShell) =>
          writeHostSettings({ terminalShell }),
        shells: settingsShells,
        onLocateShell: settingsHostLocal ? locateShell : undefined,
        onShellPath: chooseShellPathOn,
        // What the archive on the host Settings shows holds, kept current by
        // that host's `archive:changed`.
        archiveStats: settingsArchiveStats,
        transcriptArchiveMaxBytes: kept.transcriptArchiveMaxBytes,
        // The authored templates, so the built-in Starter row does not make an
        // empty templates folder read as one that has something in it.
        templateCount: templates.templates.filter((choice) => !choice.builtIn).length,
        templatesDir: templates.templatesDir,
        onManageTemplates: templates.openManager,
        onRevealTemplates: () => launcher.reveal(templates.templatesDir),
        browserReach: settings?.browserReach ?? DEFAULT_SETTINGS.browserReach,
        onBrowserReachChange: (browserReach) => writeSettings({ browserReach }),
        browserSearch: settings?.browserSearch ?? DEFAULT_SETTINGS.browserSearch,
        onBrowserSearchChange: (browserSearch) =>
          writeSettings({ browserSearch }),
        browserMcp: kept.browserMcp,
        onBrowserMcpChange: (browserMcp) => writeHostSettings({ browserMcp }),
        browserMcpLocalOnly: settings?.browserMcpLocalOnly ?? DEFAULT_SETTINGS.browserMcpLocalOnly,
        onBrowserMcpLocalOnlyChange: (browserMcpLocalOnly) =>
          writeSettings({ browserMcpLocalOnly }),
        sessionMcp: kept.sessionMcp,
        onSessionMcpChange: (sessionMcp) => writeHostSettings({ sessionMcp }),
        sessionAgents: kept.sessionAgents,
        onSessionAgentsChange: (sessionAgents) =>
          writeHostSettings({ sessionAgents }),
        desktopMcp: kept.desktopMcp,
        onDesktopMcpChange: (desktopMcp) => writeHostSettings({ desktopMcp }),
        artifacts: kept.artifacts,
        onArtifactsChange: (artifacts) => writeHostSettings({ artifacts }),
        agentLimits: {
          agentChildrenPerParent: kept.agentChildrenPerParent,
          agentCommandsPerParent: kept.agentCommandsPerParent,
          agentSessionsPerHost: kept.agentSessionsPerHost,
          agentDepth: kept.agentDepth,
          agentStartsPerParent: kept.agentStartsPerParent,
        },
        onAgentLimitsChange: (limits) => writeHostSettings(limits),
        defaultBackend: kept.defaultBackend,
        onDefaultBackendChange: (defaultBackend) =>
          writeHostSettings({ defaultBackend }),
        newSessionView: (settings ?? DEFAULT_SETTINGS).newSessionView,
        onNewSessionViewChange: (newSessionView) =>
          writeSettings({ newSessionView }),
        notifyDefault: kept.notifyDefault,
        onNotifyDefaultChange: (notifyDefault) =>
          writeHostSettings({ notifyDefault }),
        notifyFromComputer: kept.notifyFromComputer,
        onNotifyFromComputerChange: (notifyFromComputer) =>
          writeHostSettings({ notifyFromComputer }),
        restoreWithoutAsking: settings?.restoreWithoutAsking ?? DEFAULT_SETTINGS.restoreWithoutAsking,
        onRestoreWithoutAskingChange: (restoreWithoutAsking) =>
          writeSettings({ restoreWithoutAsking }),
        quitSessions: quitChoice(currentSettings, settingsHost),
        // Kept on this device for each computer; the picked one's alone changes.
        onQuitSessionsChange: (choice) =>
          writeSettings({
            quitSessions: {
              ...currentSettings.quitSessions,
              [settingsHost]: choice,
            },
          }),
        onStopHost: askStopHost,
        hostLogFile: info?.hostLogFile ?? null,
        hosts: remoteHosts.map((host) => ({
          host,
          connection: remoteView[host.id]?.connection ?? null,
        })),
        reach: hostReach.get(settingsHost) ?? null,
        sharing: hostSharing(settingsHost),
        localAway: !localReached,
        onAddHost: () => setAddingHost(true),
        // Forgets it on this device with its quit choice; nothing on it ends.
        onRemoveHost: (id) =>
          writeSettings(withoutRemoteHost(currentSettings, id)),
        // Main checks, installs and updates floti there, after the yes the
        // window asks for; the window never says what to run.
        hostInstall,
        // The path the desktop installed floti at there, which every line run there
        // starts with from now on.
        onHostInstalled: (id, floti, system) =>
          writeSettings({
            hosts: currentSettings.hosts.map((host) =>
              host.id === id ? { ...host, floti, system } : host,
            ),
          }),
        hostUpdateRequest,
        onHostUpdateStarted: () => setHostUpdateRequest(null),
        onReconnectHost: (id) => remoteHostLinks.reconnect(id),
        localHost: localVersions === null
            ? null
            : { versions: localVersions, onRestart: askRestartHost },
        devices: devicesSettings,
        filesWrap,
        onFilesWrapChange: setFilesWrap,
        keys: {
          values: settings ?? DEFAULT_SETTINGS,
          onChange: (setting, next) => writeSettings({ [setting]: next }),
          record: (setting, onHeard) => {
            const off = desktop.on("panelKeys:heard", onHeard);
            return desktop
              .invoke("panelKeys:record", {
                kind: setting === "panelKey" ? "panel" : "session",
              })
              .finally(off);
          },
          onGiveUp: () => desktop.send("panelKeys:leave"),
        },
        onTranscriptArchiveMaxBytesChange: (transcriptArchiveMaxBytes) =>
          writeHostSettings({ transcriptArchiveMaxBytes }),
      };
  };

  /** The page in front of a plugin's panel of pages. */
  /** What a page shows, or a panel that is no terminal and no file: `compact` when it shares the room. */
  const renderPage = (ref: PaneRef, compact: boolean): ReactNode => {
    switch (ref.kind) {
      case "project": {
        if (hostOf(ref) !== LOCAL_HOST_KEY) {
          const host = hostOf(ref);
          const project = remoteProjectOf(host, ref.path);
          return project ? (
              <ProjectPane
                key={paneId(ref)}
                project={project}
                host={hostName(host)}
                onLaunch={(p) => void launchOn(host, p)}
                backends={launchBackendsOn(host)}
                onLaunchOn={(p, backend) => void launchPicked(host, p, backend)}
                onOpenFiles={(p) => openFilesAt(p, host)}
                onOpenTerminal={(p) => openTerminal(p.path, host)}
                onSaveAsProfile={(p) => saveAsProfileOn(host, p)}
                launching={launchingPath === project.path}
                launchError={startFailure.textFor(host, project.path)}
              />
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
            shares={shares}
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
            panel={ref}
            onResume={(page, agent) =>
              resumeOnce(page.sessionId, () =>
                resumeConversation(hostOf(page), page.sessionId, agent),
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
      case "browser": {
        // Without Chromium's sandbox no page opens, and this says how to turn
        // it on where a page would be.
        if (!browsers.availability.available)
          return (
            <BrowserOff
              command={browsers.availability.command}
              onCopy={copyCommand}
              onReadMore={() => void desktopOpenExternal(BROWSER_SANDBOX_DOC)}
            />
          );
        const view =
          ref.page === undefined ? undefined : browserViews.get(ref.page);
        if (view === undefined) return null;
        return (
          <div className="h-full min-h-0">
            <BrowserPage
              key={view.id}
              page={view}
              browsers={browsers}
              focusRequest={
                browserFocus?.page === view.id ? browserFocus.what : null
              }
              onFocusRequestDone={browserFocusDone}
              searchEngine={browserSearchName(
                settings?.browserSearch ?? DEFAULT_SETTINGS.browserSearch,
              )}
              canShare={settings?.browserMcp ?? DEFAULT_SETTINGS.browserMcp}
              consoleOpen={consolePages.has(view.id)}
              onToggleConsole={toggleConsole}
              onOpenExternal={(url) => void desktopOpenExternal(url)}
              onClearHistory={() => {
                browsers.clearHistory();
                commitHeld(forgetWebPages);
              }}
            />
          </div>
        );
      }
      case "agent":
      case "agent-draft":
        return renderAgent(ref);
      case "settings": {
        const data = settingsData();
        return (
          <SettingsFrame
            data={data}
            onSearching={setSettingsSearching}
            opened={settingsOpened}
            current={settingsSection}
            onSelect={setSettingsSection}
            speech={isSpeechAvailable}
            choice={settingsChoice}
            // As a panel it has a panel's header.
            onClose={ref === page ? leavePage : undefined}
          >
            {renderSettings(data)}
          </SettingsFrame>
        );
      }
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
      case "restore":
        if (restoreOffer === null && restoreUnread === null)
          // Kept only while it waits for the host; it fills in once it answers.
          return (
            <RestoreWaitingPane
              hostName={LOCAL_HOST_NAME}
              onNotNow={() =>
change(closePage)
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
change(closePage)
              }
            />
          );
        return (
          <RestorePane
            // Opened again with what a lost session asked for ticked.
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
      case "files":
        // A session or a terminal is its terminal, a file its view and Files its tree, drawn by `viewOf`.
        return null;
    }
  };

  /**
   * A file's view: the code on the panel itself, no page gutter around it -
   * or, for a note or an artifact, the document, with the code as its Source.
   */
  const renderFile = (ref: FileRef): JSX.Element => {
    const on = hostOf(ref);
    const key = fileKey(ref.path, on);
    const changes = fileChanges.of(ref);
    if (changes?.shown === true)
      return (
        <FileChangesPane
          key={`${on} ${String(changes.session)} ${changes.path}`}
          host={on}
          session={changes.session}
          path={changes.path}
        />
      );
    const state = files.open.get(key);
    const opened = fileReveals.get(key) ?? null;
    const goTo = opened !== null && "heading" in opened ? opened : null;
    const reveal = opened !== null && "line" in opened ? opened : null;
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
      <DocumentPane
        key={paneId(ref)}
        host={on}
        scopePath={scopeOf(ref)}
        path={ref.path}
        kind={kind}
        mode={docModes.get(key) ?? "preview"}
        source={code}
        highlight={reveal?.term ?? null}
        goTo={goTo}
        draftKey={key}
        readOnly={state?.view?.readOnly}
        onDirtyChange={(dirty) => markDocDirty(key, dirty)}
        onHighlight={desktopHighlight}
        onOpenPath={(path, place) => openLinked(ref, on, path, place)}
        onBrokenLink={setLinkProblem}
        onOpenExternal={openLink}
      />
    );
  };

  // ---------------------------------------------------------------------------
  // The frame
  // ---------------------------------------------------------------------------

  const failedCommands = useFailedCommands();
  /** Each session with what it started, by its panel: what its capsules are. */
  const familiesById = new Map<string, FamilyRow<SessionRecord>>();
  for (const [host, there] of sessionsByHost) {
    const add = (rows: readonly FamilyRow<SessionRecord>[]): void => {
      for (const row of rows) {
        familiesById.set(paneId(sessionRef(row.session.id, host)), row);
        add(row.children);
      }
    };
    // A command that failed stays until it is looked at.
    const shown = [...onScreenOn(host), ...failedCommands.unseen(host, there)];
    add(sessionFamilies(there, new Set(shown)));
  }

  /** Opens what a session serves on `port`: from another computer over this PC's loopback, where main brings it. */
  const openPort = (host: string, session: number, port: number): void => {
    if (host === LOCAL_HOST_KEY)
      openBrowser({ url: `http://localhost:${String(port)}/` });
    else
      desktop.invoke("forwards:open", { host, session, port }).then(
        (forward) => openBrowser({ url: forwardedAddress(forward) }),
        (error: unknown) => setMenuError(readable(error)),
      );
  };
  const restorePanel = (id: string): void => {
    commit((current) => focusPanel(current, id));
    keyboardToPanel();
  };

  const renderSession = (
    ref: SessionRef,
    { arrangement, focused }: DrawnAt,
  ): ReactNode => {
    const host = hostOf(ref);
    const record = sessionAt(ref)?.record;
    if (record === undefined) return null;
    const isLocal = host === LOCAL_HOST_KEY;
    return (
      <SessionPanel
        key={paneId(ref)}
        host={host}
        session={record}
        project={projectNameOn(host, record.projectPath ?? record.cwd)}
        focused={focused}
        view={sessionViews.viewOf(host, record)}
        terminal={{
          // A host that dropped keeps the last screen, dimmed with input off
          // under a banner; the session is still running there, and the
          // terminal reattaches once it is back.
          windowsBuild: info?.windowsBuild ?? null,
          onClose: (id) => closing.close(paneId(sessionRef(id, host))),
          ...resumeOf(host, record),
          ...(isLocal
            ? { hostGone: hostLink.lost !== null }
            : { hostLost: hostAway(host) ?? undefined }),
          ...(isLocal && record.status === "lost"
            ? {
                lost: {
                  hostName: LOCAL_HOST_NAME,
                  restoreReady:
                    hostLink.lost === null &&
                    (restoreOffer?.sessions.some(
                      (each) => each.id === record.id && each.blocked === null,
                    ) ??
                      false),
                  onRestore: () => restoreSession(record.id),
                },
              }
            : {}),
        }}
        activity={activityOf(host, record) ?? null}
        artifacts={artifacts.get(host)}
        family={familiesById.get(paneId(ref))}
        pages={isLocal ? drivenPages(ref.id, browserViews, held, browsers.icons) : NO_PAGES}
        side={{
          pages: isLocal
            ? drivenPages(
                ref.id,
                browserViews,
                held.filter((each) => !hasPanel(arrangement, paneId(each))),
                browsers.icons,
              )
            : NO_PAGES,
          publicArtifacts: publicArtifacts(shares.get(host)),
          iconOf: pluginIconOf,
          shown: shownPanels(arrangement, host),
          resources: isLocal
            ? machineSessions.resources
            : (remoteView[host]?.resources ?? NO_RESOURCES),
          onLook: lookAtPorts,
          hidden: (settings ?? DEFAULT_SETTINGS).chatSideHidden,
          onOffered: chatSides.onOffered,
          onOpenPort: openPort,
        }}
        nowOf={(session) => nowOf(host, session)}
        isOpen={(child) =>
          hasPanel(arrangement, paneId(sessionRef(child, host)))
        }
        now={now}
        onOpenChild={(child) => {
          const opened = sessionRef(child, host);
          if (sessionAt(opened)?.record.status !== "running")
            failedCommands.look(opened);
          arrangements.showBeside(opened, ref);
        }}
        onOpenPage={(id) =>
          openPanelHere({ kind: "browser", page: id }, { host, maker: ref })
        }
        onView={showSessionView}
        onOpenArtifact={openPublished}
        onOpenFile={openChatFile}
        onOpenEdits={openEdits}
        onOpenLink={openLinkedPage}
        onTrouble={setMenuError}
      />
    );
  };

  const renameSession = (host: string, id: number, label: string | null): void => {
    if (host === LOCAL_HOST_KEY) void sessionState.rename(id, label);
    else
      void bridgeFor(host)
        .invoke("session:rename", { id, label })
        .then((record) => adoptThere(host, record));
  };

  /** Takes a session out of the group its row stands under. */
  const takeOutRow = (host: string, group: string, id: string): void => {
    const record = recordOfRow(host, id);
    if (record !== undefined)
      groups.takeOut(host, group, sessionRef(record.id, host));
  };
  /** Whether the dragged row's session can be put in this group. */
  const groupTakesCarried = (host: string, id: string): boolean => {
    if (carried === null) return false;
    const isCarried = (row: { host: string; id: string }): boolean =>
      row.host === carried.host && row.id === carried.id;
    const row = sidebarRows.find(isCarried);
    const group = groupRows.find((each) => each.host === host && each.id === id);
    if (row === undefined || group === undefined) return false;
    const { sessions, arrangement } = groups.inside(host, id);
    return canJoinGroup(
      { ...row, record: recordOfRow(row.host, row.id) },
      group,
      sessions.includes(row.id) || holdsPanel(arrangement, row.id),
    );
  };
  /** Puts the dragged row's session in this group, out of the one its row stands under. */
  const putCarriedIn = (host: string, group: string): void => {
    if (carried === null || !groupTakesCarried(host, group)) return;
    rowDragKeyboard.end(true);
    const record = recordOfRow(host, carried.id);
    if (record !== undefined)
      void groups.putIn(host, group, sessionRef(record.id, host), carried.group);
  };
  /** What a right-click on a row of the sidebar offers. */
  const rowEntries = (
    host: string,
    id: string,
    group?: string,
  ): MenuEntry[] => {
    const record = recordOfRow(host, id);
    const kind = sidebarRows.find(
      (row) => row.host === host && row.id === id,
    )?.kind;
    return kind === undefined
      ? []
      : rowMenu({
          kind,
          record,
          servers: record === undefined ? [] : serversUnder(host, record.id),
          canStandBeside:
            panelsOf(onShow).length > 0 && canPlaceRow(host, id),
          canResume:
            record !== undefined &&
            (endedConversation(record) !== null ||
              mayReturn(sessionRef(record.id, host))),
          inGroup: group !== undefined,
        });
  };
  const onRowMenu = (
    host: string,
    id: string,
    item: string,
    group?: string,
  ): void => {
    const record = recordOfRow(host, id);
    const ref = refOfRow(host, id);
    if (item === "open") openRow(host, id, group);
    else if (item === TAKE_OUT) {
      if (group !== undefined) takeOutRow(host, group, id);
    }
    else if (item === "beside") {
      const beside = inFocus === null ? null : paneId(inFocus);
      placeRow(
        { host, id },
        beside !== null && isTiled(onShow, beside) ? beside : null,
        "right",
      );
    } else if (item === SESSION_DETAILS) setDetails({ host, id });
    else if (record !== undefined) {
      if (item === "close") endSession(host, record.id);
      else if (item === "resume") {
        const conversation = endedConversation(record);
        if (conversation === null) restoreSession(record.id);
        else
          void resumeEnded(host, record, conversation)?.then((problem) => {
            if (problem !== null) setMenuError(problem);
          });
      } else onSessionMenu({ id: record.id, host }, item);
    } else if (ref === undefined) return;
    else if ("undrawn" in ref)
      closing.endTerminal(refOfTerminal(host, ref.undrawn));
    else if (ref.kind === "terminal") closing.endTerminal(ref);
    else if (item === "close") {
      const isLast = arrangements.closeLoose(host, id);
      if (isLast && ref.kind === "browser" && ref.page !== undefined)
        browsers.close(ref.page);
    }
  };

  /** A panel as it is drawn: here, or in a window of its own. */
  const viewOf: ViewOf = (ref, at) => {
    const { maker, focused, alone } = at;
    const subject = panelSubject(ref, maker, panelFacts);
    if (subject === undefined) return null;
    const host = hostOf(ref);
    switch (ref.kind) {
      case "session": {
        const of = { id: ref.id, host };
        const record = sessionAt(ref)?.record;
        const id = paneId(ref);
        const inGroup = groupIn(
          holdsPanel(onShow, id)
            ? arrangements.shown
            : out.find((each) => each.id === id)?.key,
          ref,
        );
        if (record === undefined)
          return {
            subject,
            body: (
              <EmptyState
                icon={<HistoryIcon width={18} height={18} />}
                title="Not running"
                action={{
                  label: "Resume",
                  onClick: () => restoreSession(ref.id),
                  secondary: true,
                }}
              />
            ),
          };
        return {
          subject,
          body: renderSession(ref, at),
          actions: hasChat(record)
            ? [
                ...(chatSides.isOffered(host, ref.id)
                  ? [
                      sideSwitch(
                        (settings ?? DEFAULT_SETTINGS).chatSideHidden,
                        (chatSideHidden) => writeSettings({ chatSideHidden }),
                      ),
                    ]
                  : []),
                viewSwitch(sessionViews.viewOf(host, record), (view) =>
                  showSessionView(host, ref.id, view),
                ),
              ]
            : [],
          menu: {
            entries: [
              ...(inGroup === null
                ? []
                : [
                    {
                      kind: "item",
                      id: TAKE_OUT,
                      label: "Take out of group",
                    } as const,
                  ]),
              ...sessionMenu(sessionOfRef(of), serversUnder(host, ref.id)),
            ],
            onSelect: (item) => {
              if (item === TAKE_OUT && inGroup !== null)
                groups.takeOut(inGroup.host, inGroup.group, ref);
              else onSessionMenu(of, item);
            },
          },
          onRename: (label) => renameSession(host, ref.id, label),
          talk: sessionViews.viewOf(host, record) === "terminal" && (
            <TerminalTalk
              key={id}
              place={id}
              terminal={() => getTerminal(ref.id, host)}
              isLive={record.status === "running" && hostAway(host) === null}
              now={() => speechGiven.sessionNow(host, ref.id)}
            />
          ),
        };
      }
      case "terminal":
        return {
          subject,
          talk: (
            <TerminalTalk
              key={paneId(ref)}
              place={paneId(ref)}
              terminal={() => getShell(terminalShellKey(ref.id), host)}
              isLive={hostAway(host) === null}
              now={() => {
                const shell = shellNumber(terminalShellKey(ref.id), host);
                return {
                  run: shell === null ? null : String(shell),
                  activity: undefined,
                };
              }}
            />
          ),
          body: (
            <PlainTerminalPane
              key={paneId(ref)}
              id={ref.id}
              path={ref.path}
              pterm={ref.pterm}
              startedAtMs={ref.startedAtMs}
              onOpened={terminalOpened}
              active={focused}
              windowsBuild={
                host === LOCAL_HOST_KEY ? (info?.windowsBuild ?? null) : null
              }
              {...(host === LOCAL_HOST_KEY
                ? {}
                : { host, hostName: hostName(host) })}
              hostLost={hostAway(host) ?? undefined}
            />
          ),
          menu: {
            entries: TERMINAL_MENU,
            onSelect: () => closing.endTerminal(ref),
          },
        };
      case "file": {
        const canEdit = files.editor !== null && host === LOCAL_HOST_KEY;
        const onReveal = revealOn(host);
        return {
          subject,
          body: <div className="absolute inset-0">{renderFile(ref)}</div>,
          modes: modesOf(ref),
          menu: {
            entries: [
              ...(canEdit
                ? [{ kind: "item", id: "editor", label: "Open in VS Code" } as const]
                : []),
              ...(onReveal === undefined
                ? []
                : [{ kind: "item", id: "reveal", label: showInFileManager() } as const]),
              { kind: "item", id: "copy", label: "Copy path" },
            ],
            onSelect: (item) => {
              if (item === "editor")
                openInEditor(
                  ref.path,
                  fileCarets.current.get(fileKey(ref.path)) ?? null,
                );
              else if (item === "reveal") onReveal?.(ref.path);
              else
                void copyPath(ref.path).then((copied) => {
                  if (!copied) setMenuError("The path could not be copied.");
                });
            },
          },
        };
      }
      case "files": {
        const canEdit = files.editor !== null && host === LOCAL_HOST_KEY;
        const onReveal = revealOn(host);
        const goToFile = (): void =>
          openQuickOpen("files", { root: ref.root, host });
        return {
          subject,
          body: (
            <FilesPane
              key={paneId(ref)}
              host={host}
              root={ref.root}
              isReached={
                host === LOCAL_HOST_KEY
                  ? localReached
                  : connectedHostIds.includes(host)
              }
              name={projectNameOn(host, ref.root)}
              selectedPath={
                lastFile !== undefined && hostOf(lastFile) === host
                  ? lastFile.path
                  : null
              }
              onOpen={(path, keep) => {
                // The file opens beside the tree, never in its place.
                at.commit((current) => keepPanel(current, paneId(ref)));
                openFileAt(ref.root, path, keep, undefined, host);
              }}
              onReveal={onReveal}
              onCopyPath={copyPath}
              onOpenInEditor={
                canEdit ? (path) => openInEditor(path, null) : null
              }
              onGoToFile={goToFile}
            />
          ),
          menu: {
            entries: [
              { kind: "item", id: "find", label: "Go to file" },
              ...(canEdit
                ? [{ kind: "item", id: "editor", label: "Open in VS Code" } as const]
                : []),
              ...(onReveal === undefined
                ? []
                : [{ kind: "item", id: "reveal", label: showInFileManager() } as const]),
            ],
            onSelect: (item) => {
              if (item === "find") goToFile();
              else if (item === "editor") openInEditor(ref.root, null);
              else onReveal?.(ref.root);
            },
          },
        };
      }
      case "artifact":
        return {
          subject,
          body: <div className="absolute inset-0">{renderPage(ref, !alone)}</div>,
          actions: shareActions({
            host,
            artifact: ref.artifact,
            title: subject.name,
            status: shares.get(host),
            onOpen: openLink,
            onCopy: copyCommand,
            onSettings: () => openSettings("sharing", host),
          }),
        };
      default:
        return {
          subject,
          body: <div className="absolute inset-0">{renderPage(ref, !alone)}</div>,
        };
    }
  };

  const known = panelViews({
    onShow: page === null ? onShow : null,
    out,
    inFront: apart?.id ?? null,
    arrangementAt,
    commit,
    commitAt,
    viewOf,
    trailOf: trails.of,
    subjectOf: (ref, maker) => panelSubject(ref, maker, panelFacts),
    onShowTab: (ref, at, stays) => {
      trails.tabComes(ref);
      const id = paneId(ref);
      at.commit((current) =>
        at.isOut ? bringTab(current, id) : focusPanel(current, id),
      );
      if (!stays && !at.isOut) keyboardToPanel();
    },
    onCloseTab: (id, at) => {
      closing.close(id);
      if (!at.isOut) keyboardToPanel();
    },
  });
  const views = useStandIns(known, out, (ref) =>
    hostOf(ref) === LOCAL_HOST_KEY ||
    connectedHostIds.includes(hostOf(ref)) ? null : (
      <p className="absolute inset-0 grid place-content-center text-fg-muted">
        {hostName(hostOf(ref))} is not connected
      </p>
    ),
  );
  /**
   * Ctrl+W and Ctrl+F4 close the tab in front, as they close a web page:
   * in a panel that has several, or that is a plugin's own. The caret may be
   * in the desktop's chrome or in a plugin's page, which forwards a key it did
   * not take. Gated as the browser's keys are, and never taken from a terminal.
   */
  const frontTabs =
    frontId === null ? undefined : views.get(frontId)?.tabs;
  const isStripPage =
    front?.kind === "plugin" &&
    hostOf(front) === LOCAL_HOST_KEY &&
    plugins.get(front.plugin)?.pageStrip === true;
  useWindowKeys((event, view) => {
    // A web page has the browser's own keys.
    if (frontId === null || front?.kind === "browser") return;
    if (frontTabs === undefined && !isStripPage) return;
    if (!hasPrimaryModifier(event) || event.shiftKey || event.altKey) return;
    // Ctrl+F4 is Windows' second close chord; a Mac has only Cmd+W.
    if (event.key.toLowerCase() !== "w" && (event.key !== "F4" || isMac()))
      return;
    if (keysTaken(view) || view.document.activeElement?.closest(".xterm"))
      return;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    closing.close(frontId);
    if (apart === undefined) keyboardToPanel();
  });

  /** Ctrl+F is Settings' own search while Settings is in front; a panel's or a terminal's find has it otherwise. */
  useWindowKeys((event, view) => {
    if (front?.kind !== "settings") return;
    if (!hasPrimaryModifier(event) || event.shiftKey || event.altKey) return;
    if (event.key.toLowerCase() !== "f" || keysTaken(view)) return;
    if (!focusSettingsSearch(view.document)) return;
    event.preventDefault();
    event.stopPropagation();
  });

  /**
   * Ctrl+Tab goes through the tabs of the panel in focus, and where it has none
   * through the panels on show as one ring. In capture, so it
   * never reaches a focused terminal. Ctrl+Shift+Tab is not bound by Claude
   * Code; Shift+Tab alone is (it cycles permission modes) and is deliberately
   * left alone. Ctrl on every OS: Cmd+Tab is the system's app switcher.
   */
  useWindowKeys((event, view) => {
    if (event.key !== "Tab" || !event.ctrlKey || event.altKey || event.metaKey)
      return;
    event.preventDefault();
    event.stopPropagation();
    if (frontTabs === undefined) comeHome(view);
    goToTabRef.current(event.shiftKey ? -1 : 1);
  });
  const goToTab = (step: 1 | -1): void => {
    if (frontTabs !== undefined) {
      frontTabs.onShow(tabToward(frontTabs, step), false);
      return;
    }
    change((current) =>
      changeOnShow(closePage(current), (now) => {
        const next = panelAfter(now, step);
        return next === null ? now : focusPanel(now, next);
      }),
    );
  };
  useEffect(() => {
    goToTabRef.current = goToTab;
  });

  const outIds = new Set(out.map(({ id }) => id));
  /** What is drawn somewhere: a panel that is out has to have its window first. */
  const bodied = [...views].filter(
    ([id]) => !outIds.has(id) || windowsOpen.has(id),
  );
  useWindowsFollow(
    panelWindows,
    out.map(({ id, window }) => ({
      id,
      window,
      title: views.get(id)?.subject.name ?? null,
    })),
    bodied.map(([id]) => id),
    {
      onReturn: (id) => commitHeld((current) => dockPanel(current, id)),
      onMoved: (id, window) => {
        const key = out.find((panel) => panel.id === id)?.key;
        if (key !== undefined)
          commitAt(key, (current) => floatPanel(current, id, window));
      },
    },
  );

  const inFocus = focusedPanel(onShow);
  /** What the picker opens is of the host of the arrangement it opens in. */
  const pickerOn = arrangements.host ?? frontRefHost;
  const pickerHost = connectedHostIds.includes(pickerOn)
    ? pickerOn
    : LOCAL_HOST_KEY;
  const pickerPlace = whereOn({
    host: pickerHost,
    folders: [
      ...(frontPlace === null ? [] : [frontPlace]),
      ...recentPanels.flatMap((ref) => {
        const path = folderOf(ref, sessionsById, remoteSessionOf);
        return path === null ? [] : [{ host: hostOf(ref), path }];
      }),
    ],
    home: pickerHost === LOCAL_HOST_KEY ? (info?.home ?? null) : null,
    known: files.scopes.get(pickerHost),
    projectName: (path) => projectNameOn(pickerHost, path),
  });
  const pickerFiles =
    pickerPlace.project === null
      ? null
      : files.listingOf({ root: pickerPlace.project.path, host: pickerHost });
  const pickerReading =
    pickerPlace.project === null
      ? null
      : pickerFiles === null
        ? "Reading files…"
        : pickerFiles.error;
  /** The one way to open something beside a panel or in a group, on `edge` of the panel in focus where one was asked for. */
  const openPicker = (label: string, edge: PaneEdge | null = null): void => {
    noteForPicker();
    placeNext(edge ?? "apart");
    if (pickerPlace.project !== null)
      loadListing({ root: pickerPlace.project.path, host: pickerHost });
    setPicking(label);
  };
  const findToOpen = (typed: string) =>
    findChoices(typed, {
      host: pickerHost,
      sessions: (sessionsByHost.get(pickerHost) ?? []).flatMap((record) => {
        const ref = sessionRef(record.id, pickerHost);
        const subject = panelFacts.sessionOf(ref);
        const isListed =
          record.status === "running" ||
          sidebarRows.some(
            (row) => row.host === pickerHost && row.id === paneId(ref),
          );
        return subject === undefined || !isListed
          ? []
          : [
              {
                ref,
                name: subject.name,
                icon: subject.icon,
                project: projectNameOn(
                  pickerHost,
                  record.projectPath ?? record.cwd,
                ),
              },
            ];
      }),
      terminals: terminalRows(
        plainTerminals.get(pickerHost),
        terminalPanelsOn(pickerHost),
        {
          folderName: (path) => terminalFolder(pickerHost, path),
          shown: () => null,
        },
      ),
      artifacts: (artifacts.get(pickerHost) ?? []).map((artifact) => ({
        ref: artifactRef(pickerHost, artifact.id),
        title: artifact.title,
        from: artifact.sessionTitle,
      })),
      pages: [...browserViews.values()]
        .filter(({ url }) => url !== "")
        .map(({ id, title, url }) => ({
          id,
          title,
          url,
          icon: browsers.icons.get(id) ?? null,
        })),
      projects: (files.scopes.get(pickerHost) ?? []).map(({ path, label }) => ({
        path,
        name: label,
      })),
      ...pickerPlace,
      files: pickerFiles?.files ?? null,
      recent: recentPanels.filter(
        (ref) => ref.kind === "browser" || hostOf(ref) === pickerHost,
      ),
      inFocus: inFocus === null ? null : paneId(inFocus),
      onShow: new Set(drawnPanels(onShow).map(paneId)),
      folderName: (path) => projectNameOn(pickerHost, path),
    });
  const openPicked = (target: PickerTarget): void => {
    setPicking(null);
    endPicker(false);
    switch (target.to) {
      case "panel":
        if (target.ref.kind === "file")
          openFileAt(
            target.ref.root,
            target.ref.path,
            true,
            undefined,
            pickerHost,
          );
        else openPanelHere(target.ref, { host: pickerHost, keep: true });
        break;
      case "terminal": {
        const found = refOfRow(pickerHost, target.row);
        if (found !== undefined)
          openPanelHere(
            "undrawn" in found
              ? refOfTerminal(pickerHost, found.undrawn)
              : found,
            { host: pickerHost },
          );
        break;
      }
      case "address":
        openBrowser({ url: target.url, project: null, keep: true });
        break;
      case "new":
        if (target.what === "page")
          openBrowser({ project: null, focusAddress: true, keep: true });
        else if (target.what === "terminal") {
          if (pickerPlace.folder !== null)
            openTerminal(pickerPlace.folder, pickerHost);
        } else {
          askBeside();
          showLauncher(pickerPlace.folder, pickerHost);
          return;
        }
    }
    keyboardToPanel();
  };
  /** The session whose Details are open, as it is now. */
  const detailsRow = ((): Omit<
    SessionDetailsDialogProps,
    "here" | "onLook" | "ports" | "onDismiss"
  > | undefined => {
    if (details === null) return undefined;
    const { host, id } = details;
    const isLocal = host === LOCAL_HOST_KEY;
    const record = recordOfRow(host, id) ?? null;
    const live =
      (record === null
        ? machineSessions.sessions.find(
            (each) => isLocal && `live:${liveSessionId(each)}` === id,
          )
        : isLocal && record.status === "running"
          ? liveByHostSessionId.get(record.id)
          : undefined) ?? null;
    if (record === null && live === null) return undefined;
    return {
      host,
      record,
      live,
      state:
        record === null
          ? agentState(live?.activity)
          : (sessionAt({ id: record.id, host })?.indicator ?? "running"),
      status: statusHint(
        record === null ? (live ?? undefined) : activityOf(host, record),
      ),
      computer: hasSeveralComputers ? hostName(host) : null,
      profileNames: isLocal ? profileNames : undefined,
      there: remoteView[host],
      onReveal: revealOn(host),
    };
  })();
  // Its session has left the lists, as when its computer went away: Details stay closed when it is back.
  if (details !== null && detailsRow === undefined) setDetails(null);
  const groupOnShow = groupRows.find(({ shown }) => shown);
  const leavePage = (): void => {
    // What was asked for on a side of a panel, and not chosen, goes with it.
    placeNext(null);
    closing.leavePage();
  };
  const pageHeader =
    page === null
      ? null
      : pageHead(page, {
          hostName,
          projectOf: panelFacts.projectAt,
          isBad: (id) => badAgentPages.has(id),
          isUnsaved: (id) => docDirty.has(id),
        });
  /** The panels on show, where each of them is in a window of its own. */
  const apartHere = allOut(onShow);
  /** The page over the arrangement, or the panels of the arrangement. */
  const pageOrPanels =
    page !== null && pageHeader !== null ? (
      <section
        data-page={paneId(page)}
        aria-label={panelName(pageHeader)}
        className="absolute inset-0 flex flex-col overflow-clip card"
      >
        {/* Settings has its own, with the search in it. */}
        {page.kind !== "settings" && (
          <PageHeader {...pageHeader} onClose={leavePage} />
        )}
        <div className="pane-body relative min-h-0 flex-1 overflow-clip">
          <div className="absolute inset-0">{renderPage(page, false)}</div>
        </div>
      </section>
    ) : arrangements.host !== null &&
      arrangements.group !== null &&
      panelsOf(onShow).length === 0 ? (
      <div className="absolute inset-0 card">
        <GroupEmpty
          ended={groupOnShow?.ended ?? []}
          resuming={historyResume.resuming !== null}
          onResume={(panel) =>
            groupOnShow !== undefined &&
            resumeInGroup(groupOnShow.host, groupOnShow.id, panel)
          }
          onAdd={() => openPicker("Add panel")}
        />
        <DropTarget
          active={dropping !== null}
          does="open"
          empty
          onDrop={() => dropping !== null && placeRow(dropping, null, "right")}
        />
      </div>
    ) : apartHere.length > 0 ? (
      <div className="absolute inset-0 flex flex-wrap place-content-center card">
        {apartHere.map((ref) => {
          const id = paneId(ref);
          const subject = views.get(id)?.subject;
          return subject === undefined ? null : (
            <InOwnWindow
              key={id}
              subject={subject}
              onShow={() => raiseWindow(id)}
              onReturn={() => returnPanel(id)}
            />
          );
        })}
        <DropTarget
          active={dropping !== null}
          does="open"
          empty
          onDrop={() => dropping !== null && placeRow(dropping, null, "right")}
        />
      </div>
    ) : (
      <PanelArea
        key="panels"
        arrangement={onShow}
        views={views}
        bodies={bodies}
        out={outIds}
        onShowWindow={raiseWindow}
        onReturn={returnPanel}
        onBeside={() => openPicker("Open beside")}
        change={commit}
        onFocus={(id) => commit((current) => focusPanel(current, id))}
        onKeep={(id) => commit((current) => keepPanel(current, id))}
        onZoom={(id) => {
          commit((current) => zoomPanel(current, id));
          keyboardToPanel();
        }}
        onFloat={(id, at) => void floatOut(id, at)}
        onFloatTab={(id, at) => void floatOut(id, at, floatTab)}
        onClose={(id) => {
          closing.close(id);
          keyboardToPanel();
        }}
        onResize={(path, sizes) =>
          commit((current) => resizePanels(current, path, sizes))
        }
        onResizing={setDividerHeld}
        onDragging={onHeaderDragging}
        bodyRef={(id, body) => {
          if (body === null) panelBodies.current.delete(id);
          else panelBodies.current.set(id, body);
        }}
        minimized={minimizedPanels(onShow, commit, viewOf)}
        onRestore={restorePanel}
        onMinimized={keyboardToPanel}
        gap={paneGap}
        onDropIn={
          dropping === null
            ? undefined
            : (_, beside, edge) => placeRow(dropping, beside, edge)
        }
      />
    );
  const groupBar =
    groupOnShow !== undefined ? (
      <GroupBar
        key={groupOnShow.id}
        name={groupOnShow.name}
        layout={groupOnShow.layout}
        sessions={sessionsOnShow.length}
        panels={panelsOf(onShow).length}
        ended={groupOnShow.ended}
        naming={together.naming === arrangements.shown}
        onNamed={(byKey) => {
          together.named();
          if (byKey) keyboardToPanel();
        }}
        onAdd={() => openPicker("Add panel")}
        onRename={(name) =>
          groups.rename(groupOnShow.host, groupOnShow.id, name)
        }
        onResume={(panel) =>
          resumeInGroup(groupOnShow.host, groupOnShow.id, panel)
        }
        onRemove={() => groups.remove(groupOnShow.host, groupOnShow.id)}
      />
    ) : null;
  const restorePanels = (): void =>
    commit((current) => ({ ...current, zoomed: null }));

  const zoomedPanel = standingPanels(onShow).find(
    (ref) => paneId(ref) === onShow.zoomed,
  );
  const ownSession =
    arrangements.session === null
      ? undefined
      : panelFacts.sessionOf(arrangements.session);
  const ownRecord =
    arrangements.session === null
      ? undefined
      : sessionAt(arrangements.session)?.record;
  const parts = titleParts({
    group: groupOnShow?.name ?? null,
    session:
      ownSession === undefined
        ? null
        : {
            name: ownSession.name,
            project:
              ownRecord === undefined
                ? ""
                : projectNameOn(
                    hostOf(arrangements.session!),
                    ownRecord.projectPath ?? ownRecord.cwd,
                  ),
          },
    zoomed:
      zoomedPanel === undefined
        ? null
        : (panelSubject(zoomedPanel, null, panelFacts)?.name ?? null),
  });
  /** What the title bar says of the panels. A page over them has its own header. */
  const title =
    page !== null ? null : onShow.zoomed !== null ? (
      <ZoomTitle
        parts={parts}
        layout={groupOnShow?.layout}
        panels={layoutMap(onShow)}
        onRestore={() => {
          restorePanels();
          keyboardToPanel();
        }}
      />
    ) : (
      (groupBar ?? <TitlePath parts={parts} />)
    );

  // A fact about the machine that qualifies the whole window: the host's
  // default agent (its first, Claude Code) is missing, or it is a version
  // outside what this build was measured against.
  const defaultAgent = setup.agents?.[0] ?? null;
  const bannerKind = setup.bannerDismissed ? null : agentBanner(defaultAgent);

  const toggleView = (view: SidebarView): void => {
    // A zoomed panel has the sidebar's room: who asks for a view of it wants that back.
    if (zoomed) restorePanels();
    if (sidebarShown && sidebarView === view) {
      setSidebarHidden(true);
      return;
    }
    setSidebarView(view);
    setSidebarHidden(false);
  };

  /** A plugin's rail panel, brought up - never put away, as pressing its icon again would. */
  const showPluginPanel = (id: string): void => {
    setSidebarView(pluginRailId(id));
    setSidebarHidden(false);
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
   * A command chosen in the palette. One with a panel opens it; one without is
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

  const railPage = (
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

  // What is not a panel (DESIGN.md "The rail").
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
          railPage(
            "artifacts",
            "Artifacts",
            <ArtifactIcon {...RAIL_ICON} />,
            page?.kind === "artifacts" ? leavePage : showArtifacts,
            page?.kind === "artifacts",
            "data-open-artifacts",
          ),
        ],
        ...railPlugins,
      ]}
      footer={[
        {
          id: "settings",
          label: "Settings",
          icon: <GearIcon {...RAIL_ICON} />,
          kind: "page",
          current: page?.kind === "settings",
          hideable: false,
          onSelect: page?.kind === "settings" ? leavePage : () => openSettings(),
          hooks: { "data-open-settings": true },
        },
      ]}
    />
  );

  const sidebar = !sidebarShown ? null : (
    <>
      <div
        className={cn("flex h-full", sidebarView !== "sessions" && "hidden")}
        onPointerDownCapture={rowDragKeyboard.note}
      >
        <Sidebar
          title="Sessions"
          actions={
            <SidebarAction
              label={`New session (${shortcutLabel("N")})`}
              onClick={openLauncher}
              data-new-session
            >
              <PlusIcon width={16} height={16} />
            </SidebarAction>
          }
        >
          <SessionsSidebar
            groups={groupRows}
            onOpenGroup={(host, id) =>
              id === OPEN_BEFORE_OWNER
                ? arrangements.showLoose(host)
                : groups.show(host, id)
            }
            onAddGroup={
              groupHost == null
                ? undefined
                : (name) => addGroup(groupHost, name)
            }
            groupMenus={{
              onRename: groups.rename,
              onResume: resumeInGroup,
              onRemove: (host, id) =>
                id === OPEN_BEFORE_OWNER
                  ? arrangements.removeLoose(host)
                  : groups.remove(host, id),
            }}
            menus={{
              entriesOf: rowEntries,
              onSelect: onRowMenu,
              onRename: (host, id, name) => {
                const record = recordOfRow(host, id);
                if (record !== undefined) renameSession(host, record.id, name);
              },
            }}
            sessions={inNoGroup(sidebarRows, groupRows)}
            onTakeOut={takeOutRow}
            takesDragged={groupTakesCarried}
            onDropIn={putCarriedIn}
            onOpen={openRow}
            onOpenBeside={(host, id, panel) => {
              const record = recordOfRow(host, id);
              if (record === undefined) return;
              arrangements.showPanelOf(sessionRef(record.id, host), panel);
              keyboardToPanel();
            }}
            onAnswer={(host, id, answer) => {
              const asked = sidebarPrompts.find(
                (each) => each.host === host && each.id === id,
              );
              if (asked !== undefined)
                giveAnswer(host, asked.session, asked.prompt, answer);
            }}
            onClose={(host, id) => {
              const record = recordOfRow(host, id);
              if (record !== undefined) endSession(host, record.id);
            }}
            onHistory={openHistory}
            onDragging={(session) => {
              onPanelDragging(session !== null);
              setCarried(session);
            }}
            noticeActions={noticeActions}
            local={{
              name: LOCAL_HOST_LABEL,
              phase: localPhase,
              onRelist: sessionState.relist,
            }}
            outsideUnread={
              machineSessions.error === null
                ? null
                : {
                    reason: machineSessions.error,
                    onRetry: machineSessions.retry,
                  }
            }
            hosts={hostLines}
            onAddHost={() => setAddingHost(true)}
            onNewSession={openLocalLauncher}
          />
        </Sidebar>
      </div>
      {/* The list is mounted only while it is the view: its rows are titled
          buttons inside the sidebar, and kept hidden in the DOM they would be
          counted by every `aside button[title]` that means "a project row". */}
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
                paneSize={() => launchBox.current}
                onLaunched={(record) => {
                  adoptSession(host.id, record);
                  placeSession(record.id, false, host.id);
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

  /** The start-up steps, or a wait for a host that cannot be used, in place of the panels (`startupView`). */
  const startup = startupView(localStep, {
    layoutArrived: settingsLoaded,
    layoutEmpty: empty,
    hostUnusable: localHostWaiting,
  });

  /**
   * One line over the panels, for what a launch composed and anything that went
   * wrong doing it, first failure first. A launcher error is said in the
   * launcher while it is open; this is for a launch with nowhere else to say it
   * - a new workspace's first session, a profile from the sidebar.
   */
  const treeLaunch: TreeLaunchFailure | null = startFailure.failure;
  const treeNotice = treeLaunchNotice(treeLaunch, front, hostName);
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
          : linkProblem !== null
          ? {
              text: linkProblem,
              failed: false,
              dismiss: () => setLinkProblem(null),
            }
          : !newSession.open && newSession.error !== null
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
      title={title}
      onToggleSidebar={
        zoomed ? undefined : () => setSidebarHidden((hidden) => !hidden)
      }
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
              onUpdateFloti={() => openSettings("computers", LOCAL_HOST_KEY)}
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
          panelKey={{
            label: panelKeyLabel(panelKey, isMac()),
            on: panelKeys.on,
          }}
        />
      }
    >
      <div className="relative h-full w-full">
        {/* From the first frame until the layout arrives: what Floti is doing, never empty panels. */}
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
              bridge={desktop}
              write={writeSettings}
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
              onAddPanel={() => openPicker("Add panel")}
            />
          </div>
        ) : (
          pageOrPanels
        )}
        {/* Beside what lays them out, so that a panel keeps what it shows wherever it goes: another place, or a window. */}
        {bodied.map(([id, view]) => (
          <PanelBody
            key={id}
            id={id}
            bodies={bodies}
            onPress={
              outIds.has(id) || (inFocus !== null && paneId(inFocus) === id)
                ? undefined
                : () => commit((current) => focusPanel(current, id))
            }
          >
            {view.body}
          </PanelBody>
        ))}
        {[...windowsOpen].map(([id, at]) => {
          const view = views.get(id);
          return view === undefined ? null : (
            <PanelApart
              key={id}
              at={at}
              view={view}
              panelKey={panelKey}
              layer={
                id.startsWith("browser:")
                  ? browsers.menuLayerIn(panelWindowName(at.view))
                  : null
              }
              onReturn={() => returnPanel(id)}
            />
          );
        })}
        {panelKeys.on && (
          <PanelKeysHelp
            panelKey={panelKey}
            panel={
              inFocus === null || !panelKeys.hasPanel
                ? null
                : (panelSubject(inFocus, null, panelFacts)?.name ?? "")
            }
            layer={pagesOnShow.size === 0 ? null : browsers.menuLayer}
            strip={stripTakes}
            tabs={frontTabs !== undefined}
          />
        )}
        {picking !== null && (
          <OpenPicker
            label={picking}
            find={findToOpen}
            reading={pickerReading}
            onOpen={({ target }) => openPicked(target)}
            onDismiss={() => {
              setPicking(null);
              placeNext(null);
              endPicker(true);
            }}
          />
        )}
        {detailsRow !== undefined && (
          <SessionDetailsDialog
            {...detailsRow}
            here={machineSessions}
            onLook={lookAtPorts}
            ports={ports}
            onOpenBackground={(live) =>
              openBackground(live).then(() => setDetails(null))
            }
            onStopBackground={stopBackground}
            onDismiss={() => {
              setDetails(null);
              keyboardToPanel();
            }}
          />
        )}
        {/* As much room as a panel alone has under its header, for a session to be started at its size. */}
        <div
          ref={launchBox}
          aria-hidden
          className="pointer-events-none invisible absolute inset-x-0 top-[calc(var(--floti-strip)+12px)] bottom-0"
        />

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
        {quickOpen !== null && (
          <QuickOpenDialog
            rootLabel={projectNameOn(quickOpen.host, quickOpen.root)}
            listing={files.listingOf(quickOpen)}
            recent={files.recentIn(quickOpen)}
            initialMode={quickOpenMode}
            onSearchText={searchText}
            onOpen={(relPath, at) => {
              setQuickOpen(null);
              openFileAt(
                quickOpen.root,
                joinRoot(quickOpen.root, relPath),
                true,
                at,
                quickOpen.host,
              );
              keyboardToPanel();
            }}
            onDismiss={() => {
              setQuickOpen(null);
              keyboardToPanel();
            }}
          />
        )}
        {switcher.isOpen && (
          <Switcher
            find={switcher.find}
            first={usedBefore}
            onGo={switcher.go}
            onDismiss={switcher.dismiss}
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
              openSessionOn(historyHost, id);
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
          <HostLocalModels
            host={newSession.host}
            onSetUp={setUpLocalModelsFromLauncher}
            onConnect={(program) =>
              connectProvider(newSession.host, program, newSession.hide)
            }
          >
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
              projectActions={launcherActions(newSession.host)}
              folders={{
                scanning:
                  newSession.host === LOCAL_HOST_KEY
                    ? launcher.scanning || discovery === null
                    : (hostWork.byHost.get(newSession.host)?.scanning ?? false),
                error:
                  newSession.host === LOCAL_HOST_KEY
                    ? launcher.scanError
                    : hostWork.byHost.get(newSession.host)?.scanError,
                onRescan: () => rescanOn(newSession.host),
                // The folder is picked in this PC's own dialog.
                onAdd:
                  newSession.host === LOCAL_HOST_KEY
                    ? launcher.addRoot
                    : undefined,
                onNewWorkspace: () => {
                  newSession.hide();
                  setup.openDialog("new", newSession.host);
                },
              }}
              onShowing={newSession.loadResumable}
              busy={newSession.busy}
              error={newSession.error}
              now={now}
              onStart={(choice) => void startChosen(choice)}
              onTerminal={(project) => {
                openTerminal(project.path, newSession.host);
                newSession.hide();
              }}
              onDismiss={newSession.hide}
            />
          </HostLocalModels>
        )}
        {/* What a launch composed, and anything that went wrong doing it. Over
            the panes rather than in one, because a profile is launched from the
            sidebar and whatever is on screen at the time is unrelated - and at
            the top, because a hosted TUI's composer lives along the bottom.

            A browser refusal that produced no panel shares it: there is none
            to say it in. Anything that *did* produce a panel says so on that
            panel's own problem line instead. */}
        {toast !== null && (
          <div className="pointer-events-none absolute inset-x-0 top-0 z-40 flex justify-center p-3">
            <LineToast
              text={toast.text}
              failed={toast.failed}
              onDismiss={toast.dismiss}
            />
          </div>
        )}

        {editing !== null && (
          <HostLocalModels host={LOCAL_HOST_KEY} onSetUp={null}>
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
          </HostLocalModels>
        )}
      </div>
    </AppShell>
  );
}
