import {
  LOCAL_HOST_KEY,
  LOCAL_HOST_LABEL,
  type AgentSetup,
  type AppSettings,
  type ArchiveStats,
  type NotifyLevel,
  type BrowserReach,
  type BrowserSearch,
  type DetectedShell,
  type QuitSessions,
  type HostSystem,
  type LocalHostVersions,
  type PluginInfo,
  type SessionView,
  type ThemeListing,
  type ThemeState
} from '@floti/core/types'
import type { DevicesSettingsProps } from './devices'
import type { HostReach } from './reach'
import type { HostSharing } from './SharingPage'
import type { HostInstallActions, SettingsHost } from './HostInstall'
import type { KeySetting, KeyValues, PanelKeySettingProps } from '../PanelKeySetting'
import type { SpeechPageProps } from '../SpeechPage'
import type { LocalModelsData } from './localModelsData'
import type { SettingsSectionId } from '../SettingsSections'

/** What Settings > Agents says of the computer's roles, and where they are. */
export interface AgentsOverview {
  /** How many it has; null until it answers. */
  count: number | null
  onOpen: () => void
}

/** The computer the pages show: every value of a page a computer keeps is its. */
export interface SettingsHostView {
  id: string
  name: string
  /** Another computer: the file pickers browse this PC, so they are not offered for it. */
  remote: boolean
  /**
   * Why its settings are not known, and its pages show Unknown in their
   * place, never defaults: it cannot be reached, or it has not answered yet.
   * Null once they are known.
   */
  unknown: { kind: 'away' } | { kind: 'reading' } | null
}

export const THIS_PC: SettingsHostView = { id: LOCAL_HOST_KEY, name: LOCAL_HOST_LABEL, remote: false, unknown: null }

export interface SettingsPaneProps {
  /** The page on screen; the sidebar lists the others (`SettingsSections`). */
  section: SettingsSectionId
  /** The computer picked; This PC, known, when not given. */
  host?: SettingsHostView | undefined
  /** Picks another. */
  onPickHost: (id: string) => void
  /** Opens another page, or a plugin's own. */
  onShowSection?: ((id: SettingsSectionId) => void) | undefined
  /** Copies text; resolves false when the clipboard refused it. */
  onCopy: (text: string) => Promise<boolean>
  /** Speech dictation on this PC; absent where it does not run. */
  speech?: SpeechPageProps | undefined
  /** The picked computer's local models; absent while its host says nothing of them. */
  localModels?: LocalModelsData | undefined
  /** The picked computer's plugins, for the search; null or absent while they are not read. */
  plugins?: readonly PluginInfo[] | null | undefined
  /** What the host found of each of its agents, in its order. Null until the first read lands. */
  agents: readonly AgentSetup[] | null
  /** Why the agents could not be read, when they could not: shown as Unknown, never as not found. */
  statusError?: string | null
  /** A read the user asked for, so it gets a spinner. */
  checking: boolean
  onRecheck: () => void
  /** This PC's file picker, for an agent's program Floti did not find. Absent for a host on another computer. */
  onLocateAgent?: ((backend: string) => void) | undefined
  /** Forgets the program chosen for an agent - back to whatever the host finds. */
  onClearAgentOverride: (backend: string) => void
  /** Starts the guided first run again at step 1, in its own window. */
  onShowWalkthrough: () => void
  /** The panels' key and those that go to another session, and what asks for another. */
  keys: {
    values: KeyValues
    onChange: (setting: KeySetting, next: string | null) => void
    record: (setting: KeySetting, onHeard: Parameters<PanelKeySettingProps['record']>[0]) => Promise<string | null>
    onGiveUp: () => void
  }

  roots: string[]
  /** What the current roots turned up, so "it worked" is visible here. */
  projectCount: number
  scanning: boolean
  onAddRoot: () => void
  /**
   * A folder on a host on another computer, typed, where this PC's picker
   * cannot browse: resolves with why it was refused, or null once it is scanned.
   */
  onAddRootPath?: ((path: string) => Promise<string | null>) | undefined
  onRemoveRoot: (path: string) => void

  /**
   * `pinnedProjects`, as stored: absolute paths, in the order the setting holds
   * them rather than the order the sidebar shows them.
   *
   * Pins are *made* on the sidebar's own rows, where the project is, and this
   * pane is where the whole set is legible at once - including a path whose
   * folder has gone, which is the one a person comes here to clear. Paths and
   * not names, deliberately: the setting is a list of paths and it is a list of
   * paths that a re-clone invalidates, so the pane shows the value rather than
   * a friendlier rendering of it.
   */
  pinnedProjects: string[]
  onUnpinProject: (path: string) => void

  /** Every setting the Appearance group writes. */
  appearance: AppearanceSettings
  onAppearanceChange: (patch: Partial<AppearanceSettings>) => void
  /** Built-in and user themes. Null until the first read lands. */
  themes: ThemeListing | null
  /** The theme on screen, as the main process resolved it. Null until it lands. */
  themeState: ThemeState | null
  /** Opens the user themes folder, creating it if it was deleted. */
  onOpenThemesFolder: () => void
  /** Writes a complete copy of a theme into that folder and shows it. */
  onDuplicateTheme: (id: string) => void

  updateCheck: boolean
  onUpdateCheckChange: (next: boolean) => void

  /** This build's version, from `app:info`. Null until that read lands. */
  appVersion: string | null
  /**
   * The releases page, from `app:info` rather than from a check's result.
   *
   * The link has to be reachable in exactly the states no check produces - up
   * to date, offline, the setting off - so it cannot come from `update`.
   */
  releasesUrl: string | null
  /** What this PC's host knows about updates. Null until it has been heard. */
  update: UpdateView | null
  /** Why the host could not be heard, or why the last press was refused. */
  updateError: string | null
  updateChecking: boolean
  onCheckForUpdate: () => void
  /** Asks the host to update floti and the desktop. */
  onInstallUpdate: () => void
  onOpenReleases: () => void

  terminal: TerminalSettings
  onTerminalChange: (patch: Partial<TerminalSettings>) => void
  /**
   * The font stack the terminals are actually running, so the preview is the
   * real thing rather than this pane's re-derivation of the prepend rule.
   */
  terminalFontStack: string
  /** The shell a project pane opens on the picked host; null to have that host detect one. */
  terminalShell: string | null
  onTerminalShellChange: (path: string | null) => void
  /** Shells found on the picked host. Empty until the probe lands. */
  shells: DetectedShell[]
  /** This PC's file picker, for a shell installed somewhere detection misses. Absent for a host on another computer. */
  onLocateShell?: (() => void) | undefined
  /**
   * A shell's full path, typed or pasted, for one the file picker refuses (an
   * app execution alias). Resolves with a sentence saying why the path was
   * refused, or null once it is the shell.
   */
  onShellPath: (path: string) => Promise<string | null>

  /**
   * What the transcript archive holds. Null until the first read lands.
   *
   * Passed in rather than derived from the settings, because the interesting
   * half of this group is not the ceiling - it is how much is actually stored
   * against it, which only the main process knows.
   */
  archiveStats: ArchiveStats | null
  transcriptArchiveMaxBytes: number
  onTranscriptArchiveMaxBytesChange: (bytes: number) => void

  /**
   * Workspace templates: how many there are, where they live, and the way in to
   * managing them.
   *
   * A group here as well as a link in the New Workspace dialog, because
   * templates are **app-level**: they belong to this desktop rather than to any
   * one workspace, and having to start creating a workspace in order to rename or
   * delete one would be the same mistake as putting "stop scanning this
   * folder" only in Settings - which is a bug this pane has already been on the
   * wrong end of once.
   */
  templateCount: number
  templatesDir: string
  onManageTemplates: () => void
  /** Opens the templates folder itself, for the editing this app does not do. */
  onRevealTemplates: () => void

  /** Whether long lines wrap in a file. */
  filesWrap: boolean
  onFilesWrapChange: (wrap: boolean) => void

  /**
   * How far the browser pane may reach.
   *
   * The one browser key that is a preference. The two beside it in the
   * database - the recent addresses and the per-project ones - are state, so
   * they sit with `workspaceTabs` and are deliberately not on this pane.
   */
  browserReach: BrowserReach
  onBrowserReachChange: (reach: BrowserReach) => void
  /** What the address bar does with a phrase: an engine, or `off`. A preference, so it is here. */
  browserSearch: BrowserSearch
  onBrowserSearchChange: (search: BrowserSearch) => void
  /**
   * The two browser-tool keys: whether the picked host's sessions get the
   * browser tools (that host's, in Tools), and whether those tools are held to
   * localhost when the pane is not (this desktop's, in Browser).
   */
  browserMcp: boolean
  onBrowserMcpChange: (next: boolean) => void
  browserMcpLocalOnly: boolean
  onBrowserMcpLocalOnlyChange: (next: boolean) => void

  /** Whether the picked host's sessions may ask Floti what the other sessions there are doing. That host's, in Tools. */
  sessionMcp: boolean
  onSessionMcpChange: (next: boolean) => void
  /**
   * Whether the sessions a host starts can start sessions of their own, and
   * the limits that bound them. A profile can turn it off for its own sessions;
   * this is what every other session follows. The host enforces all of it;
   * Tools and Agents show the picked host's.
   */
  sessionAgents: boolean
  onSessionAgentsChange: (next: boolean) => void
  /**
   * Whether the sessions a host starts can use this window: open Floti's
   * views and read and change its settings (the floti-desktop tools). Each
   * host keeps its own; Tools shows the picked host's.
   */
  desktopMcp: boolean
  onDesktopMcpChange: (next: boolean) => void
  /** Whether the sessions a host starts can keep artifacts. Each host keeps its own. */
  artifacts: boolean
  onArtifactsChange: (next: boolean) => void
  /** The host's agents in a sentence, with Open Agents: the Agents group's first row. */
  agentsOverview?: AgentsOverview | undefined
  agentLimits: AgentLimitSettings
  onAgentLimitsChange: (patch: Partial<AgentLimitSettings>) => void
  /** The agent CLI the launchers start on until another is picked (`defaultBackend`), kept on this device. */
  defaultBackend: string
  onDefaultBackendChange: (next: string) => void
  /** The view new sessions open in; no row without it. */
  newSessionView?: SessionView | undefined
  onNewSessionViewChange?: ((next: SessionView) => void) | undefined
  /** What a phone is told of a session nobody chose a level for, kept on the shown host. */
  notifyDefault: NotifyLevel
  onNotifyDefaultChange: (next: NotifyLevel) => void
  notifyFromComputer: boolean
  onNotifyFromComputerChange: (next: boolean) => void
  /** Reopen what a crash took without asking. Also ticked from the offer itself. */
  restoreWithoutAsking: boolean
  onRestoreWithoutAskingChange: (next: boolean) => void
  /** What quitting the desktop does to the sessions it started on the picked computer, kept on this device. */
  quitSessions: QuitSessions
  onQuitSessionsChange: (next: QuitSessions) => void
  /** Asks how many sessions stopping ends, and stops this PC's host on a yes. */
  onStopHost: () => void
  /** The log file this PC's host writes its standard error and panics to, as the host names it; null when there is none to name. */
  hostLogFile: string | null
  /** Each other computer, and where its link stands. */
  hosts: readonly SettingsHost[]
  /** Opens the add-a-host dialog. */
  onAddHost: () => void
  /** Forgets a host on this device. Ends nothing on it. */
  onRemoveHost: (id: string) => void
  /** Checks a host's computer, and installs or updates floti there after a yes. */
  hostInstall: HostInstallActions
  /** Floti was installed or updated on host `id`, at `floti` there. */
  onHostInstalled: (id: string, floti: string, system: HostSystem) => void
  /** Starts updating a host's floti from outside Settings, such as its sidebar row. */
  hostUpdateRequest?: { id: string; nonce: number } | null | undefined
  /** That update has started, and is asked for no more. */
  onHostUpdateStarted?: (() => void) | undefined
  /** A host's Reconnect now: its link tries at once rather than after the wait. */
  onReconnectHost?: ((id: string) => void) | undefined
  /** Whether this PC's host cannot be reached. */
  localAway?: boolean | undefined
  /** This PC's host, while it and this desktop are on different versions. */
  localHost?: { versions: LocalHostVersions; onRestart: () => void } | null | undefined
  /** How the picked computer is reached from anywhere; null or absent while its host does not say. */
  reach?: HostReach | null | undefined
  /** Whether the picked computer shares its sessions' web pages; null or absent while its host does not say. */
  sharing?: HostSharing | null | undefined
  /** The devices attached to each connected computer, and Disconnect. */
  devices: DevicesSettingsProps
}

/**
 * What this PC's host knows about updates, as Settings > Updates draws it.
 *
 * Structural rather than the desktop package's protocol types, for the reason
 * `StatusBarProps.update` gives. The host makes every request; this is what
 * it last told the window.
 */
export interface UpdateView {
  /** The channel's newest release, as the host's last check found it. */
  newest: string | null
  /** Whether `newest` is a strictly newer release than this build. */
  newer: boolean
  /** When the host's last check read the release list, as RFC 3339 text. */
  checkedAt: string | null
  /** Why the host's last check failed. */
  failed: string | null
  /** Whether a check runs on the host now. */
  checking: boolean
  /** Why the host neither checks nor updates: a dev or check run, or a floti not installed on its own. */
  unavailable: 'readOnly' | 'notStandalone' | null
  /** The update the host runs, while it runs: its last line, and whether it waits for the desktop to quit. */
  installing: { line: string; waitingForApp: boolean } | null
  /** Why the last update the host ran failed. */
  installFailed: string | null
}

/**
 * What the Terminal group owns, named once so nothing has to list them twice.
 * The shell for terminals is a host's, in Programs.
 */
export type TerminalSettings = Pick<
  AppSettings,
  | 'terminalFontFamily'
  | 'terminalFontSize'
  | 'terminalTextSmoothing'
  | 'terminalCursorStyle'
  | 'terminalCursorBlink'
  | 'terminalScrollback'
>

/** The limits on a family of agents, named once for the group that edits them. */
export type AgentLimitSettings = Pick<
  AppSettings,
  | 'agentChildrenPerParent'
  | 'agentCommandsPerParent'
  | 'agentSessionsPerHost'
  | 'agentDepth'
  | 'agentStartsPerParent'
>

export type AppearanceSettings = Pick<
  AppSettings,
  'theme' | 'themeDark' | 'themeLight' | 'paneGap' | 'cornerRadius' | 'density' | 'accentColor' | 'messageColor'
>

/** The settings a picked host keeps are not known: it is out of reach, or has not answered. */
export const isUnknown = (data: Pick<SettingsPaneProps, 'host'>): boolean => (data.host ?? THIS_PC).unknown !== null

/** The computer picked. */
export const hostOf = (data: Pick<SettingsPaneProps, 'host'>): SettingsHostView => data.host ?? THIS_PC
