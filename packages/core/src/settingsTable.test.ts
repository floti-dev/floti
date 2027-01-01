import { describe, expect, it } from 'vitest'
import { areModelServers, isSameServer } from './settingsTable'
import { SETTING_VALIDATORS } from './store/settings'
import {
  DEFAULT_SETTINGS,
  describeSettingValues,
  findSettingEntry,
  HOST_SETTING_KEYS,
  HOST_WORKSPACE_KEYS,
  settingEntry,
  settingHint,
  settingsTable,
  settingValueProblem,
  settingValueWords,
  STATE_KEYS,
  type SettingKey,
  type SettingValues
} from './types'

const ABSOLUTE = process.platform === 'win32' ? 'C:\\work\\a project' : '/work/a project'
const OTHER = process.platform === 'win32' ? 'D:\\other' : '/other'

/** Values a setting of this kind takes, and values it does not, for the validator to agree with. */
function samples(values: SettingValues): { good: unknown[]; bad: unknown[] } {
  const common = [undefined, {}, 'nonsense!']
  switch (values.kind) {
    case 'boolean':
      return { good: [true, false], bad: [...common, 'true', 0, 1, null] }
    case 'choice':
      return { good: values.options.map((option) => option.value), bad: [...common, 'Nope', null, 3, true] }
    case 'integer':
      return {
        good: [values.min, values.max, Math.floor((values.min + values.max) / 2)],
        bad: [values.min - 1, values.max + 1, values.min + 0.5, String(values.min), null, Number.NaN]
      }
    case 'theme':
      return { good: ['nocturne', 'my-theme-2'], bad: [...common, 'Nocturne', 'two  words', '-leading', null, 4] }
    case 'accent':
      return { good: [null, '#1a2b3c'], bad: [...common, '#ABCDEF', '#abc', 'red', 4] }
    case 'message':
      return { good: [null, 'grey', '#1a2b3c'], bad: [...common, '#ABCDEF', 'gray', 'red', 4] }
    case 'font':
      return { good: [null, 'JetBrains Mono'], bad: [...common.slice(0, 2), '', 'a; color: red', 'a,b', 'x'.repeat(101), 4] }
    case 'program':
      return { good: [null, ABSOLUTE], bad: [...common, '', 'relative\\claude.exe', 4] }
    case 'programs':
      return {
        good: [{}, { 'claude-code': ABSOLUTE }, { 'claude-code': ABSOLUTE, pi: OTHER }],
        bad: [undefined, 'nonsense!', null, [], [ABSOLUTE], { 'claude-code': 'claude' }, { 'claude-code': '' }, { '': ABSOLUTE }, { pi: 4 }]
      }
    case 'backend':
      return { good: ['claude-code', 'codex', 'other.agent_2'], bad: [...common, '', '-codex', 'two words', 'shell', 'x'.repeat(65), null, 4] }
    case 'relay':
      return {
        good: ['', 'https://relay.example', 'http://10.0.0.4:3340/'],
        bad: [...common, 'relay.example', 'ftp://relay.example', 'https://me:pw@relay.example', 'https://relay.example/?a=1', null, 4]
      }
    case 'pushRelay':
      return {
        good: ['https://push.example', 'https://push.example/floti/'],
        bad: [...common, '', 'push.example', 'http://push.example', 'https://me:pw@push.example', 'https://push.example/?a=1', null, 4]
      }
    case 'key':
      return { good: [null, 'Ctrl+Space', 'Ctrl+Shift+KeyB', 'F9'], bad: [...common, '', 'KeyB', 'Shift+KeyB', 'Ctrl+Escape', 'Ctrl+KeyC', 4] }
    case 'sessionKey':
      return { good: [null, 'Ctrl+Shift+ArrowDown', 'Alt+KeyN', 'F9'], bad: [...common, '', 'ArrowDown', 'Shift+ArrowDown', 'Ctrl+Escape', 'Ctrl+KeyC', 4] }
    case 'speechKey':
      return { good: [null, 'ControlRight', 'Ctrl+Shift+KeyB', 'F9'], bad: [...common, '', 'ControlLeft', 'KeyB', 'Ctrl+KeyC', 4] }
    case 'microphone':
      return { good: [null, 'Desk microphone'], bad: [undefined, {}, '', ' ', 'x'.repeat(301), 4] }
    case 'card':
      return { good: ['automatic', 'none', 'a-card-2'], bad: [...common, '', 'A Card', null, 4] }
    case 'bytes':
      return { good: [null, values.min, values.max], bad: [...common, values.min - 1, values.max + 1, String(values.min)] }
    case 'folder':
    case 'file':
      return { good: [null, OTHER], bad: [...common, '', 'relative', 4] }
    case 'modelServers':
      return {
        good: [[], ['http://localhost:11434'], ['http://10.0.0.4:8000/v1', 'https://models.example/']],
        bad: [
          ...common,
          null,
          [4],
          ['localhost:11434'],
          ['ftp://models.example'],
          ['http://me:pw@models.example'],
          ['http://models.example/?key=1'],
          ['http://models.example', 'HTTP://Models.example/'],
          Array.from({ length: 21 }, (_, i) => `http://10.0.0.${String(i)}`)
        ]
      }
    case 'words': {
      const word = { word: 'Trackr', heard: ['tracker'], what: 'where the work is' }
      return {
        good: [[], [word], [{ ...word, heard: [], what: null }]],
        bad: [
          ...common,
          null,
          ['Trackr'],
          [null],
          [{ word: 'Trackr' }],
          [{ ...word, word: ' ' }],
          [{ ...word, word: 'x'.repeat(101) }],
          [{ ...word, heard: [''] }],
          [{ ...word, heard: Array.from({ length: 21 }, () => 'tracker') }],
          [{ ...word, what: 4 }],
          Array.from({ length: 501 }, () => word)
        ]
      }
    }
    case 'folders': {
      const twice = [ABSOLUTE, ABSOLUTE.toUpperCase()]
      return {
        good: [[], [ABSOLUTE], [ABSOLUTE, OTHER], ...(values.unique ? [] : [twice])],
        bad: [
          ...common,
          null,
          ['relative'],
          [''],
          [4],
          ...(values.unique ? [twice] : []),
          ...(values.most === null ? [] : [Array.from({ length: values.most + 1 }, (_, i) => `${ABSOLUTE}${String(i)}`)])
        ]
      }
    }
  }
}

describe('the settings table', () => {
  it('describes every validated setting, or names it as state the page does not show', () => {
    const listed = settingsTable().map((entry) => entry.key)
    const state = Object.keys(STATE_KEYS)
    for (const key of Object.keys(SETTING_VALIDATORS) as SettingKey[]) {
      const where = Number(listed.includes(key)) + Number(state.includes(key))
      expect(where, `${key} is a setting in the table or state, exactly once`).toBe(1)
    }
    expect(new Set(listed).size).toBe(listed.length)
  })

  it('takes exactly the values each validator takes, and says which when it does not', () => {
    for (const entry of settingsTable()) {
      const validator = SETTING_VALIDATORS[entry.key]
      const { good, bad } = samples(entry.values)
      for (const value of good.map((sample) => (entry.key === 'quitSessions' ? { local: sample } : sample))) {
        expect(validator(value), `${entry.key} validator on ${JSON.stringify(value)}`).toBeNull()
      }
      for (const value of good) expect(settingValueProblem(entry.values, value), `${entry.key}: ${String(value)}`).toBeNull()
      for (const value of bad) {
        const stored = entry.key === 'quitSessions' ? { local: value } : value
        expect(validator(stored), `${entry.key} validator refuses ${JSON.stringify(value)}`).not.toBeNull()
        expect(settingValueProblem(entry.values, value), `${entry.key} refuses ${JSON.stringify(value)}`).toBe(
          `it takes ${describeSettingValues(entry.values)}`
        )
      }
    }
  })

  it('gives each setting its default from DEFAULT_SETTINGS, one the setting takes', () => {
    for (const entry of settingsTable()) {
      const value = entry.defaultOn('local')
      expect(settingValueProblem(entry.values, value), entry.key).toBeNull()
      if (entry.key !== 'quitSessions') expect(value).toEqual(DEFAULT_SETTINGS[entry.key])
    }
    const quit = settingEntry('quitSessions')
    expect(quit.defaultOn('local')).toBe('end')
    expect(quit.defaultOn('build-box')).toBe('keep')
  })

  it('reads and patches a per-host setting by host, keeping every other host’s value', () => {
    const quit = settingEntry('quitSessions')
    const settings = { ...DEFAULT_SETTINGS, quitSessions: { 'build-box': 'end' as const } }
    expect(quit.read(settings, 'build-box')).toBe('end')
    expect(quit.read(settings, 'local')).toBe('end')
    expect(quit.read(settings, 'laptop')).toBe('keep')
    expect(quit.patch(settings, 'local', 'keep')).toEqual({ quitSessions: { 'build-box': 'end', local: 'keep' } })
    expect(settingEntry('agentDepth').patch(settings, 'local', 1)).toEqual({ agentDepth: 1 })
  })

  it('patches the programs as a save lays them over the ones chosen, one left out as null', () => {
    const settings = { ...DEFAULT_SETTINGS, backendPaths: { codex: ABSOLUTE, 'claude-code': ABSOLUTE } }
    expect(settingEntry('backendPaths').patch(settings, 'local', { codex: OTHER })).toEqual({
      backendPaths: { codex: OTHER, 'claude-code': null }
    })
  })

  it('keeps per host every setting a host keeps, and the reach of the browser pane per device', () => {
    const shown = settingsTable().map((entry) => entry.key)
    for (const key of HOST_WORKSPACE_KEYS) {
      if (shown.includes(key)) expect(settingEntry(key).scope, key).toBe('host')
    }
    // Every setting that governs a host's sessions is one the page shows.
    for (const key of HOST_SETTING_KEYS) expect(shown, key).toContain(key)
    expect(settingEntry('browserMcpLocalOnly').scope).toBe('device')
    expect(settingEntry('theme').scope).toBe('device')
    // Kept per host, but on this device: what quitting does to each host's sessions.
    expect(settingEntry('quitSessions').scope).toBe('host')
    expect(HOST_WORKSPACE_KEYS as readonly string[]).not.toContain('quitSessions')
  })

  it('gives the page a hint per value where the page has one, and none where it shows none', () => {
    expect(settingHint('browserMcp', false)).toBe('Sessions can use their own pages and any you share with them.')
    expect(settingHint('browserSearch', 'duckduckgo')).toBeUndefined()
    expect(settingHint('terminalCursorStyle')).toBeUndefined()
    expect(settingHint('defaultBackend')).toBeUndefined()
    expect(() => settingEntry('paneLayout')).toThrow()
    expect(findSettingEntry('paneLayout')).toBeNull()
    expect(findSettingEntry('agentDepth')?.label).toBe('Agent levels')
  })

  it('says a value as the page would', () => {
    expect(settingValueWords(settingEntry('sessionAgents').values, false)).toBe('off')
    expect(settingValueWords(settingEntry('browserReach').values, 'local')).toBe('Localhost only')
    expect(settingValueWords(settingEntry('accentColor').values, null)).toBe('the theme’s own')
    expect(settingValueWords(settingEntry('scanRoots').values, [])).toBe('none')
    expect(settingValueWords(settingEntry('speechWords').values, [])).toBe('none')
    expect(settingValueWords(settingEntry('speechWords').values, [{ word: 'Trackr', heard: [], what: null }])).toBe('Trackr')
    expect(settingValueWords(settingEntry('agentDepth').values, 3)).toBe('3')
    expect(settingValueWords(settingEntry('defaultBackend').values, 'claude-code')).toBe('Claude Code')
  })
})

describe('a model server’s address', () => {
  it('is taken once, however it is written', () => {
    const box = 'http://box'
    for (const same of ['http://box/', 'http://BOX:80', 'http://box/v1', 'http://box:80/v1/']) {
      expect(isSameServer(box, same), same).toBe(true)
      expect(areModelServers([box, same]), same).toBe(false)
    }
    const others = ['https://box', 'http://box:443', 'http://box/team', 'http://box/Team', 'http://v1']
    expect(areModelServers([box, ...others])).toBe(true)
  })
})
