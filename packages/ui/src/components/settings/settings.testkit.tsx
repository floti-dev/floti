import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { vi } from 'vitest'
import { BUILTIN_THEMES, DEFAULT_SETTINGS, type AgentSetup, type HostCheck, type ThemeDefinition, type ThemeState } from '@floti/core/types'
import { SettingsPane } from '../SettingsPane'
import { THIS_PC, type SettingsHostView, type SettingsPaneProps } from './data'

/** Another computer, picked. */
export const BUILDBOX: SettingsHostView = { id: 'h1', name: 'buildbox', remote: true, unknown: null }
export const BUILDBOX_AWAY: SettingsHostView = { ...BUILDBOX, unknown: { kind: 'away' } }

export const THIS_PC_AWAY: SettingsHostView = { ...THIS_PC, unknown: { kind: 'away' } }

/** A program found on its own, at a version Floti was tested with. */
export const agent = (id: string, name: string, patch: Partial<AgentSetup> = {}): AgentSetup => ({
  id,
  name,
  installed: true,
  path: `C:\\bin\\${id}.exe`,
  source: 'discovered',
  version: '1.0.0',
  semver: '1.0.0',
  tested: true,
  testedRange: { min: '1.0.0', max: '2.0.0' },
  configDir: null,
  configDirExists: false,
  auth: 'unknown',
  authSignal: '',
  error: null,
  ...patch
})

export const theme = (id: string): ThemeDefinition => BUILTIN_THEMES.find((each) => each.id === id)!

/** The theme main says is on screen. */
export const showing = ({ id, name, kind, tokens }: ThemeDefinition, preference: ThemeState['preference'] = kind): ThemeState => ({
  preference,
  resolved: kind,
  applied: { id, name, kind, tokens, shadow: '', fallback: false }
})

const READY: HostCheck = {
  kind: 'ready',
  found: { version: '1.2.0', protocol: '1.0' },
  system: { os: 'linux', cpu: 'x64', label: 'Linux x86_64' }
}

/** What Settings is given, every value at its default and every change a spy. */
export function settingsData(overrides: Partial<SettingsPaneProps> = {}): SettingsPaneProps {
  const s = DEFAULT_SETTINGS
  return {
    section: 'appearance',
    onPickHost: vi.fn(),
    onShowSection: vi.fn(),
    onCopy: vi.fn(async () => true),
    agents: [agent('claude-code', 'Claude Code')],
    checking: false,
    onRecheck: vi.fn(),
    onLocateAgent: vi.fn(),
    onClearAgentOverride: vi.fn(),
    onShowWalkthrough: vi.fn(),
    keys: {
      values: { panelKey: 'Ctrl+Space', nextSessionKey: null, previousSessionKey: null, speechKey: null },
      onChange: vi.fn(),
      record: vi.fn(async () => null),
      onGiveUp: vi.fn()
    },
    roots: ['C:\\work\\my repos'],
    projectCount: 3,
    scanning: false,
    onAddRoot: vi.fn(),
    onRemoveRoot: vi.fn(),
    pinnedProjects: [],
    onUnpinProject: vi.fn(),
    appearance: {
      theme: 'dark',
      themeDark: 'nocturne',
      themeLight: 'daylight',
      paneGap: s.paneGap,
      cornerRadius: s.cornerRadius,
      density: s.density,
      accentColor: null,
      messageColor: null
    },
    onAppearanceChange: vi.fn(),
    themes: { dir: 'C:\\floti data\\themes', themes: [...BUILTIN_THEMES], errors: [] },
    themeState: showing(theme('nocturne')),
    onOpenThemesFolder: vi.fn(),
    onDuplicateTheme: vi.fn(),
    updateCheck: true,
    onUpdateCheckChange: vi.fn(),
    appVersion: '1.2.0',
    releasesUrl: 'https://example.com/releases/latest',
    update: null,
    updateError: null,
    updateChecking: false,
    onCheckForUpdate: vi.fn(),
    onInstallUpdate: vi.fn(),
    onOpenReleases: vi.fn(),
    terminal: {
      terminalFontFamily: s.terminalFontFamily,
      terminalFontSize: s.terminalFontSize,
      terminalTextSmoothing: s.terminalTextSmoothing,
      terminalCursorStyle: s.terminalCursorStyle,
      terminalCursorBlink: s.terminalCursorBlink,
      terminalScrollback: s.terminalScrollback
    },
    onTerminalChange: vi.fn(),
    terminalFontStack: 'Cascadia Mono, monospace',
    terminalShell: null,
    onTerminalShellChange: vi.fn(),
    shells: [],
    onLocateShell: vi.fn(),
    onShellPath: vi.fn(async () => null),
    archiveStats: null,
    transcriptArchiveMaxBytes: s.transcriptArchiveMaxBytes,
    onTranscriptArchiveMaxBytesChange: vi.fn(),
    templateCount: 0,
    templatesDir: 'C:\\floti data\\templates',
    onManageTemplates: vi.fn(),
    onRevealTemplates: vi.fn(),
    filesWrap: s.filesWrap,
    onFilesWrapChange: vi.fn(),
    browserReach: s.browserReach,
    onBrowserReachChange: vi.fn(),
    browserSearch: s.browserSearch,
    onBrowserSearchChange: vi.fn(),
    browserMcp: s.browserMcp,
    onBrowserMcpChange: vi.fn(),
    browserMcpLocalOnly: s.browserMcpLocalOnly,
    onBrowserMcpLocalOnlyChange: vi.fn(),
    sessionMcp: s.sessionMcp,
    onSessionMcpChange: vi.fn(),
    sessionAgents: s.sessionAgents,
    onSessionAgentsChange: vi.fn(),
    desktopMcp: s.desktopMcp,
    onDesktopMcpChange: vi.fn(),
    artifacts: s.artifacts,
    onArtifactsChange: vi.fn(),
    agentsOverview: { count: 5, onOpen: vi.fn() },
    agentLimits: {
      agentChildrenPerParent: s.agentChildrenPerParent,
      agentCommandsPerParent: s.agentCommandsPerParent,
      agentSessionsPerHost: s.agentSessionsPerHost,
      agentDepth: s.agentDepth,
      agentStartsPerParent: s.agentStartsPerParent
    },
    onAgentLimitsChange: vi.fn(),
    defaultBackend: s.defaultBackend,
    onDefaultBackendChange: vi.fn(),
    newSessionView: s.newSessionView,
    onNewSessionViewChange: vi.fn(),
    notifyDefault: s.notifyDefault,
    onNotifyDefaultChange: vi.fn(),
    notifyFromComputer: s.notifyFromComputer,
    onNotifyFromComputerChange: vi.fn(),
    restoreWithoutAsking: s.restoreWithoutAsking,
    onRestoreWithoutAskingChange: vi.fn(),
    quitSessions: 'end',
    onQuitSessionsChange: vi.fn(),
    onStopHost: vi.fn(),
    hostLogFile: null,
    hosts: [],
    onAddHost: vi.fn(),
    onRemoveHost: vi.fn(),
    hostInstall: { check: vi.fn(async () => READY), install: vi.fn(), cancel: vi.fn() },
    onHostInstalled: vi.fn(),
    onReconnectHost: vi.fn(),
    localHost: null,
    reach: {
      anywhere: false,
      sshPort: s.reachSshPort,
      relay: s.reachRelay,
      joined: false,
      problem: null,
      onChange: vi.fn(async () => null),
      onNewAddress: vi.fn(async () => null)
    },
    sharing: { on: false, problem: null, onChange: vi.fn(async () => null) },
    devices: { hosts: [], onDisconnect: vi.fn(async () => null), onRemovePhone: vi.fn(async () => null), renderAddPhone: () => null },
    ...overrides
  }
}

/** Draws the page `section` of `overrides`, and draws it again with others. */
export function renderSettings(overrides: Partial<SettingsPaneProps> = {}) {
  const props = settingsData(overrides)
  const view = render(<SettingsPane {...props} />)
  return { props, rerender: (next: Partial<SettingsPaneProps>) => view.rerender(<SettingsPane {...props} {...next} />) }
}

export const group = (title: string): HTMLElement => screen.getByRole('region', { name: title })

/** The value beside a fact's label, as it reads on screen. */
export const fact = (label: string, inside: HTMLElement = document.body): string =>
  within(inside).getByText(label, { selector: 'dt' }).nextElementSibling?.textContent ?? ''

/** The options of a control of several, and which is chosen. */
export function choice(label: string): { all: string[]; chosen: string | undefined; pick: (name: string) => Promise<void> } {
  const radios = within(screen.getByRole('radiogroup', { name: label })).getAllByRole('radio')
  const name = (radio: HTMLElement): string => radio.getAttribute('aria-label') ?? radio.textContent ?? ''
  return {
    all: radios.map(name),
    chosen: radios.filter((radio) => radio.getAttribute('aria-checked') === 'true').map(name)[0],
    pick: (wanted) => userEvent.click(radios.find((radio) => name(radio) === wanted)!)
  }
}

/** Opens a row's … menu and picks from it. */
export async function pickMore(name: string, entry: string): Promise<void> {
  await userEvent.click(screen.getByRole('button', { name: `More for ${name}` }))
  await userEvent.click(screen.getByRole('menuitem', { name: entry }))
}
