import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState, type JSX } from 'react'
import { expect, it, vi } from 'vitest'
import { settingsTable, type SettingKey } from '@floti/core/types'
import { focusSettingsSearch, SettingsFrame } from '../SettingsFrame'
import { SettingsPane } from '../SettingsPane'
import type { SettingsSectionId } from '../SettingsSections'
import type { SpeechPageProps } from '../SpeechPage'
import { THIS_PC, type SettingsPaneProps } from './data'
import type { SettingsDevicesHost } from './devices'
import { matchSettings } from './matching'
import { settingRows } from './SettingsSearch'
import { localModels } from './localModels.testkit'
import { agent, BUILDBOX, BUILDBOX_AWAY, settingsData } from './settings.testkit'

const READY = { standing: { kind: 'ready' }, bytes: 100, here: 100 } as const
const speech = (): SpeechPageProps => ({
  speech: READY,
  improved: READY,
  problem: null,
  onTurnOn: vi.fn(),
  onTurnOff: vi.fn(),
  speechKey: { value: null, taken: [], onChange: vi.fn(), record: vi.fn(async () => null), onGiveUp: vi.fn() },
  microphone: null,
  microphones: [],
  onMicrophone: vi.fn(),
  words: [],
  onWords: vi.fn()
})

const PHONES: SettingsDevicesHost = {
  id: 'local',
  name: 'This PC',
  thisComputer: true,
  thisDevice: 'me',
  attached: [{ fingerprint: 'p1', name: 'Pixel', away: true, since: '2026-01-01T10:00:00Z' }],
  phones: [{ id: 'p1', name: 'Pixel', lastSeen: '2026-01-01T10:00:00Z' }],
  error: null
}

/** Settings as the app has it: the page picked is drawn, and the search over it. */
function show(overrides: Partial<SettingsPaneProps> = {}, frame: Partial<Parameters<typeof SettingsFrame>[0]> = {}) {
  const data = settingsData(overrides)
  function Settings(): JSX.Element {
    const [section, setSection] = useState<SettingsSectionId>(data.section)
    return (
      <SettingsFrame data={data} current={section} onSelect={setSection} speech onClose={vi.fn()} {...frame}>
        <SettingsPane {...data} section={section} onShowSection={setSection} />
      </SettingsFrame>
    )
  }
  render(<Settings />)
  return data
}

const field = (): HTMLInputElement => screen.getByRole('textbox', { name: 'Search settings' })
const search = async (query: string): Promise<void> => {
  await userEvent.clear(field())
  await userEvent.type(field(), query)
}
/** What was found, under the name of each page. */
const results = (): Record<string, string[]> =>
  Object.fromEntries(
    [...document.querySelectorAll<HTMLElement>('[data-settings-results-of]')].map((page) => [
      within(page).getByRole('heading', { level: 3 }).textContent,
      [...page.querySelectorAll('[data-settings-result]')].map((row) => row.getAttribute('aria-label')!)
    ])
  )
const result = (name: string): HTMLElement => document.querySelector<HTMLElement>(`[data-settings-result][aria-label="${name}"]`)!
const selected = (): string | null | undefined => document.querySelector('[data-settings-result][data-selected]')?.getAttribute('aria-label')
const pageOnShow = (): string | null | undefined => document.querySelector('[data-settings-section]')?.getAttribute('data-settings-section')

/** On no page and in no result. */
const LEFT_OUT: readonly SettingKey[] = ['pushRelay']

it('has every setting of the table once, on the page the table names', () => {
  const rows = settingRows(settingsData({ speech: speech(), localModels: localModels() }))
  const pages = new Map(rows.flatMap((row) => row.keys.map((key) => [key, row.page] as const)))
  for (const { key, section } of settingsTable()) {
    if (LEFT_OUT.includes(key)) expect(pages.has(key), key).toBe(false)
    else expect([key, pages.get(key)]).toEqual([key, section])
  }
  expect(new Set(rows.map(({ id }) => id)).size).toBe(rows.length)
})

it('draws on each page the settings the search has of it', () => {
  const data = settingsData({ speech: speech(), localModels: localModels() })
  const { rerender } = render(<SettingsPane {...data} />)
  for (const row of settingRows(data)) {
    // Plugins' own pages are drawn from what plugins are, and the others are a button at a page's title.
    if (row.page === 'plugins' || row.id === 'walkthrough' || row.id === 'addComputer') continue
    rerender(<SettingsPane {...data} section={row.page} />)
    const place = row.place ?? row.id
    const names = [place, place.replace(/^computer:/, '')].map((id) => CSS.escape(id))
    expect(document.querySelector(`[data-settings-row="${names[0]!}"], [data-settings-host="${names[1]!}"]`), row.id).not.toBeNull()
  }
})

it('shows what matches under the pages it is on, with the letters typed standing out and the pages counted', async () => {
  show({ devices: { ...settingsData().devices, hosts: [PHONES] } })
  await search('phone')
  expect(Object.keys(results())).toEqual(['Sessions', 'Computers & phones'])
  expect(results()['Sessions']).toEqual(['Notify me', 'Notify my phone while I use a computer'])
  expect(results()['Computers & phones']).toEqual(['Phones on This PC', 'Add phone', 'Pixel', 'Allow phone access from any network', 'SSH port'])
  expect(within(result('Add phone')).getAllByText('phone', { selector: 'mark' })).toHaveLength(1)
  expect(result('Phones on This PC').textContent).toContain('1 connected')
  const pages = screen.getByRole('navigation', { name: 'Settings sections' })
  expect(within(pages).getByRole('button', { name: 'Computers & phones 5' }).getAttribute('aria-current')).toBeNull()
  expect(within(pages).getByRole('button', { name: 'Updates' }).className).toContain('text-off')
})

it.each([
  ['scrollback', 'Terminal', 'Lines kept per terminal'],
  ['concurrent agents on this host', 'Agents', 'Agents on this computer'],
  ['reach this computer', 'Computers & phones', 'Allow phone access from any network'],
  ['tools', 'Session permissions', 'Control the browser'],
  ['hosts', 'Computers & phones', 'Add computer'],
  ['devices', 'Computers & phones', 'Phones on This PC'],
  ['general', 'Keyboard', 'Panel key'],
  ['archive', 'Session archive', 'Archive size limit'],
  ['terminal font', 'Terminal', 'Font size'],
  ['updates', 'Updates', 'Install updates automatically']
])('finds by “%s”', async (query, page, name) => {
  show()
  await search(query)
  expect(results()[page]).toContain(name)
})

/** What each was called, where nothing in its name now finds it. */
const EARLIER: readonly [name: string, key: SettingKey][] = [
  ['Folders Floti scans', 'scanRoots'],
  ['Follow the system', 'theme'],
  ['Use system appearance', 'theme'],
  ['Space between panels', 'paneGap'],
  ['Density', 'density'],
  ['Accent', 'accentColor'],
  ['Your messages', 'messageColor'],
  ['Next session', 'nextSessionKey'],
  ['Previous session', 'previousSessionKey'],
  ['Size', 'terminalFontSize'],
  ['Cursor style', 'terminalCursorStyle'],
  ['Blink the terminal cursor', 'terminalCursorBlink'],
  ['Scrollback', 'terminalScrollback'],
  ['Shell', 'terminalShell'],
  ['Let sessions see each other', 'sessionMcp'],
  ['New sessions open in', 'newSessionView'],
  ['Phone notifications', 'notifyDefault'],
  ['Resume sessions after a crash without asking', 'restoreWithoutAsking'],
  ['When you quit Floti', 'quitSessions'],
  ['End sessions started from this PC', 'quitSessions'],
  ['Keep sessions running', 'quitSessions'],
  ['Let sessions start other agents', 'sessionAgents'],
  ['Let sessions open views and change settings', 'desktopMcp'],
  ['Let sessions make artifacts', 'artifacts'],
  ['Concurrent agents per session', 'agentChildrenPerParent'],
  ['Concurrent commands per session', 'agentCommandsPerParent'],
  ['Concurrent agents on this host', 'agentSessionsPerHost'],
  ['Levels of agents', 'agentDepth'],
  ['Total agent starts per session', 'agentStartsPerParent'],
  ['Allowed sites', 'browserReach'],
  ['Search from the address bar', 'browserSearch'],
  ['Let sessions drive the browser', 'browserMcp'],
  ['Wrap long lines in files', 'filesWrap'],
  ['Reach this computer from anywhere', 'reachAnywhere'],
  ['Share web pages', 'sharePages'],
  ['Update automatically', 'updateCheck']
]

it('finds every setting by the name it had', () => {
  const rows = settingRows(settingsData({ speech: speech() }))
  const lost = EARLIER.filter(([name, key]) => !matchSettings(rows, name).some((page) => page.rows.some((row) => row.keys.includes(key))))
  expect(lost).toEqual([])
})

it('never finds the relay for phone notifications', async () => {
  show()
  await search('relay')
  expect(Object.values(results()).flat()).toEqual(['Relay'])
})

it('changes a setting in its result, on the computer picked', async () => {
  const onHostChange = vi.fn()
  const hosts = [
    { id: 'local', name: 'This PC', remote: false },
    { id: 'h1', name: 'buildbox', remote: true }
  ]
  const data = show({ host: BUILDBOX, notifyFromComputer: false }, { choice: { hosts, host: 'h1', onHostChange } })
  await search('notify my phone')
  await userEvent.click(screen.getByRole('switch', { name: 'Notify my phone while I use a computer' }))
  expect(data.onNotifyFromComputerChange).toHaveBeenCalledWith(true)
  // The computer stays the one picked, and can be picked here too.
  await userEvent.click(screen.getByRole('radio', { name: 'This PC' }))
  expect(onHostChange).toHaveBeenCalledWith('local')
})

it('writes to the computer picked alone, from the page and from a result', async () => {
  const kept: Record<string, boolean> = { local: true, h1: true }
  const written: [host: string, on: boolean][] = []
  const hosts = [
    { id: 'local', name: 'This PC', remote: false },
    { id: 'h1', name: 'buildbox', remote: true }
  ]
  function Settings(): JSX.Element {
    const [host, setHost] = useState('local')
    const [values, setValues] = useState(kept)
    const data = settingsData({
      section: 'agents',
      host: host === 'h1' ? BUILDBOX : THIS_PC,
      sessionAgents: values[host]!,
      onSessionAgentsChange: (on) => {
        written.push([host, on])
        setValues((now) => ({ ...now, [host]: on }))
      }
    })
    return (
      <SettingsFrame data={data} current="agents" onSelect={vi.fn()} choice={{ hosts, host, onHostChange: setHost }}>
        <SettingsPane {...data} />
      </SettingsFrame>
    )
  }
  render(<Settings />)
  const agents = (): HTMLElement => screen.getByRole('switch', { name: 'Let sessions start agents' })
  const pick = (name: string): Promise<void> => userEvent.click(screen.getByRole('radio', { name }))

  await pick('buildbox')
  await userEvent.click(agents())
  expect(written).toEqual([['h1', false]])
  await pick('This PC')
  expect(agents().getAttribute('aria-checked')).toBe('true')

  await search('start agents')
  await pick('buildbox')
  expect(agents().getAttribute('aria-checked')).toBe('false')
  await userEvent.click(agents())
  await pick('This PC')
  await userEvent.click(agents())
  expect(written.slice(1)).toEqual([
    ['h1', true],
    ['local', false]
  ])
})

it('says of dictation that it is this PC’s while another computer is picked, and changes it there', async () => {
  const words = speech()
  show({ host: BUILDBOX, speech: words })
  await search('dictation')
  const basic = result('Basic dictation')
  expect(basic.querySelector('[data-settings-result-computer]')?.textContent).toBe('This PC')
  expect(result('Custom words').querySelector('[data-settings-result-computer]')?.textContent).toBe('This PC')
  await userEvent.click(within(basic).getByRole('switch'))
  await userEvent.click(within(screen.getByRole('dialog')).getAllByRole('button').at(-1)!)
  expect(words.onTurnOff).toHaveBeenCalledWith('speech', expect.any(Boolean))
  await search('font size')
  expect(document.querySelector('[data-settings-result-computer]')).toBeNull()
})

it('names no computer beside dictation while this PC is picked', async () => {
  show({ speech: speech() })
  await search('dictation')
  expect(document.querySelector('[data-settings-result-computer]')).toBeNull()
})

it('says why Improved dictation does not run here, in its result too', async () => {
  const why = 'This computer has too little memory for it.'
  show({ speech: { ...speech(), improved: { standing: { kind: 'unavailable' }, bytes: 0, here: 0, note: why } } })
  await search('improved dictation')
  expect(result('Improved dictation').textContent).toContain(why)
})

it('tells a phone list that is not known from none, and a plugin that failed from one that is on', async () => {
  const plugins = [
    { path: 'C:\\plugins\\notes', name: 'Notes', enabled: true, error: 'No manifest.' },
    { path: 'C:\\plugins\\tasks', name: 'Tasks', enabled: true, error: null }
  ] as unknown as NonNullable<SettingsPaneProps['plugins']>
  show({ plugins, devices: { ...settingsData().devices, hosts: [{ ...PHONES, phones: null }] } })
  await search('phones on')
  expect(result('Phones on This PC').textContent).toContain('Unknown')
  await search('plugins')
  expect(result('Notes').textContent).toContain('Not loaded')
  expect(result('Tasks').textContent).toContain('On')
})

it('says Unknown in the results of a computer that cannot be reached, and why', async () => {
  show({ host: BUILDBOX_AWAY })
  await search('session agents')
  expect(result('Let sessions start agents').textContent).toContain('Unknown')
  expect(screen.queryByRole('switch', { name: 'Let sessions start agents' })).toBeNull()
  expect(screen.getByText('Can’t connect to buildbox.')).toBeTruthy()
  await search('project folders')
  expect(result('Project folders').textContent).toContain('Unknown')
  await search('phones on')
  expect(result('Phones on buildbox').textContent).toContain('Unknown')
})

it('goes through the results with the arrow keys, and to one with Enter', async () => {
  show()
  await search('cursor')
  expect(selected()).toBe('Cursor shape')
  expect(field().getAttribute('aria-activedescendant')).toBe(result('Cursor shape').id)
  await userEvent.keyboard('{ArrowUp}{ArrowDown}{ArrowDown}{ArrowDown}')
  expect(selected()).toBe('Blink cursor')
  await userEvent.keyboard('{Enter}')
  expect(pageOnShow()).toBe('terminal')
  expect(field().value).toBe('')
  expect(document.activeElement?.getAttribute('data-settings-row')).toBe('terminalCursorBlink')
})

it('keeps the arrow keys of a control in a result for that control', async () => {
  show()
  await search('cursor')
  screen.getAllByRole('radio')[0]!.focus()
  await userEvent.keyboard('{ArrowDown}{Escape}')
  expect(field().value).toBe('cursor')
})

it('opens a page by its name, a setting by its own, and what has a page of its own', async () => {
  const data = show({
    agents: [agent('pi', 'Pi')],
    plugins: [{ path: 'C:\\plugins\\notes', name: 'Notes', enabled: true, error: null } as NonNullable<SettingsPaneProps['plugins']>[number]]
  })
  await search('font size')
  await userEvent.click(screen.getByRole('button', { name: 'Font size' }))
  expect([pageOnShow(), document.activeElement?.getAttribute('data-settings-row')]).toEqual(['terminal', 'terminalFontSize'])
  await search('font size')
  await userEvent.click(screen.getByRole('button', { name: 'Terminal', description: 'Open Terminal' }))
  expect(pageOnShow()).toBe('terminal')
  await search('saved conversations')
  await userEvent.click(screen.getByRole('button', { name: 'Manage session archive' }))
  expect(pageOnShow()).toBe('archive')
  expect(settingRows(data).filter(({ opens }) => opens !== undefined).map(({ opens }) => opens)).toEqual([
    'archive',
    'pi',
    'plugin:C:\\plugins\\notes',
    'secrets',
    'sharing'
  ])
})

it('stops the host from a result only through the question the page asks', async () => {
  const data = show()
  await search('stop host')
  await userEvent.click(within(result('Stop host')).getAllByRole('button', { name: 'Stop host' }).at(-1)!)
  expect(data.onStopHost).toHaveBeenCalledTimes(1)
})

it('clears with Esc and with Clear search, and says when nothing matches', async () => {
  show()
  await search('zzz')
  expect(screen.getByRole('status').textContent).toBe('No matching settings')
  await userEvent.click(screen.getAllByRole('button', { name: 'Clear search' }).at(-1)!)
  expect([field().value, document.activeElement, pageOnShow()]).toEqual(['', field(), 'appearance'])
  await search('font')
  await userEvent.keyboard('{Escape}')
  expect([field().value, pageOnShow()]).toEqual(['', 'appearance'])
})

it('is ended by a page opened from the list or from outside, and says when it starts and ends', async () => {
  const onSearching = vi.fn()
  const data = settingsData()
  const draw = (opened: number): JSX.Element => (
    <SettingsFrame data={data} current="terminal" opened={opened} onSelect={vi.fn()} onSearching={onSearching}>
      <p>Terminal’s rows</p>
    </SettingsFrame>
  )
  const { rerender } = render(draw(0))
  await search('font')
  expect(onSearching).toHaveBeenLastCalledWith(true)
  expect(screen.queryByText('Terminal’s rows')).toBeNull()
  rerender(draw(1))
  expect(screen.getByText('Terminal’s rows')).toBeTruthy()
  expect(onSearching).toHaveBeenLastCalledWith(false)
  await search('font')
  await userEvent.click(within(screen.getByRole('navigation')).getByRole('button', { name: /^Terminal/ }))
  expect(screen.getByText('Terminal’s rows')).toBeTruthy()
})

it('takes the keyboard when asked, with what was typed selected', async () => {
  expect(focusSettingsSearch(document)).toBe(false)
  show()
  await search('font')
  field().blur()
  expect(focusSettingsSearch(document)).toBe(true)
  expect([document.activeElement, field().selectionStart, field().selectionEnd]).toEqual([field(), 0, 4])
})
