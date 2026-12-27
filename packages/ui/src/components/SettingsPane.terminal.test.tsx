import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { DEFAULT_SETTINGS, type DetectedShell } from '@floti/core/types'
import { SettingsPane, type SettingsPaneProps, type TerminalSettings } from './SettingsPane'

/**
 * The Settings pane's Terminal group, and the shell for project panes in
 * Programs, rendered from props. Other groups have files of their own.
 */

const PWSH = 'C:\\Program Files\\PowerShell\\7\\pwsh.exe'
const BASH = 'C:\\Program Files\\Git\\bin\\bash.exe'
const SHELLS: DetectedShell[] = [
  { path: PWSH, name: 'pwsh.exe', label: 'PowerShell 7', args: ['-NoLogo'] },
  { path: BASH, name: 'bash.exe', label: 'Bash', args: [] }
]

const TERMINAL: TerminalSettings = {
  terminalFontFamily: DEFAULT_SETTINGS.terminalFontFamily,
  terminalFontSize: DEFAULT_SETTINGS.terminalFontSize,
  terminalTextSmoothing: DEFAULT_SETTINGS.terminalTextSmoothing,
  terminalCursorStyle: DEFAULT_SETTINGS.terminalCursorStyle,
  terminalCursorBlink: DEFAULT_SETTINGS.terminalCursorBlink,
  terminalScrollback: DEFAULT_SETTINGS.terminalScrollback,
  projectShellHeightPct: DEFAULT_SETTINGS.projectShellHeightPct
}

function paneProps(overrides: Partial<SettingsPaneProps> = {}): SettingsPaneProps {
  return {
    section: 'terminal',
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
      theme: DEFAULT_SETTINGS.theme,
      themeDark: DEFAULT_SETTINGS.themeDark,
      themeLight: DEFAULT_SETTINGS.themeLight,
      paneGap: DEFAULT_SETTINGS.paneGap,
      cornerRadius: DEFAULT_SETTINGS.cornerRadius,
      density: DEFAULT_SETTINGS.density,
      accentColor: DEFAULT_SETTINGS.accentColor,
      messageColor: DEFAULT_SETTINGS.messageColor
    },
    onAppearanceChange: vi.fn(),
    themes: null,
    themeState: null,
    onOpenThemesFolder: vi.fn(),
    onDuplicateTheme: vi.fn(),
    updateCheck: false,
    onUpdateCheckChange: vi.fn(),
    appVersion: '1.2.0',
    releasesUrl: null,
    update: null,
    updateError: null,
    updateChecking: false,
    onInstallUpdate: vi.fn(),
    onCheckForUpdate: vi.fn(),
    onOpenReleases: vi.fn(),
    terminal: TERMINAL,
    onTerminalChange: vi.fn(),
    terminalFontStack: '"Cascadia Mono", "SF Mono", Menlo, Consolas, ui-monospace, monospace',
    terminalShell: DEFAULT_SETTINGS.terminalShell,
    onTerminalShellChange: vi.fn(),
    shells: SHELLS,
    onLocateShell: vi.fn(),
    onShellPath: vi.fn(async () => null),
    archiveStats: null,
    transcriptArchiveMaxBytes: DEFAULT_SETTINGS.transcriptArchiveMaxBytes,
    onTranscriptArchiveMaxBytesChange: vi.fn(),
    templateCount: 0,
    templatesDir: 'C:\\Users\\someone\\.config\\floti\\templates',
    onManageTemplates: vi.fn(),
    onRevealTemplates: vi.fn(),
    filesWrap: DEFAULT_SETTINGS.filesWrap,
    onFilesWrapChange: vi.fn(),
    panelKey: { value: 'Ctrl+Space', onChange: vi.fn(), record: vi.fn(() => Promise.resolve(null)), onGiveUp: vi.fn() },
    browserReach: DEFAULT_SETTINGS.browserReach,
    browserSearch: DEFAULT_SETTINGS.browserSearch,
    onBrowserSearchChange: vi.fn(),
    onBrowserReachChange: vi.fn(),
    browserMcp: DEFAULT_SETTINGS.browserMcp,
    onBrowserMcpChange: vi.fn(),
    browserMcpLocalOnly: DEFAULT_SETTINGS.browserMcpLocalOnly,
    onBrowserMcpLocalOnlyChange: vi.fn(),
    sessionMcp: true,
    onSessionMcpChange: vi.fn(),
    sessionAgents: true,
    onSessionAgentsChange: vi.fn(),
    desktopMcp: true,
    onDesktopMcpChange: vi.fn(),
    artifacts: true,
    onArtifactsChange: vi.fn(),
    agentLimits: {
      agentChildrenPerParent: 4,
      agentCommandsPerParent: 4,
      agentSessionsPerHost: 8,
      agentDepth: 2,
      agentStartsPerParent: 16
    },
    onAgentLimitsChange: vi.fn(),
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
    hostInstall: { check: vi.fn(async () => ({ kind: 'ready' as const, found: { version: '1.2.0', protocol: '1.0' }, system: { os: 'linux' as const, cpu: 'x64', label: 'Linux · x86_64' } })), install: vi.fn(), cancel: vi.fn() },
    onHostInstalled: vi.fn(),
    devices: { hosts: [], onDisconnect: vi.fn(), onRemovePhone: vi.fn(), renderAddPhone: () => null },
    ...overrides
  }
}

function renderPane(overrides: Partial<SettingsPaneProps> = {}): SettingsPaneProps {
  const props = paneProps(overrides)
  render(<SettingsPane {...props} />)
  return props
}

/** A group is a card titled by its heading. */
function group(title: string): HTMLElement {
  return screen.getByRole('region', { name: title })
}

/**
 * A machine with "Fira Code" installed and nothing else past the fallbacks: a
 * family that resolves changes the width a probe string measures at, and one
 * that does not leaves the fallback's width alone.
 */
const INSTALLED: Record<string, number> = { 'Fira Code': 640 }
const FALLBACK: Record<string, number> = { monospace: 600, serif: 520, 'sans-serif': 540 }

function fakeCanvas(): void {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(function () {
    const context = {
      font: '',
      measureText(): TextMetrics {
        const family = /"([^"]+)"/.exec(context.font)?.[1]
        const fallback = context.font.split(',').at(-1)?.trim().split(' ').at(-1) ?? ''
        const width = (family !== undefined ? INSTALLED[family] : undefined) ?? FALLBACK[fallback] ?? 0
        return { width } as TextMetrics
      }
    }
    return context as unknown as CanvasRenderingContext2D
  } as unknown as HTMLCanvasElement['getContext'])
}

beforeEach(() => {
  fakeCanvas()
})

afterEach(() => {
  vi.restoreAllMocks()
})

describe('the Terminal group', () => {
  it('commits a font family on Enter, a blank one as null, and drops an edit on Escape', async () => {
    const user = userEvent.setup()
    const props = renderPane()
    const field = within(group('Terminal')).getByRole('textbox', { name: 'Terminal font family' })

    await user.type(field, '  Fira Code {Enter}')
    expect(props.onTerminalChange).toHaveBeenLastCalledWith({ terminalFontFamily: 'Fira Code' })
    expect(props.onTerminalChange).toHaveBeenCalledTimes(1)

    await user.type(field, 'Iosevka{Escape}')
    expect(field).toHaveProperty('value', '')
    expect(props.onTerminalChange).toHaveBeenCalledTimes(1)
  })

  it('clears a chosen family back to the built-in stack, and has nothing to clear without one', async () => {
    const user = userEvent.setup()
    const props = paneProps({ terminal: { ...TERMINAL, terminalFontFamily: 'Fira Code' } })
    const view = render(<SettingsPane {...props} />)
    const terminal = within(group('Terminal'))
    expect(terminal.getByRole('textbox', { name: 'Terminal font family' })).toHaveProperty('value', 'Fira Code')

    await user.click(terminal.getByRole('button', { name: 'Clear' }))
    expect(props.onTerminalChange).toHaveBeenCalledWith({ terminalFontFamily: null })

    view.rerender(<SettingsPane {...props} terminal={TERMINAL} />)
    expect(within(group('Terminal')).getByRole('button', { name: 'Clear' })).toHaveProperty('disabled', true)
    expect(within(group('Terminal')).getByRole('textbox', { name: 'Terminal font family' })).toHaveProperty(
      'value',
      ''
    )
  })

  it('names a family this machine does not have, and says nothing of one it does', () => {
    const { rerender } = render(
      <SettingsPane {...paneProps({ terminal: { ...TERMINAL, terminalFontFamily: 'Nonesuch Mono' } })} />
    )
    expect(
      within(group('Terminal')).getByText(/^Nonesuch Mono is not installed on this PC/)
    ).toBeDefined()

    rerender(<SettingsPane {...paneProps({ terminal: { ...TERMINAL, terminalFontFamily: 'Fira Code' } })} />)
    expect(within(group('Terminal')).queryByText(/is not installed/)).toBeNull()
  })

  it('writes size, cursor, blink and scrollback from their controls', async () => {
    const user = userEvent.setup()
    const props = renderPane()
    const terminal = within(group('Terminal'))

    await user.click(terminal.getByRole('button', { name: 'Increase terminal font size' }))
    await user.click(terminal.getByRole('radio', { name: 'Bar' }))
    await user.click(terminal.getByRole('switch', { name: 'Blink the terminal cursor' }))
    const scrollback = terminal.getByRole('textbox', { name: 'Scrollback lines' })
    await user.clear(scrollback)
    await user.type(scrollback, '100{Enter}')

    expect(vi.mocked(props.onTerminalChange).mock.calls).toEqual([
      [{ terminalFontSize: 15 }],
      [{ terminalCursorStyle: 'bar' }],
      [{ terminalCursorBlink: false }],
      // Below the floor, so it lands on the floor.
      [{ terminalScrollback: 500 }]
    ])
  })

  it('shows which text smoothing is on, and writes the other', async () => {
    const user = userEvent.setup()
    const props = renderPane()
    const choice = within(within(group('Terminal')).getByRole('radiogroup', { name: 'Text smoothing' }))
    expect(choice.getByRole('radio', { name: 'Color' }).getAttribute('aria-checked')).toBe('true')

    await user.click(choice.getByRole('radio', { name: 'Gray' }))

    expect(vi.mocked(props.onTerminalChange).mock.calls).toEqual([[{ terminalTextSmoothing: 'gray' }]])
  })

  it('offers no text smoothing on a Mac, whose text is always gray', () => {
    vi.spyOn(window.navigator, 'platform', 'get').mockReturnValue('MacIntel')
    renderPane()
    expect(within(group('Terminal')).queryByRole('radiogroup', { name: 'Text smoothing' })).toBeNull()
  })
})

describe('Programs: the shell for project panes', () => {
  it('picks the default shell for project panes, or leaves it to detection', async () => {
    const user = userEvent.setup()
    const props = renderPane({ section: 'programs' })
    const picker = within(group('Project shell')).getByRole('combobox', { name: 'Project shell' })
    expect(within(picker).getAllByRole('option').map((option) => option.textContent)).toEqual([
      'Detect automatically',
      'pwsh.exe - PowerShell 7',
      'bash.exe - Bash'
    ])

    await user.selectOptions(picker, 'bash.exe - Bash')
    await user.selectOptions(picker, 'Detect automatically')

    expect(vi.mocked(props.onTerminalShellChange).mock.calls).toEqual([[BASH], [null]])
    expect(props.onTerminalChange).not.toHaveBeenCalled()
  })

  it('keeps a shell chosen by hand in the picker, selected', () => {
    const chosen = 'D:\\Tools\\nu.exe'
    renderPane({ section: 'programs', terminalShell: chosen })

    const picker = within(group('Project shell')).getByRole('combobox', { name: 'Project shell' })
    expect(within(picker).getByRole('option', { name: 'nu.exe - Set by you' })).toHaveProperty('selected', true)
  })

  it('hands over a typed shell path, trimmed, and clears the field once it is kept', async () => {
    const user = userEvent.setup()
    const alias = 'C:\\Users\\someone\\AppData\\Local\\Microsoft\\WindowsApps\\pwsh.exe'
    const props = renderPane({ section: 'programs' })
    const terminal = within(group('Project shell'))
    const field = terminal.getByRole('textbox', { name: 'Shell path' })
    expect(terminal.getByRole('button', { name: 'Use' })).toHaveProperty('disabled', true)

    await user.type(field, `  ${alias} {Enter}`)

    expect(vi.mocked(props.onShellPath).mock.calls).toEqual([[alias]])
    await vi.waitFor(() => expect(field).toHaveProperty('value', ''))
    expect(terminal.queryByRole('alert')).toBeNull()
    expect(field.getAttribute('aria-invalid')).toBe('false')
  })

  it('says why a typed path was refused under the field, keeps the text, and lets it be fixed', async () => {
    const user = userEvent.setup()
    const missing = 'D:\\gone\\nu.exe'
    const onShellPath = vi.fn(async (path: string) => (path === missing ? `Nothing is at ${missing}.` : null))
    renderPane({ section: 'programs', onShellPath })
    const terminal = within(group('Project shell'))
    const field = terminal.getByRole('textbox', { name: 'Shell path' })

    await user.type(field, missing)
    await user.click(terminal.getByRole('button', { name: 'Use' }))

    expect((await terminal.findByRole('alert')).textContent).toBe(`Nothing is at ${missing}.`)
    expect(field).toHaveProperty('value', missing)
    expect(field.getAttribute('aria-invalid')).toBe('true')

    await user.clear(field)
    expect(terminal.queryByRole('alert')).toBeNull()
    await user.type(field, 'D:\\tools\\nu.exe{Enter}')
    expect(onShellPath).toHaveBeenLastCalledWith('D:\\tools\\nu.exe')
    await vi.waitFor(() => expect(field).toHaveProperty('value', ''))
  })
})

describe('the Terminal group without the shell', () => {
  it('has no shell row: the shell for project panes is a host’s, in Programs', () => {
    renderPane()
    expect(within(group('Terminal')).queryByRole('combobox', { name: 'Project shell' })).toBeNull()
  })
})
