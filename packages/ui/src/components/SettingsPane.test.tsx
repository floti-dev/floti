import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { BUILDBOX, BUILDBOX_AWAY, choice, group, renderSettings } from './settings/settings.testkit'
import { SETTINGS_SECTIONS, type SettingsSectionId } from './SettingsSections'

describe('SettingsPane', () => {
  it('draws each page with its title and its groups in order', () => {
    const { rerender } = renderSettings()
    const pages: readonly [SettingsSectionId, string, string[]][] = [
      ['appearance', 'Appearance', ['Appearance', 'Spacing']],
      ['keyboard', 'Keyboard', ['Keyboard']],
      ['terminal', 'Terminal', ['Terminal']],
      ['browser', 'Browser & files', ['Browser', 'Files']],
      ['sessions', 'Sessions', ['Sessions', 'Phone notifications', 'On this device']],
      ['archive', 'Session archive', ['Session archive']],
      ['agents', 'Agents', ['Agents', 'Limits at one time', 'Per session', 'Roles and permissions']],
      ['permissions', 'Session permissions', ['Allow sessions to']],
      ['programs', 'Programs', ['Program locations', 'Claude Code details', 'Terminal shell']],
      ['workspace', 'Workspace', ['Project folders', 'Pinned projects', 'Workspace templates']],
      ['computers', 'Computers & phones', ['Computers', 'Phones on This PC', 'Access', 'Connection']],
      ['sharing', 'Web sharing', ['Web sharing']],
      ['updates', 'Updates', ['Updates']]
    ]
    // These have pages of their own (SpeechPage, PiSettings, LocalModelsPage, PluginSettings, SecretsSettings), each with its tests.
    const elsewhere = new Set<SettingsSectionId>(['speech', 'pi', 'local-models', 'plugins', 'secrets'])
    expect(pages.map(([id]) => id)).toEqual(SETTINGS_SECTIONS.map(({ id }) => id).filter((id) => !elsewhere.has(id)))
    for (const [section, title, groups] of pages) {
      rerender({ section })
      expect(screen.getByRole('heading', { level: 2 }).textContent).toBe(title)
      expect(
        screen.getAllByRole('region').map((region) => region.getAttribute('aria-label') ?? document.getElementById(region.getAttribute('aria-labelledby')!)?.textContent),
        section
      ).toEqual(groups)
    }
  })

  it('never shows the state Floti keeps for itself, nor joins two facts with a dot', () => {
    const { rerender } = renderSettings()
    for (const { id } of SETTINGS_SECTIONS) {
      rerender({ section: id })
      const text = document.body.textContent ?? ''
      for (const key of ['windowBounds', 'firstRunCompletedAt', 'paneLayout', 'browserProjectUrls', 'railHidden', 'noticesSeen', 'pushRelay']) {
        expect(text).not.toContain(key)
      }
      expect(text).not.toContain(' · ')
    }
  })

  it('shows every value of a computer that cannot be reached as Unknown, and says so over the page', () => {
    const { rerender } = renderSettings({ host: BUILDBOX_AWAY })
    for (const [section, unknown] of [
      ['sessions', 4],
      ['agents', 6],
      ['permissions', 4],
      ['workspace', 2],
      ['updates', 1],
      ['sharing', 1]
    ] as const) {
      rerender({ section })
      expect(screen.getByRole('status').textContent, section).toContain('Can’t connect to buildbox.')
      expect(screen.getAllByText('Unknown'), section).toHaveLength(unknown)
      expect(screen.queryAllByRole('switch'), section).toHaveLength(0)
      expect(screen.queryAllByRole('textbox'), section).toHaveLength(0)
    }
  })
})

describe('Settings > Keyboard', () => {
  it('has Floti’s keys and opens the walkthrough again', async () => {
    const { props } = renderSettings({ section: 'keyboard' })
    expect(group('Keyboard').textContent).toContain('Panel key')
    await userEvent.click(screen.getByRole('button', { name: 'Show walkthrough' }))
    expect(props.onShowWalkthrough).toHaveBeenCalledTimes(1)
  })
})

describe('Settings > Browser & files', () => {
  it('sets where the browser may go, what its address bar searches with, and the limit on sessions', async () => {
    const { props } = renderSettings({ section: 'browser' })
    expect(choice('Allowed sites')).toMatchObject({ all: ['All sites', 'Localhost only'], chosen: 'All sites' })
    await choice('Allowed sites').pick('Localhost only')
    expect(props.onBrowserReachChange).toHaveBeenCalledWith('local')
    expect(choice('Address bar search').all).toEqual(['Google', 'DuckDuckGo', 'Bing', 'Off'])
    await choice('Address bar search').pick('Off')
    expect(props.onBrowserSearchChange).toHaveBeenCalledWith('off')
    await userEvent.click(screen.getByRole('switch', { name: 'Limit sessions to localhost' }))
    expect(props.onBrowserMcpLocalOnlyChange).toHaveBeenCalledWith(true)
  })

  it('leads to the permission a computer keeps, and shows no computer’s values itself', async () => {
    const { props } = renderSettings({ section: 'browser', host: BUILDBOX_AWAY, browserMcpLocalOnly: true })
    expect(screen.getByRole('switch', { name: 'Limit sessions to localhost' }).getAttribute('aria-checked')).toBe('true')
    expect(screen.queryByText('Unknown')).toBeNull()
    await userEvent.click(screen.getByRole('button', { name: 'Session permissions' }))
    expect(props.onShowSection).toHaveBeenCalledWith('permissions')
  })

  it('writes whether long lines wrap', async () => {
    const { props } = renderSettings({ section: 'browser' })
    await userEvent.click(screen.getByRole('switch', { name: 'Wrap long lines' }))
    expect(props.onFilesWrapChange).toHaveBeenCalledWith(!props.filesWrap)
  })
})

describe('Settings > Workspace', () => {
  it('adds a folder, and stops scanning one from its own row', async () => {
    const { props } = renderSettings({ section: 'workspace', roots: ['C:\\work\\my repos', 'D:\\other'] })
    expect(group('Project folders').textContent).toMatch(/2 folders.*3 projects/)
    await userEvent.click(screen.getByRole('button', { name: 'Stop scanning D:\\other' }))
    expect(props.onRemoveRoot).toHaveBeenCalledWith('D:\\other')
    await userEvent.click(screen.getByRole('button', { name: 'Add folder' }))
    expect(props.onAddRoot).toHaveBeenCalledTimes(1)
  })

  it('lists every pin, one whose folder is gone included, and unpins it', async () => {
    const { props, rerender } = renderSettings({ section: 'workspace', pinnedProjects: ['C:\\work\\api', 'E:\\unplugged\\tools'] })
    expect(screen.getByText('C:\\work\\api')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'Unpin E:\\unplugged\\tools' }))
    expect(props.onUnpinProject).toHaveBeenCalledWith('E:\\unplugged\\tools')
    rerender({ pinnedProjects: [] })
    expect(screen.getByText('Pin projects in New session.')).toBeTruthy()
  })

  it('opens the template manager', async () => {
    const { props } = renderSettings({ section: 'workspace' })
    await userEvent.click(screen.getByRole('button', { name: 'Manage templates' }))
    expect(props.onManageTemplates).toHaveBeenCalledTimes(1)
  })

  it('on another computer a folder is typed, and this PC’s templates are not offered', async () => {
    const onAddRootPath = vi.fn(async (path: string) => (path === '/nope' ? 'Nothing is at /nope.' : null))
    renderSettings({ section: 'workspace', host: BUILDBOX, roots: ['/srv/work'], onAddRootPath })
    expect(screen.queryByRole('button', { name: 'Add folder' })).toBeNull()
    expect(screen.queryByRole('region', { name: 'Workspace templates' })).toBeNull()
    const field = screen.getByRole('textbox', { name: 'Folder on buildbox' })
    await userEvent.type(field, '/nope{Enter}')
    expect(await screen.findByRole('alert')).toBeTruthy()
    await userEvent.clear(field)
    await userEvent.type(field, '/srv/more{Enter}')
    expect(onAddRootPath).toHaveBeenLastCalledWith('/srv/more')
  })

  it('drops a folder typed for one computer when another is picked', async () => {
    const { rerender } = renderSettings({ section: 'workspace', host: BUILDBOX, onAddRootPath: vi.fn(async () => null) })
    await userEvent.type(screen.getByRole('textbox', { name: 'Folder on buildbox' }), '/srv/half')
    rerender({ host: { ...BUILDBOX, id: 'h2', name: 'mac-air' } })
    expect(screen.getByRole('textbox', { name: 'Folder on mac-air' })).toHaveProperty('value', '')
  })
})
