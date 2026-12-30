import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { pluginSection, SETTINGS_SECTIONS, SettingsSections, settingsPageOf, settingsSectionNamed } from './SettingsSections'

const listed = (group: string): (string | null)[] =>
  within(screen.getByRole('group', { name: group }))
    .getAllByRole('button')
    .map((row) => row.textContent)
const lit = (): (string | null)[] =>
  screen
    .getAllByRole('button')
    .filter((row) => row.getAttribute('aria-current') === 'page')
    .map((row) => row.textContent)

describe('SettingsSections', () => {
  it('lists the twelve pages in their three groups, marks the one on screen and picks another', async () => {
    const onSelect = vi.fn()
    render(<SettingsSections current="terminal" speech onSelect={onSelect} />)
    expect(listed('Preferences')).toEqual(['Appearance', 'Keyboard', 'Speech dictation', 'Terminal', 'Browser & files'])
    expect(listed('Work')).toEqual(['Sessions', 'Agents', 'Programs', 'Workspace', 'Plugins'])
    expect(listed('System')).toEqual(['Computers & phones', 'Updates'])
    expect(lit()).toEqual(['Terminal'])
    await userEvent.click(screen.getByRole('button', { name: 'Browser & files' }))
    expect(onSelect).toHaveBeenCalledWith('browser')
  })

  it('lists Speech dictation only where this computer runs it, or while it is open', () => {
    const { rerender } = render(<SettingsSections current="terminal" onSelect={vi.fn()} />)
    expect(screen.queryByRole('button', { name: 'Speech dictation' })).toBeNull()
    rerender(<SettingsSections current="speech" onSelect={vi.fn()} />)
    expect(lit()).toEqual(['Speech dictation'])
  })

  it('lights the page an inner one is opened from', () => {
    const { rerender } = render(<SettingsSections current="archive" onSelect={vi.fn()} />)
    expect(lit()).toEqual(['Sessions'])
    for (const [id, page] of [
      ['permissions', 'Agents'],
      ['pi', 'Programs'],
      ['secrets', 'Plugins'],
      [pluginSection(String.raw`C:\plugins\sample`), 'Plugins'],
      ['sharing', 'Computers & phones']
    ] as const) {
      rerender(<SettingsSections current={id} onSelect={vi.fn()} />)
      expect(lit(), id).toEqual([page])
    }
  })
})

describe('settingsSectionNamed', () => {
  it('knows every page by its id, and those there were before by theirs', () => {
    for (const { id } of SETTINGS_SECTIONS) expect(settingsSectionNamed(id)).toBe(id)
    // Every id Settings had before its pages were these.
    const before = ['general', 'appearance', 'speech', 'terminal', 'sessions', 'browser', 'files', 'hosts', 'devices']
    const beforeToo = ['programs', 'pi', 'tools', 'agents', 'workspace', 'plugins', 'secrets', 'archive', 'updates']
    expect([...before, ...beforeToo].map((id) => settingsPageOf(settingsSectionNamed(id)!))).toEqual([
      'keyboard', 'appearance', 'speech', 'terminal', 'sessions', 'browser', 'browser', 'computers', 'computers',
      'programs', 'programs', 'agents', 'agents', 'workspace', 'plugins', 'plugins', 'sessions', 'updates'
    ])
    expect(settingsSectionNamed('tools')).toBe('permissions')
    expect(settingsSectionNamed('constructor')).toBeNull()
    expect(settingsSectionNamed('nowhere')).toBeNull()
  })
})
