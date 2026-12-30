import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { agent, BUILDBOX_AWAY, choice, renderSettings } from './settings.testkit'

describe('Settings > Sessions', () => {
  it('offers the programs the computer has as the default, Claude Code out of the box', async () => {
    const { props } = renderSettings({
      section: 'sessions',
      agents: [agent('claude-code', 'Claude Code'), agent('codex', 'Codex'), agent('gemini', 'Gemini', { installed: false })]
    })
    expect(choice('Default program')).toMatchObject({ all: ['Claude Code', 'Codex'], chosen: 'Claude Code' })
    await choice('Default program').pick('Codex')
    expect(props.onDefaultBackendChange).toHaveBeenCalledWith('codex')
  })

  it('says a default that is not there was not found, and names it alone before the programs are read', () => {
    const { rerender } = renderSettings({
      section: 'sessions',
      defaultBackend: 'codex',
      agents: [agent('claude-code', 'Claude Code'), agent('codex', 'Codex', { installed: false })]
    })
    expect(choice('Default program').all).toEqual(['Claude Code', 'Codex (not found)'])
    rerender({ agents: null })
    expect(choice('Default program').all).toEqual(['Codex'])
  })

  it('lists more programs than fit side by side', async () => {
    const { props } = renderSettings({ section: 'sessions', agents: ['a', 'b', 'c', 'd', 'e'].map((id) => agent(id, id.toUpperCase())), defaultBackend: 'a' })
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Default program' }), 'E')
    expect(props.onDefaultBackendChange).toHaveBeenCalledWith('e')
  })

  it('S1, S11: keeps what quitting does to the picked computer’s sessions, also while it is away', async () => {
    const { props, rerender } = renderSettings({ section: 'sessions' })
    expect(choice('When I quit Floti')).toMatchObject({ all: ['Keep running', 'End sessions'], chosen: 'End sessions' })
    await choice('When I quit Floti').pick('Keep running')
    expect(props.onQuitSessionsChange).toHaveBeenCalledWith('keep')
    rerender({ host: BUILDBOX_AWAY, quitSessions: 'keep' })
    expect(choice('When I quit Floti').chosen).toBe('Keep running')
  })

  it('chooses what a phone is told of a session, and whether while a computer is used', async () => {
    const { props } = renderSettings({ section: 'sessions' })
    expect(choice('Notify me')).toMatchObject({ all: ['Every response', 'When I’m needed', 'Off'], chosen: 'Every response' })
    await choice('Notify me').pick('When I’m needed')
    expect(props.onNotifyDefaultChange).toHaveBeenCalledWith('needsMe')
    await userEvent.click(screen.getByRole('switch', { name: 'Notify my phone while I use a computer' }))
    expect(props.onNotifyFromComputerChange).toHaveBeenCalledWith(true)
  })

  it('chooses the view new sessions open in, and what happens after a crash', async () => {
    const { props } = renderSettings({ section: 'sessions', newSessionView: 'terminal' })
    expect(choice('Open new sessions in').chosen).toBe('Terminal')
    await choice('Open new sessions in').pick('Chat')
    expect(props.onNewSessionViewChange).toHaveBeenCalledWith('chat')
    expect(choice('After a crash')).toMatchObject({ all: ['Ask which to reopen', 'Resume all'], chosen: 'Ask which to reopen' })
    await choice('After a crash').pick('Resume all')
    expect(props.onRestoreWithoutAskingChange).toHaveBeenCalledWith(true)
  })

  it('says how much of the archive is used and opens it, and the phones', async () => {
    const { props } = renderSettings({ section: 'sessions', transcriptArchiveMaxBytes: 1024 ** 3 })
    const archive = within(document.querySelector<HTMLElement>('[data-settings-row=archive]')!)
    expect(archive.getByText('Loading…')).toBeTruthy()
    await userEvent.click(archive.getByRole('button', { name: 'Manage session archive' }))
    expect(props.onShowSection).toHaveBeenCalledWith('archive')
    await userEvent.click(screen.getByRole('button', { name: 'Manage phones' }))
    expect(props.onShowSection).toHaveBeenCalledWith('computers')
  })
})
