import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { DetectedShell } from '@floti/core/types'
import { agent, BUILDBOX, BUILDBOX_AWAY, choice, fact, group, renderSettings } from './settings.testkit'

const CLAUDE = agent('claude-code', 'Claude Code', { version: '2.1.999 (Claude Code)', configDir: 'C:\\Users\\someone\\.claude' })
const CODEX_GONE = agent('codex', 'Codex', { installed: false, path: null, source: null, version: null, error: 'Codex was not found on PATH.' })
const row = (id: string): HTMLElement => document.querySelector<HTMLElement>(`[data-settings-agent="${id}"]`)!

describe('Settings > Programs: Program locations', () => {
  it('shows how each program was found, in the computer’s order, and the details of the first', async () => {
    const { props } = renderSettings({ section: 'programs', agents: [CLAUDE, CODEX_GONE] })
    expect([...document.querySelectorAll('[data-settings-agent]')].map((each) => each.getAttribute('data-settings-agent'))).toEqual(['claude-code', 'codex'])
    expect(row('claude-code').textContent).toContain('Found automatically')
    expect(row('codex').textContent).toContain('Not found')
    const details = group('Claude Code details')
    expect(fact('Version', details)).toBe('2.1.999 (Claude Code)')
    expect(fact('Program', details)).toBe('C:\\bin\\claude-code.exe')
    expect(fact('Config folder', details)).toBe('C:\\Users\\someone\\.claude')
    // Nothing to put back while it is found on its own.
    expect(within(row('claude-code')).queryByRole('button', { name: 'Find Claude Code automatically' })).toBeNull()

    await userEvent.click(screen.getByRole('button', { name: 'Change Claude Code' }))
    expect(props.onLocateAgent).toHaveBeenCalledWith('claude-code')
    await userEvent.click(screen.getByRole('button', { name: 'Locate Codex' }))
    expect(props.onLocateAgent).toHaveBeenLastCalledWith('codex')
    await userEvent.click(screen.getByRole('button', { name: 'Check again' }))
    expect(props.onRecheck).toHaveBeenCalledTimes(1)
    await userEvent.click(within(details).getByRole('button', { name: 'Copy path' }))
    expect(props.onCopy).toHaveBeenCalledWith('C:\\bin\\claude-code.exe')
  })

  it('shows the details of the one picked, with why it was not found', async () => {
    renderSettings({ section: 'programs', agents: [CLAUDE, CODEX_GONE] })
    await userEvent.click(within(row('codex')).getByRole('button', { name: /^Codex/ }))
    expect(group('Codex details').textContent).toContain('Codex was not found on PATH.')
    expect(fact('Program', group('Codex details'))).toBe('Unavailable')
  })

  it('names a location the user chose, and finds the program on its own again', async () => {
    const { props } = renderSettings({ section: 'programs', agents: [{ ...CLAUDE, source: 'setting', path: 'D:\\picked\\claude.cmd' }] })
    expect(row('claude-code').querySelector('[data-settings-agent-state]')?.textContent).toBe('Custom')
    expect(fact('Location', group('Claude Code details'))).toBe('Custom location')
    await userEvent.click(screen.getByRole('button', { name: 'Find Claude Code automatically' }))
    expect(props.onClearAgentOverride).toHaveBeenCalledWith('claude-code')
  })

  it('warns of a version outside the tested range, and never for a program whose backend declares none', async () => {
    const none = agent('other-agent', 'Other agent', { tested: false, testedRange: { min: '', max: '' } })
    renderSettings({ section: 'programs', agents: [{ ...CLAUDE, tested: false }, none] })
    expect(document.querySelector('[data-settings-version-warning]')?.textContent).toContain('Tested versions 1.0.0–2.0.0')
    await userEvent.click(within(row('other-agent')).getByRole('button', { name: /^Other agent/ }))
    expect(document.querySelector('[data-settings-version-warning]')).toBeNull()
  })

  it('opens Pi’s settings from its row where it was found, also when it gave no version', async () => {
    const pi = agent('pi', 'Pi')
    const { props, rerender } = renderSettings({ section: 'programs', agents: [CLAUDE, pi] })
    await userEvent.click(screen.getByRole('button', { name: 'Pi settings' }))
    expect(props.onShowSection).toHaveBeenCalledWith('pi')
    rerender({ agents: [CLAUDE, { ...pi, installed: false, version: null }] })
    expect(screen.getByRole('button', { name: 'Pi settings' })).toBeTruthy()
    rerender({ agents: [CLAUDE, { ...pi, installed: false, path: null, version: null }] })
    expect(screen.queryByRole('button', { name: 'Pi settings' })).toBeNull()
  })

  it('tells none there from not looked, not answered and out of reach', () => {
    const { rerender } = renderSettings({ section: 'programs', agents: [] })
    const said = (): string => document.querySelector('[data-settings-programs-none]')?.textContent ?? ''
    expect(said()).toBe('No programs on This PC.')
    rerender({ agents: null })
    expect(said()).toBe('Checking…')
    rerender({ agents: null, statusError: 'host unreachable' })
    expect(said()).toBe('Unknown. Couldn’t check programs on This PC. host unreachable')
    rerender({ host: BUILDBOX_AWAY, agents: [CLAUDE] })
    expect(said()).toBe('Unknown')
  })

  it('keeps the last answer and says beside it that a later check failed', () => {
    renderSettings({ section: 'programs', agents: [CLAUDE], statusError: 'host unreachable' })
    expect(row('claude-code').textContent).toContain('Found automatically')
    expect(screen.getByRole('alert').textContent).toBe('Couldn’t check programs. host unreachable')
  })

  it('says a program that was found but gave no version was found', () => {
    renderSettings({ section: 'programs', agents: [{ ...CLAUDE, installed: false, version: null, tested: false }] })
    expect(row('claude-code').textContent).toContain('Version unavailable')
    expect(row('claude-code').textContent).not.toContain('Not found')
  })

  it('says why a program that is there cannot be run, in place of its tested versions', () => {
    const error = 'OpenCode 1.14.20 is too old for Floti, which needs 2.7.0 or later. To upgrade, run: npm install'
    renderSettings({ section: 'programs', agents: [{ ...CLAUDE, tested: false, error }] })
    expect(document.querySelector('[data-settings-version-refused]')?.textContent).toBe(error)
    expect(document.querySelector('[data-settings-version-warning]')).toBeNull()
  })

  it('offers no file picker for another computer, whose files it cannot browse', () => {
    renderSettings({ section: 'programs', host: BUILDBOX, agents: [CODEX_GONE], onLocateAgent: undefined })
    expect(screen.queryByRole('button', { name: 'Locate Codex' })).toBeNull()
    expect(group('Codex details').textContent).toContain('Choose a file on buildbox itself.')
  })
})

describe('Settings > Programs: Terminal shell', () => {
  const BASH = 'C:\\Program Files\\Git\\bin\\bash.exe'
  const SHELLS: DetectedShell[] = [
    { path: 'C:\\pwsh.exe', name: 'pwsh.exe', label: 'PowerShell 7', args: [] },
    { path: BASH, name: 'bash.exe', label: 'Bash', args: [] }
  ]
  const field = (): HTMLElement => screen.getByRole('textbox', { name: 'Shell path' })

  it('picks a shell found there, or leaves it to be found', async () => {
    const { props, rerender } = renderSettings({ section: 'programs', shells: SHELLS })
    expect(choice('Terminal shell')).toMatchObject({ all: ['Automatic', 'PowerShell 7', 'Bash', 'Other…'], chosen: 'Automatic' })
    await choice('Terminal shell').pick('Bash')
    expect(props.onTerminalShellChange).toHaveBeenLastCalledWith(BASH)
    rerender({ terminalShell: BASH })
    await choice('Terminal shell').pick('Automatic')
    expect(props.onTerminalShellChange).toHaveBeenLastCalledWith(null)
  })

  it('keeps one chosen by hand among them, in a list where they do not fit side by side', () => {
    renderSettings({ section: 'programs', shells: SHELLS, terminalShell: 'D:\\Tools\\nu.exe' })
    const list = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Terminal shell' })
    expect([...list.options].map((option) => option.textContent)).toEqual(['Automatic', 'PowerShell 7', 'Bash', 'nu.exe'])
    expect(list.selectedOptions[0]?.textContent).toBe('nu.exe')
  })

  it('takes another by its path, saying why one was refused and keeping what was typed', async () => {
    const onShellPath = vi.fn(async (path: string) => (path.startsWith('D:\\gone') ? `Nothing is at ${path}.` : null))
    renderSettings({ section: 'programs', shells: SHELLS, onShellPath })
    await choice('Terminal shell').pick('Other…')
    expect(screen.getByRole('button', { name: 'Use' })).toHaveProperty('disabled', true)
    await userEvent.type(field(), 'D:\\gone\\nu.exe{Enter}')
    expect((await screen.findByRole('alert')).textContent).toBe('Nothing is at D:\\gone\\nu.exe.')
    expect(field()).toHaveProperty('value', 'D:\\gone\\nu.exe')
    await userEvent.clear(field())
    await userEvent.type(field(), '  D:\\tools\\nu.exe {Enter}')
    expect(onShellPath).toHaveBeenLastCalledWith('D:\\tools\\nu.exe')
    // Kept, the field is put away.
    await waitFor(() => expect(screen.queryByRole('textbox', { name: 'Shell path' })).toBeNull())
  })

  it('drops a path typed for one computer when another is picked', async () => {
    const onShellPath = vi.fn(async () => null)
    const { rerender } = renderSettings({ section: 'programs', host: BUILDBOX, onShellPath })
    await choice('Terminal shell').pick('Other…')
    await userEvent.type(field(), '/opt/nu')
    rerender({ host: { ...BUILDBOX, id: 'h2', name: 'mac-air' } })
    expect(screen.queryByRole('textbox', { name: 'Shell path' })).toBeNull()
    await choice('Terminal shell').pick('Other…')
    expect(field()).toHaveProperty('value', '')
    expect(onShellPath).not.toHaveBeenCalled()
  })

  it('browses for one on this PC only', async () => {
    const { props, rerender } = renderSettings({ section: 'programs' })
    await choice('Terminal shell').pick('Other…')
    await userEvent.click(screen.getByRole('button', { name: 'Browse' }))
    expect(props.onLocateShell).toHaveBeenCalledTimes(1)
    rerender({ host: BUILDBOX, onLocateShell: undefined })
    await choice('Terminal shell').pick('Other…')
    expect(screen.queryByRole('button', { name: 'Browse' })).toBeNull()
  })
})
