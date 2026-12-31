import { DEFAULT_SETTINGS, LOCAL_HOST_KEY, settingsTable, type AppSettings, type PluginInfo } from '@floti/core/types'
import { SETTINGS_SECTIONS } from '@floti/ui'
import { describe, expect, it } from 'vitest'
import { HOST_WORKSPACE_KEYS } from '../../../shared/host/records'
import { listSettings, setSettings, type DesktopSettingsWindow, type PluginSwitch } from './desktopSettings'

const BUILD_BOX = 'build-box'

const plugin = (id: string, enabled: boolean, tools: boolean | null): PluginInfo =>
  ({
    path: `C:\\plugins\\${id}`,
    id,
    name: id === 'trackr' ? 'Trackr' : id,
    enabled,
    settings:
      id !== 'trackr'
        ? []
        : [
            { key: 'days', type: 'number', label: 'Days ahead', default: 7, min: 1, max: 30 },
            { key: 'token', type: 'secret', label: 'Token' }
          ],
    settingValues: id === 'trackr' ? { days: 14 } : {},
    agent: tools === null ? null : { enabled: tools, server: `floti-plugin-${id}`, instructions: null, tools: [] }
  }) as unknown as PluginInfo

const hostKept = (key: string): boolean => (HOST_WORKSPACE_KEYS as readonly string[]).includes(key)

/** `patch`'s settings this device keeps, and the ones a host keeps. */
const byKeeper = (patch: Partial<AppSettings>): [Partial<AppSettings>, Partial<AppSettings>] => [
  Object.fromEntries(Object.entries(patch).filter(([key]) => !hostKept(key))),
  Object.fromEntries(Object.entries(patch).filter(([key]) => hostKept(key)))
]

/**
 * A window over this device's settings and each host's own keys and plugins,
 * recording every write. What `initial` gives a host keeps goes to This PC's
 * host; `onBuildBox` is the build box's own.
 */
function windowWith(initial: Partial<AppSettings> = {}, onBuildBox: Partial<AppSettings> = {}) {
  const [mine, local] = byKeeper(initial)
  let device: AppSettings = { ...DEFAULT_SETTINGS, ...mine }
  const kept: Record<string, Partial<AppSettings>> = {
    [LOCAL_HOST_KEY]: { scanRoots: ['C:\\work', 'C:\\play'], ...local },
    [BUILD_BOX]: { scanRoots: ['/srv'], updateCheck: false, ...onBuildBox }
  }
  const plugins: Record<string, PluginInfo[]> = {
    [LOCAL_HOST_KEY]: [plugin('trackr', true, true), plugin('quiet', false, null)],
    [BUILD_BOX]: []
  }
  const saves: Array<[string, Partial<AppSettings>]> = []
  const switched: Array<[string, string, PluginSwitch, boolean]> = []
  const valued: unknown[][] = []
  const located: string[][] = []
  const toasts: Array<{ title: string; detail: string | null; undo: (() => Promise<string | null>) | null }> = []
  const allowed: unknown[][] = []
  const settingsOn = (host: string): AppSettings => ({ ...device, ...kept[host] })
  const window: DesktopSettingsWindow = {
    hosts: () => [
      { id: LOCAL_HOST_KEY, name: 'This PC' },
      { id: BUILD_BOX, name: 'Build box' }
    ],
    settingsOn: (host) => Promise.resolve(settingsOn(host)),
    pluginsOn: (host) => Promise.resolve(plugins[host] ?? []),
    save: (host, patch) => {
      saves.push([host, patch])
      for (const [key, value] of Object.entries(patch)) {
        if (hostKept(key)) kept[host] = { ...kept[host], [key]: value }
        else device = { ...device, [key]: value }
      }
      return Promise.resolve()
    },
    locateProgram: (host, backend, path) => {
      if (path.includes('notes')) return Promise.reject(new Error(`${path} is not a program.`))
      located.push([host, backend, path])
      kept[host] = { ...kept[host], backendPaths: { ...settingsOn(host).backendPaths, [backend]: path } }
      return Promise.resolve()
    },
    setPlugin: (host, path, which, on) => {
      switched.push([host, path, which, on])
      plugins[host] = (plugins[host] ?? []).map((each) =>
        each.path !== path
          ? each
          : which === 'on'
            ? { ...each, enabled: on }
            : ({ ...each, agent: { ...each.agent!, enabled: on } } as PluginInfo)
      )
      return Promise.resolve()
    },
    setPluginSetting: (host, id, key, value) => {
      valued.push([host, id, key, value])
      plugins[host] = (plugins[host] ?? []).map((each) =>
        each.id === id ? { ...each, settingValues: { ...each.settingValues, [key]: value ?? 7 } } : each
      )
      return Promise.resolve()
    },
    heldStarts: (host) => (host === LOCAL_HOST_KEY ? [7] : []),
    allowMore: (host, session) => {
      allowed.push([host, session])
      return Promise.resolve()
    },
    sessionName: (host, session) => (host === LOCAL_HOST_KEY && session === 7 ? 'lead' : `${host}:${String(session)}`),
    raise: (title, detail, undo) => toasts.push({ title, detail, undo })
  }
  return { window, saves, switched, valued, located, allowed, toasts, settingsOn, plugins }
}

const call = (tool: string, args: unknown, host = LOCAL_HOST_KEY) => ({ host, session: 7, tool, arguments: args })
const set = (changes: unknown, extra: Record<string, unknown> = {}, host = LOCAL_HOST_KEY) =>
  call('desktop_set', { changes, ...extra }, host)
const texts = (result: { content: { text: string }[] }): string[] => result.content.map((block) => block.text)

describe('desktop_settings in the window', () => {
  it('lists every setting from the table with its label, description, value, values and default, and plugins’ switches', async () => {
    const { window } = windowWith({ agentDepth: 3 })
    const result = await listSettings(call('desktop_settings', {}), window)
    expect(result.isError).toBeUndefined()
    const [sentence, json] = texts(result)
    const listed = JSON.parse(json!) as {
      hosts: Array<{ id: string; yours: boolean }>
      settings: Array<Record<string, unknown>>
    }
    expect(listed.settings.map((each) => each.name)).toEqual([
      ...settingsTable().map((entry) => entry.key),
      'plugin.trackr.on',
      'plugin.trackr.tools',
      'plugin.quiet.on',
      'plugin.trackr.settings.days',
      'session.7.moreStarts'
    ])
    const depth = listed.settings.find((each) => each.name === 'agentDepth')
    expect(depth).toEqual({
      name: 'agentDepth',
      label: 'Agent levels',
      section: 'agents',
      description: settingsTable().find((entry) => entry.key === 'agentDepth')!.description,
      values: 'a whole number from 1 to 8',
      default: 2,
      scope: 'host',
      byHost: { [LOCAL_HOST_KEY]: 3, [BUILD_BOX]: 2 }
    })
    // Kept per host: each host's own value, and each host's own default where they differ.
    expect(listed.settings.find((each) => each.name === 'scanRoots')?.byHost).toEqual({
      [LOCAL_HOST_KEY]: ['C:\\work', 'C:\\play'],
      [BUILD_BOX]: ['/srv']
    })
    expect(listed.settings.find((each) => each.name === 'quitSessions')).toMatchObject({
      byHost: { [LOCAL_HOST_KEY]: 'end', [BUILD_BOX]: 'keep' },
      default: { [LOCAL_HOST_KEY]: 'end', [BUILD_BOX]: 'keep' }
    })
    expect(listed.settings.find((each) => each.name === 'plugin.trackr.tools')).toMatchObject({
      byHost: { [LOCAL_HOST_KEY]: true }
    })
    expect(listed.hosts).toEqual([
      { id: LOCAL_HOST_KEY, name: 'This PC', yours: true },
      { id: BUILD_BOX, name: 'Build box', yours: false }
    ])
    // The words a person reads: every setting by name, with what it is and takes.
    expect(sentence).toContain(`agentDepth ${LOCAL_HOST_KEY}: 3 · ${BUILD_BOX}: 2`)
    expect(sentence).toContain('Agent levels (Agents, kept per host)')
    // This device's own: one value.
    expect(sentence).toContain('browserMcpLocalOnly = false')
    expect(sentence).toContain('Takes a whole number from 1 to 8. Default 2.')
    // No secret is a setting.
    expect(json).not.toMatch(/secret/i)
  })

  it('says which host could not be read rather than listing it as having nothing', async () => {
    const { window } = windowWith()
    const failing: DesktopSettingsWindow = {
      ...window,
      settingsOn: (host) => (host === BUILD_BOX ? Promise.reject(new Error('the link is down')) : window.settingsOn(host))
    }
    const listed = JSON.parse(texts(await listSettings(call('desktop_settings', {}), failing))[1]!) as {
      hosts: Array<{ id: string; unreadable?: string }>
      settings: Array<{ name: string; byHost?: Record<string, unknown> }>
    }
    expect(listed.hosts.find((host) => host.id === BUILD_BOX)?.unreadable).toBe('the link is down')
    expect(listed.settings.find((each) => each.name === 'scanRoots')?.byHost).toEqual({
      [LOCAL_HOST_KEY]: ['C:\\work', 'C:\\play']
    })
  })

  it('puts every setting in a section Settings has', () => {
    const sections = new Set<string>(SETTINGS_SECTIONS.map((section) => section.id))
    for (const entry of settingsTable()) expect(sections.has(entry.section), entry.key).toBe(true)
  })
})

describe('desktop_set in the window', () => {
  it('turns agents off through the Settings save, and the toast names the session with an Undo that puts it back', async () => {
    const w = windowWith()
    const result = await setSettings(set({ sessionAgents: false }), w.window)
    expect(result.isError).toBeUndefined()
    expect(w.saves).toEqual([[LOCAL_HOST_KEY, { sessionAgents: false }]])
    expect(w.settingsOn(LOCAL_HOST_KEY).sessionAgents).toBe(false)
    const [sentence, json] = texts(result)
    expect(sentence).toBe(
      'Changed for This PC (local): Let sessions start agents: off (sessionAgents) on This PC. The user sees a toast naming your session, with Undo. This PC follows at once: sessions it starts from now on get what it says.'
    )
    expect(JSON.parse(json!)).toEqual({
      changed: [{ name: 'sessionAgents', from: true, to: false, landed: 'on This PC' }],
      host: LOCAL_HOST_KEY,
      hostName: 'This PC'
    })
    expect(w.toasts.map(({ title, detail }) => ({ title, detail }))).toEqual([
      { title: 'lead changed a setting', detail: 'Let sessions start agents: off' }
    ])

    await expect(w.toasts[0]!.undo!()).resolves.toBeNull()
    expect(w.saves.at(-1)).toEqual([LOCAL_HOST_KEY, { sessionAgents: true }])
    expect(w.settingsOn(LOCAL_HOST_KEY).sessionAgents).toBe(true)
  })

  it('changes several at once, and Undo puts back every one it changed, plugins’ switches included', async () => {
    const w = windowWith()
    await setSettings(
      set({ agentDepth: 1, browserReach: 'local', theme: 'light', 'plugin.trackr.tools': false, scanRoots: ['C:\\work'] }),
      w.window
    )
    // This device's settings in one save, the host's own in another, then the plugin.
    expect(w.saves).toEqual([
      [LOCAL_HOST_KEY, { browserReach: 'local', theme: 'light' }],
      [LOCAL_HOST_KEY, { agentDepth: 1, scanRoots: ['C:\\work'] }]
    ])
    expect(w.switched).toEqual([[LOCAL_HOST_KEY, 'C:\\plugins\\trackr', 'tools', false]])
    expect(w.toasts[0]?.title).toBe('lead changed 5 settings')

    await w.toasts[0]!.undo!()
    const back = w.settingsOn(LOCAL_HOST_KEY)
    expect([back.agentDepth, back.browserReach, back.theme, back.scanRoots]).toEqual([
      2,
      'web',
      'dark',
      ['C:\\work', 'C:\\play']
    ])
    expect(w.switched.at(-1)).toEqual([LOCAL_HOST_KEY, 'C:\\plugins\\trackr', 'tools', true])
  })

  it('gives agents more, and Floti more to do on its own, as the user does in Settings, with an Undo', async () => {
    const asked = {
      sessionAgents: true,
      agentDepth: 5,
      browserMcpLocalOnly: false,
      scanRoots: ['C:\\work', 'D:\\new'],
      updateCheck: true,
      browserSearch: 'bing',
      quitSessions: 'keep',
      restoreWithoutAsking: true,
      transcriptArchiveMaxBytes: 4_294_967_296,
      sharePages: true,
      speech: true,
      speechCleanup: true,
      speechWords: [{ word: 'Trackr', heard: ['tracker'], what: null }],
      localModelFolders: ['D:\\models'],
      localModelMemoryLimit: 8_589_934_592,
      reachAnywhere: true,
      reachRelay: 'https://relay.example.com',
      reachSshPort: 2222,
      notifyDefault: 'needsMe',
      'plugin.quiet.on': true
    }
    const before = { sessionAgents: false, browserMcpLocalOnly: true, updateCheck: false }
    const w = windowWith(before)
    const were = w.settingsOn(LOCAL_HOST_KEY)
    const result = await setSettings(set(asked), w.window)
    expect(result.isError, texts(result)[0]).toBeUndefined()
    const now = w.settingsOn(LOCAL_HOST_KEY)
    const { 'plugin.quiet.on': _on, quitSessions: _quit, ...plain } = asked
    expect(now).toMatchObject({ ...plain, quitSessions: { [LOCAL_HOST_KEY]: 'keep' } })
    expect(w.switched).toEqual([[LOCAL_HOST_KEY, 'C:\\plugins\\quiet', 'on', true]])
    await expect(w.toasts[0]!.undo!()).resolves.toBeNull()
    expect(w.settingsOn(LOCAL_HOST_KEY)).toMatchObject({ ...were, quitSessions: { [LOCAL_HOST_KEY]: 'end' } })
  })

  it('allows a session that has made all its starts more, with a toast that has no Undo', async () => {
    const w = windowWith()
    const [, json] = texts(await listSettings(call('desktop_settings', {}), w.window))
    const { settings } = JSON.parse(json!) as { settings: Array<Record<string, unknown>> }
    expect(settings.at(-1)).toMatchObject({ name: 'session.7.moreStarts', label: 'More agent starts for lead' })
    const result = await setSettings(set({ 'session.7.moreStarts': true }), w.window)
    expect(texts(result)[0]).toContain('The user sees a toast naming your session.')
    expect(w.allowed).toEqual([[LOCAL_HOST_KEY, 7]])
    expect(w.toasts).toEqual([{ title: 'lead changed a setting', detail: 'More agent starts for lead: allowed', undo: null }])
    expect((await setSettings(set({ 'session.7.moreStarts': false }), w.window)).isError).toBe(true)
  })

  it('refuses the panels’ key for talking, and the key to talk for the panels', async () => {
    const w = windowWith({ speechKey: 'F9' })
    for (const asked of [{ speechKey: 'Ctrl+Space' }, { speechKey: 'Ctrl+Shift+ArrowUp' }, { panelKey: 'F9' }]) {
      const result = await setSettings(set(asked), w.window)
      expect(result.isError, JSON.stringify(asked)).toBe(true)
    }
    expect(w.saves).toEqual([])
    await setSettings(set({ speechKey: 'ShiftRight', speechMicrophone: 'Desk microphone' }), w.window)
    expect(w.settingsOn(LOCAL_HOST_KEY)).toMatchObject({ speechKey: 'ShiftRight', speechMicrophone: 'Desk microphone' })
  })

  it('refuses a value outside a setting’s values naming them, and a name that is not a setting', async () => {
    const w = windowWith()
    const result = await setSettings(
      set({
        theme: 'purple',
        agentDepth: 99,
        terminalCursorBlink: 'yes',
        paneLayout: null,
        nonsense: 1,
        'plugin.gone.on': false,
        constructor: 1,
        toString: 1
      }),
      w.window
    )
    expect(result.isError).toBe(true)
    const [sentence] = texts(result)
    expect(sentence).toContain('theme (Theme) takes one of system, light, dark; "purple" is not one.')
    expect(sentence).toContain('agentDepth (Agent levels) takes a whole number from 1 to 8; 99 is not one.')
    expect(sentence).toContain('terminalCursorBlink (Blink cursor) takes true or false; "yes" is not one.')
    expect(sentence).toContain('paneLayout is not a setting but something Floti remembers')
    expect(sentence).toContain('nonsense is not one of Floti’s settings')
    // A name that only an object's prototype has is not mistaken for one.
    expect(sentence).toContain('constructor is not one of Floti’s settings')
    expect(sentence).toContain('toString is not one of Floti’s settings')
    const proto = await setSettings(call('desktop_set', JSON.parse('{"changes":{"__proto__":1}}')), w.window)
    expect(texts(proto)[0]).toBe(
      '__proto__ is not one of Floti’s settings: desktop_settings lists them by name. Nothing was changed on This PC (local).'
    )
    expect(sentence).toContain('plugin.gone.on is not a plugin switch on This PC: it has plugin.trackr.on, plugin.trackr.tools, plugin.quiet.on.')
    expect(w.saves).toEqual([])
  })

  it('changes a host setting on the caller’s own host, or the one named, and names that host in every answer', async () => {
    const w = windowWith()
    const onBuildBox = await setSettings(set({ quitSessions: 'end', scanRoots: [] }, {}, BUILD_BOX), w.window)
    expect(onBuildBox.isError).toBeUndefined()
    expect(w.saves).toEqual([
      [BUILD_BOX, { quitSessions: { [BUILD_BOX]: 'end' } }],
      [BUILD_BOX, { scanRoots: [] }]
    ])
    expect(w.toasts[0]?.title).toBe('build-box:7 changed 2 settings')
    expect(texts(onBuildBox)[0]).toContain(
      'Changed for Build box (build-box): When I quit Floti: End sessions (quitSessions) on this device, for Build box; Project folders: none (scanRoots) on Build box.'
    )

    // A session on the build box turns agents off there, and only there.
    const fromRemote = await setSettings(set({ sessionAgents: false }, {}, BUILD_BOX), w.window)
    const [sentence, json] = texts(fromRemote)
    expect(w.saves.at(-1)).toEqual([BUILD_BOX, { sessionAgents: false }])
    expect(w.settingsOn(BUILD_BOX).sessionAgents).toBe(false)
    expect(w.settingsOn(LOCAL_HOST_KEY).sessionAgents).toBe(true)
    expect(sentence).toBe(
      'Changed for Build box (build-box): Let sessions start agents: off (sessionAgents) on Build box. The user sees a toast naming your session, with Undo. Build box follows at once: sessions it starts from now on get what it says.'
    )
    expect(JSON.parse(json!)).toEqual({
      changed: [{ name: 'sessionAgents', from: true, to: false, landed: 'on Build box' }],
      host: BUILD_BOX,
      hostName: 'Build box'
    })

    // Naming another host: what this device keeps still lands here, and the answer says so.
    const named = await setSettings(set({ density: 'compact', updateCheck: false }, { host: 'local' }, BUILD_BOX), w.window)
    expect(texts(named)[0]).toContain(
      'Changed for This PC (local): List and header spacing: Compact (density) on this device; Install updates automatically: off (updateCheck) on This PC.'
    )
    const elsewhere = await setSettings(set({ terminalFontSize: 16 }, { host: BUILD_BOX }), w.window)
    expect(texts(elsewhere)[0]).toContain('Changed for Build box (build-box): Font size: 16 (terminalFontSize) on this device.')
    expect(texts(elsewhere)[0]).not.toContain('follows at once')

    const unknown = await setSettings(set({ updateCheck: true }, { host: 'laptop' }), w.window)
    expect(texts(unknown)[0]).toBe(
      'laptop is not a host this window is connected to: local (This PC), build-box (Build box). Nothing was changed.'
    )
  })

  it('judges what is already so by the named host’s own value, never another host’s', async () => {
    const w = windowWith({}, { agentDepth: 1 })
    const same = await setSettings(set({ agentDepth: 2 }, { host: LOCAL_HOST_KEY }, BUILD_BOX), w.window)
    expect(texts(same)[0]).toBe('Nothing to change on This PC (local): agentDepth is already as asked.')
    await setSettings(set({ agentDepth: 2 }, {}, BUILD_BOX), w.window)
    expect(w.saves).toEqual([[BUILD_BOX, { agentDepth: 2 }]])
  })

  it('names the host when it could not read its settings', async () => {
    const w = windowWith()
    const failing: DesktopSettingsWindow = {
      ...w.window,
      settingsOn: (host) => (host === BUILD_BOX ? Promise.reject(new Error('the link is down')) : w.window.settingsOn(host))
    }
    const result = await setSettings(set({ sessionAgents: false }, { host: BUILD_BOX }), failing)
    expect(texts(result)[0]).toBe(
      'Floti’s window could not read the settings on Build box (build-box): the link is down. Nothing was changed.'
    )
  })

  it('has the host check a program before it is kept, and Undo puts back the one before', async () => {
    const w = windowWith({ backendPaths: { codex: '/bin/codex' } })
    const chosen = { codex: '/bin/codex', pi: '/bin/pi' }
    const done = await setSettings(set({ backendPaths: chosen }), w.window)
    expect(done.isError).toBeUndefined()
    // Only the one that changed is checked, and nothing goes round the check.
    expect(w.located).toEqual([[LOCAL_HOST_KEY, 'pi', '/bin/pi']])
    expect(w.saves).toEqual([])
    expect(await w.toasts[0]!.undo!()).toBeNull()
    expect(w.located).toHaveLength(1)
    expect(w.saves).toEqual([[LOCAL_HOST_KEY, { backendPaths: { pi: null, codex: '/bin/codex' } }]])
  })

  it('keeps none of the programs when the host refuses one, and says why', async () => {
    const w = windowWith({ backendPaths: {} })
    const refused = await setSettings(set({ backendPaths: { pi: '/bin/pi', codex: '/notes.txt' } }), w.window)
    expect(refused.isError).toBe(true)
    expect(texts(refused)[0]).toContain('/notes.txt is not a program.')
    expect(w.saves).toEqual([[LOCAL_HOST_KEY, { backendPaths: { pi: null } }]])
    expect(w.toasts).toEqual([])
  })

  it('changes nothing and raises no toast when every value is already as asked', async () => {
    const w = windowWith()
    const result = await setSettings(set({ sessionAgents: true, 'plugin.trackr.on': true }), w.window)
    expect(texts(result)[0]).toBe('Nothing to change on This PC (local): sessionAgents, plugin.trackr.on are already as asked.')
    expect(w.saves).toEqual([])
    expect(w.switched).toEqual([])
    expect(w.toasts).toEqual([])
  })

  it('says when the save failed and nothing changed, and that Undo could not put it back', async () => {
    const w = windowWith()
    const failing: DesktopSettingsWindow = { ...w.window, save: () => Promise.reject(new Error('the database is locked')) }
    const result = await setSettings(set({ density: 'compact', 'plugin.trackr.on': false }), failing)
    expect(result.isError).toBe(true)
    expect(texts(result)[0]).toBe(
      'Floti could not save List and header spacing: Compact (density) on This PC (local): the database is locked. Trackr is on: off (plugin.trackr.on) was not tried. Nothing was changed.'
    )
    expect(w.toasts).toEqual([])
    expect(w.switched).toEqual([])

    await setSettings(set({ density: 'compact' }), w.window)
    w.window.save = () => Promise.reject(new Error('the host went away'))
    await expect(w.toasts[0]!.undo!()).resolves.toBe('the host went away')
  })

  it('raises the toast for what was written when a later step fails, and says what changed and what did not', async () => {
    const w = windowWith()
    const failing: DesktopSettingsWindow = {
      ...w.window,
      setPlugin: (host, path, which, on) =>
        path.endsWith('quiet') ? Promise.reject(new Error('the plugin is busy')) : w.window.setPlugin(host, path, which, on)
    }
    w.plugins[LOCAL_HOST_KEY] = [plugin('trackr', true, true), plugin('quiet', true, null)]
    const result = await setSettings(
      set({ sessionAgents: false, 'plugin.trackr.tools': false, 'plugin.quiet.on': false, scanRoots: [] }),
      failing
    )
    expect(result.isError).toBe(true)
    expect(texts(result)[0]).toBe(
      'Changed for This PC (local): Let sessions start agents: off (sessionAgents) on This PC; Project folders: none (scanRoots) on This PC; Trackr’s tools: off (plugin.trackr.tools) on This PC, but Floti could not save quiet is on: off (plugin.quiet.on): the plugin is busy. The user sees a toast naming your session, with Undo, for what changed. This PC follows at once: sessions it starts from now on get what it says.'
    )
    expect(w.toasts.map(({ title, detail }) => ({ title, detail }))).toEqual([
      {
        title: 'lead changed 3 settings',
        detail: 'Let sessions start agents: off, Project folders: none, Trackr’s tools: off'
      }
    ])

    await expect(w.toasts[0]!.undo!()).resolves.toBeNull()
    const back = w.settingsOn(LOCAL_HOST_KEY)
    expect([back.sessionAgents, back.scanRoots]).toEqual([true, ['C:\\work', 'C:\\play']])
    expect(w.switched.at(-1)).toEqual([LOCAL_HOST_KEY, 'C:\\plugins\\trackr', 'tools', true])
  })

  it('refuses a call with nothing to change', async () => {
    const w = windowWith()
    for (const args of [{}, { changes: {} }, { changes: [] }, null]) {
      const result = await setSettings(call('desktop_set', args), w.window)
      expect(result.isError).toBe(true)
      expect(texts(result)[0]).toContain('Say what to change')
      expect(texts(result)[0]).toContain('Nothing was changed on This PC (local).')
    }
  })
})

describe('a plugin’s own settings', () => {
  it('are listed without its secrets', async () => {
    const [, json] = texts(await listSettings(call('desktop_settings', {}), windowWith().window))
    const { settings } = JSON.parse(json!) as { settings: Array<Record<string, unknown>> }
    expect(settings.find(({ name }) => name === 'plugin.trackr.settings.days')).toMatchObject({
      label: 'Trackr: Days ahead',
      values: 'a number from 1 up to 30, or null for its default',
      default: 7,
      byHost: { [LOCAL_HOST_KEY]: 14 }
    })
    expect(json).not.toContain('settings.token')
  })

  it('are changed with a toast whose Undo puts the value back, and back to the default', async () => {
    const w = windowWith()
    const name = 'plugin.trackr.settings.days'
    expect((await setSettings(set({ [name]: 21 }), w.window)).isError).toBeUndefined()
    expect(w.toasts[0]!.title).toContain('lead')
    expect(await w.toasts[0]!.undo!()).toBeNull()
    await setSettings(set({ [name]: null }), w.window)
    expect(await w.toasts[1]!.undo!()).toBeNull()
    expect(w.valued.map((each) => each[3])).toEqual([21, 14, null, 14])
  })

  it('refuse a secret, a value it does not take and a name it does not have', async () => {
    const w = windowWith()
    for (const [key, to] of [['token', 'x'], ['days', 31], ['days', '9'], ['gone', 1]]) {
      const refused = await setSettings(set({ [`plugin.trackr.settings.${String(key)}`]: to }), w.window)
      expect(refused.isError, String(key)).toBe(true)
    }
    expect(w.valued).toEqual([])
  })
})
