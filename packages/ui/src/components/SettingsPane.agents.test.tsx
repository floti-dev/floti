import { cleanup, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState, type JSX } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { DEFAULT_SETTINGS, settingEntry, type AgentSetup } from '@floti/core/types'
import { SettingsPane, type SettingsPaneProps } from './SettingsPane'

/**
 * The settings pane's Agents section (the host's agents and the limits on a
 * family), the Tools section's four choices, and the tick in Sessions that
 * shows children in their parent's tab. The other sections are tested in
 * their own files.
 */

function paneProps(overrides: Partial<SettingsPaneProps> = {}): SettingsPaneProps {
  const s = DEFAULT_SETTINGS
  return {
    section: 'agents',
    agents: null,
    checking: false,
    onRecheck: vi.fn(),
    onLocateAgent: vi.fn(),
    onClearAgentOverride: vi.fn(),
    onShowWalkthrough: vi.fn(),
    roots: [],
    projectCount: 0,
    scanning: false,
    onAddRoot: vi.fn(),
    onRemoveRoot: vi.fn(),
    pinnedProjects: [],
    onUnpinProject: vi.fn(),
    appearance: {
      theme: s.theme,
      themeDark: s.themeDark,
      themeLight: s.themeLight,
      paneGap: s.paneGap,
      cornerRadius: s.cornerRadius,
      density: s.density,
      accentColor: s.accentColor
    },
    onAppearanceChange: vi.fn(),
    themes: null,
    themeState: null,
    onOpenThemesFolder: vi.fn(),
    onDuplicateTheme: vi.fn(),
    updateCheck: false,
    onUpdateCheckChange: vi.fn(),
    appVersion: null,
    releasesUrl: null,
    update: null,
    updateError: null,
    updateChecking: false,
    onInstallUpdate: vi.fn(),
    onCheckForUpdate: vi.fn(),
    onOpenReleases: vi.fn(),
    terminal: {
      terminalFontFamily: s.terminalFontFamily,
      terminalFontSize: s.terminalFontSize,
      terminalTextSmoothing: s.terminalTextSmoothing,
      terminalCursorStyle: s.terminalCursorStyle,
      terminalCursorBlink: s.terminalCursorBlink,
      terminalScrollback: s.terminalScrollback,
      projectShellHeightPct: s.projectShellHeightPct
    },
    onTerminalChange: vi.fn(),
    terminalFontStack: 'monospace',
    terminalShell: s.terminalShell,
    onTerminalShellChange: vi.fn(),
    shells: [],
    onLocateShell: vi.fn(),
    onShellPath: vi.fn(async () => null),
    archiveStats: null,
    transcriptArchiveMaxBytes: s.transcriptArchiveMaxBytes,
    onTranscriptArchiveMaxBytesChange: vi.fn(),
    templateCount: 0,
    templatesDir: 'C:\\templates',
    onManageTemplates: vi.fn(),
    onRevealTemplates: vi.fn(),
    filesWrap: s.filesWrap,
    onFilesWrapChange: vi.fn(),
    browserReach: s.browserReach,
    browserSearch: s.browserSearch,
    onBrowserSearchChange: vi.fn(),
    onBrowserReachChange: vi.fn(),
    browserMcp: s.browserMcp,
    onBrowserMcpChange: vi.fn(),
    browserMcpLocalOnly: s.browserMcpLocalOnly,
    onBrowserMcpLocalOnlyChange: vi.fn(),
    sessionMcp: s.sessionMcp,
    onSessionMcpChange: vi.fn(),
    sessionAgents: s.sessionAgents,
    onSessionAgentsChange: vi.fn(),
    desktopMcp: true,
    onDesktopMcpChange: vi.fn(),
    artifacts: true,
    onArtifactsChange: vi.fn(),
    agentLimits: {
      agentChildrenPerParent: s.agentChildrenPerParent,
      agentCommandsPerParent: s.agentCommandsPerParent,
      agentSessionsPerHost: s.agentSessionsPerHost,
      agentDepth: s.agentDepth,
      agentStartsPerParent: s.agentStartsPerParent
    },
    onAgentLimitsChange: vi.fn(),
    showChildrenInParentTab: s.showChildrenInParentTab,
    showCommandsInParentTab: s.showCommandsInParentTab,
    onShowChildrenInParentTabChange: vi.fn(),
    onShowCommandsInParentTabChange: vi.fn(),
    defaultBackend: 'claude-code',
    onDefaultBackendChange: vi.fn(),
    notifyDefault: 'every',
    onNotifyDefaultChange: vi.fn(),
    notifyFromComputer: false,
    onNotifyFromComputerChange: vi.fn(),
    restoreWithoutAsking: false,
    onRestoreWithoutAskingChange: vi.fn(),
    quitSessions: 'end',
    onQuitSessionsChange: vi.fn(),
    onStopHost: vi.fn(),
    hostLogFile: null,
    hosts: [],
    onAddHost: vi.fn(),
    onRemoveHost: vi.fn(),
    onHostQuitChange: vi.fn(),
    hostInstall: {
      check: vi.fn(async () => ({
        kind: 'ready' as const,
        found: { version: '1.2.0', protocol: '1.0' },
        system: { os: 'linux' as const, cpu: 'x64', label: 'Linux · x86_64' }
      })),
      install: vi.fn(),
      cancel: vi.fn()
    },
    onHostInstalled: vi.fn(),
    devices: { hosts: [], onDisconnect: vi.fn(), onRemovePhone: vi.fn(), renderAddPhone: () => null },
    ...overrides
  }
}

/**
 * The pane as the app holds it: what the user changes is kept and handed back,
 * as well as reported, so a field shows what was kept and not what it was given.
 */
function Kept({ props }: { props: SettingsPaneProps }): JSX.Element {
  const [sessionAgents, setSessionAgents] = useState(props.sessionAgents)
  const [agentLimits, setAgentLimits] = useState(props.agentLimits)
  const [inParentTab, setInParentTab] = useState(props.showChildrenInParentTab)
  return (
    <SettingsPane
      {...props}
      sessionAgents={sessionAgents}
      onSessionAgentsChange={(next) => {
        setSessionAgents(next)
        props.onSessionAgentsChange(next)
      }}
      showChildrenInParentTab={inParentTab}
      onShowChildrenInParentTabChange={(next) => {
        setInParentTab(next)
        props.onShowChildrenInParentTabChange(next)
      }}
      agentLimits={agentLimits}
      onAgentLimitsChange={(patch) => {
        setAgentLimits((current) => ({ ...current, ...patch }))
        props.onAgentLimitsChange(patch)
      }}
    />
  )
}

function renderPane(overrides: Partial<SettingsPaneProps> = {}): SettingsPaneProps {
  const props = paneProps(overrides)
  render(<Kept props={props} />)
  return props
}

const OVERVIEW = { count: 5, hostName: 'This PC', folder: '~/.config/floti/agents', onOpen: vi.fn() }

const group = (): HTMLElement => screen.getByRole('region', { name: 'Roles' })
const tools = (): HTMLElement => screen.getByRole('region', { name: 'Tools' })
const limits = (): HTMLElement => screen.getByRole('region', { name: 'Limits' })
const limit = (name: string): HTMLInputElement =>
  within(limits()).getByRole('textbox', { name }) as HTMLInputElement

describe('SettingsPane - Tools', () => {
  it('shows its five choices, each a tick with its sentence beside it, naming the host', () => {
    renderPane({ section: 'tools' })

    const rows = [...tools().querySelectorAll('label')]
    expect(rows.map((row) => row.querySelector('input[type="checkbox"]')?.getAttribute('aria-label'))).toEqual([
      'Let sessions see each other',
      'Let sessions open views and change settings',
      'Let sessions make artifacts',
      'Let sessions drive the browser',
      'Let sessions start other agents'
    ])
    // The tick leads the row and the text follows it, so it sits to the left of its words.
    for (const row of rows) {
      const tick = row.querySelector('input[type="checkbox"]') as HTMLElement
      const words = row.querySelector('span.block') as HTMLElement
      expect(tick.compareDocumentPosition(words) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
      expect(row.firstElementChild?.contains(tick)).toBe(true)
    }
    // Each label is the settings table's, which the floti-desktop tools read too.
    for (const [row, key] of rows.map((row, at) => [row, (['sessionMcp', 'desktopMcp', 'artifacts', 'browserMcp', 'sessionAgents'] as const)[at]!] as const)) {
      expect(row.textContent?.startsWith(settingEntry(key).label)).toBe(true)
    }
    expect(rows[4]?.textContent).toBe(
      'Let sessions start other agentsSessions on This PC can start other agents, within the limits under Agents. A profile can turn this off for its sessions.'
    )
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Tools')
    expect(screen.getByText('This PC', { selector: '[data-settings-host-line] span' })).toBeTruthy()
    expect(within(tools()).queryAllByRole('textbox')).toHaveLength(0)
  })

  it('says a choice that is off is off on that host, by name', () => {
    renderPane({
      section: 'tools',
      host: { name: 'buildbox', remote: true, unknown: null },
      sessionAgents: false
    })
    expect(tools().textContent).toContain(
      'Sessions on buildbox cannot start other agents, whichever window started them.'
    )
    expect(document.querySelector('[data-settings-host-line="buildbox"]')?.textContent).toBe(
      'On buildbox.'
    )
  })

  it('keeps the choice to let sessions use Floti’s window, on by default', async () => {
    const props = renderPane({ section: 'tools' })
    const tick = within(tools()).getByRole('checkbox', { name: 'Let sessions open views and change settings' }) as HTMLInputElement
    expect(tick.checked).toBe(true)
    await userEvent.click(tick)
    expect(props.onDesktopMcpChange).toHaveBeenCalledWith(false)
    cleanup()

    const off = renderPane({ section: 'tools', desktopMcp: false })
    const offTick = within(tools()).getByRole('checkbox', { name: 'Let sessions open views and change settings' }) as HTMLInputElement
    expect(offTick.checked).toBe(false)
    await userEvent.click(offTick)
    expect(off.onDesktopMcpChange).toHaveBeenCalledWith(true)
  })

  it('keeps the choice to let sessions make artifacts, on by default', async () => {
    const props = renderPane({ section: 'tools' })
    const tick = within(tools()).getByRole('checkbox', { name: 'Let sessions make artifacts' }) as HTMLInputElement
    expect(tick.checked).toBe(true)
    await userEvent.click(tick)
    expect(props.onArtifactsChange).toHaveBeenCalledWith(false)
    cleanup()

    renderPane({ section: 'tools', artifacts: false })
    expect(tools().textContent).toContain('Sessions on This PC cannot publish pages or read the ones it keeps.')
  })

  it('a tick is also switched by pressing its words', async () => {
    const props = renderPane({ section: 'tools' })
    await userEvent.click(within(tools()).getByText('Let sessions start other agents', { selector: 'span.block' }))
    expect(props.onSessionAgentsChange).toHaveBeenCalledWith(false)
  })

  it('S16: keeps the choice to let sessions start agents', async () => {
    const props = renderPane({ section: 'tools' })
    const tick = within(tools()).getByRole('checkbox', { name: 'Let sessions start other agents' }) as HTMLInputElement
    expect(tick.checked).toBe(true)
    await userEvent.click(tick)
    expect(props.onSessionAgentsChange).toHaveBeenCalledWith(false)
    cleanup()

    const off = renderPane({ section: 'tools', sessionAgents: false })
    await userEvent.click(within(tools()).getByRole('checkbox', { name: 'Let sessions start other agents' }))
    expect(off.onSessionAgentsChange).toHaveBeenCalledWith(true)
  })

  it('writes the other sessions and the browser choices from their ticks', async () => {
    const props = renderPane({ section: 'tools' })
    await userEvent.click(within(tools()).getByRole('checkbox', { name: 'Let sessions see each other' }))
    await userEvent.click(within(tools()).getByRole('checkbox', { name: 'Let sessions drive the browser' }))
    expect(props.onSessionMcpChange).toHaveBeenCalledWith(false)
    expect(props.onBrowserMcpChange).toHaveBeenCalledWith(false)
  })
})

describe('SettingsPane - Sessions: children in their parent’s tab', () => {
  it('keeps the choice, on by default and kept for this device, with no host line', async () => {
    const props = renderPane({ section: 'sessions' })
    const sessions = screen.getByRole('region', { name: 'Sessions' })
    const tick = within(sessions).getByRole('switch', { name: 'Show agents in the tab of the session that started them' })
    expect(tick.getAttribute('aria-checked')).toBe('true')
    await userEvent.click(tick)
    expect(props.onShowChildrenInParentTabChange).toHaveBeenCalledWith(false)
    expect(tick.getAttribute('aria-checked')).toBe('false')
    expect(document.querySelector('[data-settings-host-line]')).toBeNull()
    cleanup()

    const off = renderPane({ section: 'sessions', showChildrenInParentTab: false })
    const offTick = within(screen.getByRole('region', { name: 'Sessions' })).getByRole('switch', {
      name: 'Show agents in the tab of the session that started them'
    })
    expect(offTick.getAttribute('aria-checked')).toBe('false')
    await userEvent.click(offTick)
    expect(off.onShowChildrenInParentTabChange).toHaveBeenCalledWith(true)
  })

  it('has the commands’ own switch, off by default, and disabled while the first is off', async () => {
    const name = 'Show commands beside their session'
    const props = renderPane({ section: 'sessions' })
    const tick = screen.getByRole('switch', { name })
    expect(tick.getAttribute('aria-checked')).toBe('false')
    await userEvent.click(tick)
    expect(props.onShowCommandsInParentTabChange).toHaveBeenCalledWith(true)
    cleanup()

    const off = renderPane({ section: 'sessions', showChildrenInParentTab: false })
    const offTick = screen.getByRole<HTMLButtonElement>('switch', { name })
    expect(offTick.disabled).toBe(true)
    await userEvent.click(offTick)
    expect(off.onShowCommandsInParentTabChange).not.toHaveBeenCalled()
  })
})

describe('SettingsPane - Sessions: Default program', () => {
  const setup = (id: string, name: string, installed: boolean): AgentSetup => ({
    id,
    name,
    installed,
    path: installed ? `C:\\bin\\${id}.exe` : null,
    source: installed ? 'discovered' : null,
    version: installed ? '1.0.0' : null,
    semver: installed ? '1.0.0' : null,
    tested: installed,
    testedRange: { min: '', max: '' },
    configDir: null,
    configDirExists: false,
    auth: 'unknown',
    authSignal: '',
    error: null
  })

  it('lists the agent CLIs installed on the host, set to Claude Code out of the box, and keeps a change', async () => {
    const props = renderPane({
      section: 'sessions',
      agents: [setup('claude-code', 'Claude Code', true), setup('codex', 'Codex', true), setup('gemini', 'Gemini', false)]
    })
    const picker = within(screen.getByRole('region', { name: 'Sessions' })).getByRole('combobox', {
      name: 'Default program'
    }) as HTMLSelectElement
    expect(picker.value).toBe('claude-code')
    expect(Array.from(picker.options).map((option) => option.textContent)).toEqual(['Claude Code', 'Codex'])
    await userEvent.selectOptions(picker, 'Codex')
    expect(props.onDefaultBackendChange).toHaveBeenCalledWith('codex')
  })

  it('chooses the view new sessions open in', async () => {
    const onNewSessionViewChange = vi.fn()
    renderPane({ section: 'sessions', newSessionView: 'terminal', onNewSessionViewChange })
    const views = screen.getByRole('radiogroup', { name: 'New sessions open in' })
    expect(within(views).getByRole('radio', { checked: true }).textContent).toBe('Terminal')
    await userEvent.click(within(views).getByRole('radio', { name: 'Chat' }))
    expect(onNewSessionViewChange).toHaveBeenCalledWith('chat')
  })

  it('chooses what a phone is told of a session, and keeps a change', async () => {
    const props = renderPane({ section: 'sessions' })
    const picker = within(screen.getByRole('region', { name: 'Sessions' })).getByRole('combobox', {
      name: 'Phone notifications'
    }) as HTMLSelectElement
    expect(picker.value).toBe('every')
    expect(Array.from(picker.options).map((option) => option.textContent)).toEqual([
      'Every response',
      'Only when it needs me',
      'Off'
    ])
    await userEvent.selectOptions(picker, 'Only when it needs me')
    expect(props.onNotifyDefaultChange).toHaveBeenCalledWith('needsMe')
    await userEvent.click(
      screen.getByRole('switch', { name: 'Notify my phone while I use a computer' })
    )
    expect(props.onNotifyFromComputerChange).toHaveBeenCalledWith(true)
  })

  it('says so when the one chosen is not installed on the host, and names it alone before the agents are read', () => {
    renderPane({
      section: 'sessions',
      defaultBackend: 'codex',
      agents: [setup('claude-code', 'Claude Code', true), setup('codex', 'Codex', false)]
    })
    const options = (name: string): string[] =>
      Array.from(
        (within(screen.getByRole('region', { name: 'Sessions' })).getByRole('combobox', { name }) as HTMLSelectElement)
          .options
      ).map((option) => option.textContent ?? '')
    expect(options('Default program')).toEqual(['Claude Code', 'Codex (not installed)'])
    cleanup()

    renderPane({ section: 'sessions', defaultBackend: 'codex', agents: null })
    // Unread, the host has not named Codex: Floti's own name for it stands in.
    expect(options('Default program')).toEqual(['Codex'])
  })
})

describe('SettingsPane - Agents', () => {
  it('opens with a row naming how many agents the host has, with Open Roles', async () => {
    const onOpen = vi.fn()
    renderPane({ agentsOverview: { ...OVERVIEW, onOpen } })
    expect(within(group()).getByText('5 roles on This PC')).toBeTruthy()
    expect(within(group()).getByText(/Files in ~\/\.config\/floti\/agents\./)).toBeTruthy()
    await userEvent.click(within(group()).getByRole('button', { name: 'Open Roles' }))
    expect(onOpen).toHaveBeenCalledOnce()
  })

  it('says the host Settings shows enforces the limits', () => {
    renderPane({ host: { name: 'buildbox', remote: true, unknown: null } })
    expect(limits().textContent).toContain('Sessions you start yourself do not count.')
  })

  it('S16: shows each limit with its default', () => {
    renderPane()

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Agents')
    expect(limit('Concurrent agents per session').value).toBe('4')
    expect(limit('Concurrent commands per session').value).toBe('4')
    expect(limit('Concurrent agents on this host').value).toBe('8')
    expect(limit('Levels of agents').value).toBe('2')
    expect(limit('Total agent starts per session').value).toBe('16')
  })

  it('S16: shows what the settings hold when they are not the defaults', () => {
    renderPane({
      agentLimits: {
        agentChildrenPerParent: 6,
        agentCommandsPerParent: 9,
        agentSessionsPerHost: 12,
        agentDepth: 3,
        agentStartsPerParent: 40
      }
    })
    expect(limit('Concurrent agents per session').value).toBe('6')
    expect(limit('Concurrent commands per session').value).toBe('9')
    expect(limit('Concurrent agents on this host').value).toBe('12')
    expect(limit('Levels of agents').value).toBe('3')
    expect(limit('Total agent starts per session').value).toBe('40')
  })

  it('S16: keeps a value the user enters, for each limit, on Enter', async () => {
    const props = renderPane()
    const enter = async (name: string, value: string): Promise<void> => {
      const field = limit(name)
      await userEvent.clear(field)
      await userEvent.type(field, `${value}{Enter}`)
    }
    await enter('Concurrent agents per session', '6')
    await enter('Concurrent commands per session', '3')
    await enter('Concurrent agents on this host', '20')
    await enter('Levels of agents', '3')
    await enter('Total agent starts per session', '50')

    expect(vi.mocked(props.onAgentLimitsChange).mock.calls).toEqual([
      [{ agentChildrenPerParent: 6 }],
      [{ agentCommandsPerParent: 3 }],
      [{ agentSessionsPerHost: 20 }],
      [{ agentDepth: 3 }],
      [{ agentStartsPerParent: 50 }]
    ])
  })

  it('S16: keeps a value on leaving the field, and writes nothing for a value that did not change', async () => {
    const props = renderPane()
    const field = limit('Levels of agents')
    await userEvent.clear(field)
    await userEvent.type(field, '4')
    await userEvent.tab()
    expect(props.onAgentLimitsChange).toHaveBeenCalledWith({ agentDepth: 4 })

    const same = limit('Concurrent agents per session')
    await userEvent.click(same)
    await userEvent.tab()
    expect(props.onAgentLimitsChange).toHaveBeenCalledTimes(1)
  })

  it('S16: brings a number outside the range the host accepts to its nearest end, and drops a word', async () => {
    const props = renderPane()
    const enter = async (name: string, value: string): Promise<void> => {
      const field = limit(name)
      await userEvent.clear(field)
      await userEvent.type(field, `${value}{Enter}`)
    }
    await enter('Concurrent agents per session', '0')
    await enter('Concurrent commands per session', '500')
    await enter('Levels of agents', '99')
    await enter('Total agent starts per session', '5000')
    expect(vi.mocked(props.onAgentLimitsChange).mock.calls).toEqual([
      [{ agentChildrenPerParent: 1 }],
      [{ agentCommandsPerParent: 32 }],
      [{ agentDepth: 8 }],
      [{ agentStartsPerParent: 1000 }]
    ])
    expect(limit('Concurrent agents per session').value).toBe('1')
    expect(limit('Levels of agents').value).toBe('8')

    await enter('Concurrent agents on this host', 'many')
    expect(limit('Concurrent agents on this host').value).toBe('8')
    expect(props.onAgentLimitsChange).toHaveBeenCalledTimes(4)
  })

  it('shows the generic limits only, with no row for heavy agents', () => {
    renderPane()
    expect(
      within(limits())
        .getAllByRole('textbox')
        .map((field) => field.getAttribute('aria-label'))
    ).toEqual([
      'Concurrent agents per session',
      'Concurrent commands per session',
      'Concurrent agents on this host',
      'Levels of agents',
      'Total agent starts per session'
    ])
    expect(limits().textContent).not.toMatch(/heavy/i)
    expect(limits().querySelector('[data-settings-agent-heavy-per-host]')).toBeNull()
  })

  it('S20: shows Concurrent commands per session at 4, says it is counted apart from the agent limits, and keeps a new number', async () => {
    const props = renderPane()
    expect(limit('Concurrent commands per session').value).toBe('4')
    expect(within(limits()).getByText(/Commands run with floti agent run/)).toBeTruthy()

    const field = limit('Concurrent commands per session')
    await userEvent.clear(field)
    await userEvent.type(field, '2{Enter}')
    expect(props.onAgentLimitsChange).toHaveBeenCalledWith({ agentCommandsPerParent: 2 })
    expect(limit('Concurrent commands per session').value).toBe('2')
    // Only the number the person changed is written.
    expect(props.onAgentLimitsChange).toHaveBeenCalledTimes(1)
  })

  it('does not show the sessions group’s rows or the Tools choices', () => {
    renderPane({ agentsOverview: OVERVIEW })
    expect(screen.queryByRole('button', { name: 'Stop host' })).toBeNull()
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0)
  })
})
