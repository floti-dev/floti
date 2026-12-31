import { act, renderHook } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type { HostConnection } from '../../../shared/host/client'
import type * as P from '../../../shared/host/protocol'
import { profileFromHost } from '../../../shared/host/records'
import { type AgentDidWindow, restorePlugin, showAgentDid, undoLocalModels } from './agentDid'
import { useAgentToast } from './agents/useAgentToast'
import { bridge } from './bridge.testkit'

vi.mock('./bridge', () => import('./bridge.testkit'))

const HOST = 'buildbox'

/** A profile as the host sends it. */
const profile = (more: Partial<P.Profile> = {}): P.Profile => ({
  id: 4,
  name: 'Review',
  root: '/work',
  overlays: [],
  access: [],
  models: {},
  efforts: {},
  permissionMode: null,
  agent: null,
  mcp: [],
  openingPrompt: null,
  pinnedOrder: null,
  createdAt: '1',
  updatedAt: '1',
  ...more
} as P.Profile)

function shown(): AgentDidWindow & { raise: ReturnType<typeof vi.fn<AgentDidWindow['raise']>> } {
  return {
    sessionName: (host, id) => `${host} ${String(id)}`,
    show: vi.fn(),
    isNamed: vi.fn(() => Promise.resolve(true)),
    rename: vi.fn(() => Promise.resolve(null)),
    choices: vi.fn(() => Promise.resolve({ label: 'Exports', notify: 'off' as const })),
    renameRunning: vi.fn(() => Promise.resolve(null)),
    setNotify: vi.fn(() => Promise.resolve(null)),
    resume: vi.fn(() => Promise.resolve(null)),
    removePlugin: vi.fn(() => Promise.resolve(null)),
    restorePlugin: vi.fn(() => Promise.resolve(null)),
    profiles: vi.fn(() => Promise.resolve([])),
    saveProfile: vi.fn(() => Promise.resolve(null)),
    restoreProfile: vi.fn(() => Promise.resolve(null)),
    deleteProfile: vi.fn(() => Promise.resolve(null)),
    restoreArtifact: vi.fn(() => Promise.resolve(null)),
    undoPi: vi.fn(() => Promise.resolve(null)),
    undoLocalModels: vi.fn(() => Promise.resolve(null)),
    openProject: vi.fn(),
    raise: vi.fn<AgentDidWindow['raise']>()
  }
}

const told = (args: unknown): Parameters<typeof showAgentDid>[0] => ({
  host: HOST,
  session: 7,
  tool: 'agent_did',
  arguments: args
})

describe('what an agent did for the user', () => {
  it('names the session that restarted Floti, with nothing to undo', async () => {
    const window = shown()
    await showAgentDid(told({ did: 'restarted' }), window)
    expect(window.raise).toHaveBeenCalledWith('buildbox 7 restarted Floti', null, null)
  })

  it.each(['started', 'resumed'])('says a session was %s, and leads to it on its host', async (did) => {
    const window = shown()
    await showAgentDid(told({ did, session: 12 }), window)
    const [title, , act, , action] = window.raise.mock.calls[0]!
    expect(title).toBe(`buildbox 7 ${did} a session`)
    expect(action).toBe('Show')
    expect(await act!()).toBeNull()
    expect(window.show).toHaveBeenCalledWith(HOST, 12)
  })

  it('says a session was renamed, and Undo gives it back the name it had, or none', async () => {
    for (const before of ['Billing', null]) {
      const window = shown()
      await showAgentDid(told({ did: 'renamed', conversation: 'c', name: 'Exports', before }), window)
      const [title, detail, act, , action] = window.raise.mock.calls[0]!
      expect([title, detail, action]).toEqual(['buildbox 7 renamed a session', 'It is now "Exports".', undefined])
      expect(await act!()).toBeNull()
      expect(window.isNamed).toHaveBeenCalledWith(HOST, 'c', 'Exports')
      expect(window.rename).toHaveBeenCalledWith(HOST, 'c', before)
    }
  })

  it('leaves the name of a session renamed since, or one whose name its host cannot say, and says so', async () => {
    const undone = async (isNamed: AgentDidWindow['isNamed']): Promise<string | null> => {
      const window = { ...shown(), isNamed }
      await showAgentDid(told({ did: 'renamed', conversation: 'c', name: 'Exports', before: 'Billing' }), window)
      const why = await window.raise.mock.calls[0]![2]!()
      expect(window.rename).not.toHaveBeenCalled()
      return why
    }
    expect(await undone(() => Promise.resolve(false))).toContain('renamed since')
    expect(await undone(() => Promise.reject(new Error('The host is away.')))).toContain('The host is away.')
  })

  it('says a profile was made or changed, and Undo deletes it or puts it back, unless it was changed since', async () => {
    const saved = profile({ name: 'Review', updatedAt: '2' })
    for (const [before, title] of [
      [null, 'made'],
      [profile({ name: 'Old', updatedAt: '1', pinnedOrder: 2 }), 'changed']
    ] as const) {
      const window = { ...shown(), profiles: () => Promise.resolve([profileFromHost({ ...saved, pinnedOrder: 5 })]) }
      await showAgentDid(told({ did: 'profileSaved', profile: saved, before }), window)
      const [says, detail, undo] = window.raise.mock.calls[0]!
      expect([says, detail]).toEqual([`buildbox 7 ${title} a profile`, 'Review'])
      expect(await undo!()).toBeNull()
      if (before === null) expect(window.deleteProfile).toHaveBeenCalledWith(HOST, 4)
      else expect(window.saveProfile).toHaveBeenCalledWith(HOST, 4, expect.objectContaining({ name: 'Old', pinnedOrder: 5 }))
    }

    const window = { ...shown(), profiles: () => Promise.resolve([profileFromHost(profile({ updatedAt: '3' }))]) }
    await showAgentDid(told({ did: 'profileSaved', profile: saved, before: null }), window)
    expect(await window.raise.mock.calls[0]![2]!()).toContain('changed since')
    expect(window.deleteProfile).not.toHaveBeenCalled()
  })

  it('says what was done to a running session, names both, and its button undoes it or leads there', async () => {
    const window = shown()
    for (const did of [
      { did: 'renamedRunning', session: 12, name: 'Exports', before: 'Billing' },
      { did: 'notifySet', session: 12, name: 'Billing', level: 'off', before: null },
      { did: 'ended', session: 12, name: 'Billing', conversation: 'c', agent: 'codex' },
      { did: 'turnStopped', session: 12, name: 'Billing' },
      { did: 'ended', session: 13, name: 'Script', conversation: null, agent: null },
      { did: 'backgroundEnded', name: 'Nightly' }
    ])
      await showAgentDid(told(did), window)
    expect(window.raise.mock.calls.map(([title, detail, act, , action]) => [title, detail, act === null ? null : action])).toEqual([
      ['buildbox 7 renamed a session', 'It is now "Exports".', undefined],
      ['buildbox 7 set notifications', 'Billing: Off', undefined],
      ['buildbox 7 ended a session', 'Billing', 'Resume'],
      ['buildbox 7 stopped a session’s turn', 'Billing', 'Show'],
      ['buildbox 7 ended a session', 'Script', null],
      ['buildbox 7 ended a background session', 'Nightly', null]
    ])
    for (const [, , act] of window.raise.mock.calls) if (act !== null) expect(await act()).toBeNull()
    expect(window.renameRunning).toHaveBeenCalledWith(HOST, 12, 'Billing')
    expect(window.setNotify).toHaveBeenCalledWith(HOST, 12, null)
    expect(window.resume).toHaveBeenCalledWith(HOST, 12, 'c', 'codex')
    expect(window.show).toHaveBeenCalledWith(HOST, 12)
  })

  it('leaves what the user chose for a running session since', async () => {
    const window = { ...shown(), choices: () => Promise.resolve({ label: 'Mine', notify: 'every' as const }) }
    await showAgentDid(told({ did: 'renamedRunning', session: 12, name: 'Exports', before: null }), window)
    await showAgentDid(told({ did: 'notifySet', session: 12, name: 'Billing', level: 'off', before: null }), window)
    for (const [, , act] of window.raise.mock.calls) expect(await act!()).toContain('since')
    expect(window.renameRunning).not.toHaveBeenCalled()
    expect(window.setNotify).not.toHaveBeenCalled()
  })

  it('says a plugin was added or removed, and Undo removes it or adds it again', async () => {
    const window = shown()
    const plugin = { path: '/p', name: 'Trackr' }
    await showAgentDid(told({ did: 'pluginAdded', ...plugin }), window)
    await showAgentDid(told({ did: 'pluginRemoved', plugin, tools: false }), window)
    expect(window.raise.mock.calls.map(([title, detail]) => [title, detail])).toEqual([
      ['buildbox 7 added a plugin', 'Trackr'],
      ['buildbox 7 removed a plugin', 'Trackr']
    ])
    for (const [, , act] of window.raise.mock.calls) expect(await act!()).toBeNull()
    expect(window.removePlugin).toHaveBeenCalledWith(HOST, '/p')
    expect(window.restorePlugin).toHaveBeenCalledWith(HOST, plugin, false)
  })

  it.each([true, false])('adds a removed plugin again switched off, with its settings and tools, and on last where it was on: %s', async (enabled) => {
    bridge.reset()
    bridge.answer('plugins:add', () => ({ path: '/p', error: null, plugins: [] }))
    const done: string[] = []
    for (const channel of ['plugins:setSetting', 'plugins:setEnabled'] as const)
      bridge.answer(channel, () => {
        done.push(channel)
        return []
      })
    const plugin = {
      path: '/p',
      id: 'trackr',
      enabled,
      // One that did not load has no tools of its own to say.
      agent: null,
      settings: [
        { type: 'number', key: 'days', default: 7 },
        { type: 'toggle', key: 'wide', default: true }
      ],
      settingValues: { days: 14, wide: true }
    } as unknown as P.PluginInfo
    expect(await restorePlugin(bridge, plugin, false)).toBeNull()
    expect(bridge.invoked('plugins:add')).toEqual([{ path: '/p', enabled: false, toolsEnabled: false }])
    expect(bridge.invoked('plugins:setSetting')).toEqual([{ plugin: 'trackr', key: 'days', value: 14 }])
    expect(done).toEqual(enabled ? ['plugins:setSetting', 'plugins:setEnabled'] : ['plugins:setSetting'])
    expect(bridge.invoked('plugins:setEnabled')).toEqual(enabled ? [{ path: '/p', enabled: true }] : [])
  })

  it('says what was deleted and Undo brings it back, and leads to a workspace that was made', async () => {
    const window = shown()
    await showAgentDid(told({ did: 'profileDeleted', profile: profile({ pinnedOrder: 1 }) }), window)
    await showAgentDid(told({ did: 'artifactDeleted', artifact: 'a1', title: 'Plan' }), window)
    await showAgentDid(told({ did: 'workspaceMade', path: '/work/new' }), window)
    expect(window.raise.mock.calls.map(([title, detail, , , action]) => [title, detail, action])).toEqual([
      ['buildbox 7 deleted a profile', 'Review', undefined],
      ['buildbox 7 deleted an artifact', 'Plan', undefined],
      ['buildbox 7 made a workspace', '/work/new', 'Show']
    ])
    for (const [, , act] of window.raise.mock.calls) expect(await act!()).toBeNull()
    expect(window.restoreProfile).toHaveBeenCalledWith(HOST, profileFromHost(profile({ pinnedOrder: 1 })))
    expect(window.restoreArtifact).toHaveBeenCalledWith(HOST, 'a1')
    expect(window.openProject).toHaveBeenCalledWith(HOST, '/work/new')
  })

  it('says what of Pi was changed, with an Undo only where its host can undo it', async () => {
    const window = shown()
    await showAgentDid(told({ did: 'piChanged', what: 'Set mcp off', undo: 3 }), window)
    await showAgentDid(told({ did: 'piChanged', what: 'Updated its packages', undo: null }), window)
    const [[title, detail, undo], [, , none]] = window.raise.mock.calls as [Parameters<AgentDidWindow['raise']>, Parameters<AgentDidWindow['raise']>]
    expect([title, detail, none]).toEqual(['buildbox 7 changed Pi', 'Set mcp off', null])
    expect(await undo!()).toBeNull()
    expect(window.undoPi).toHaveBeenCalledExactlyOnceWith(HOST, 3)
  })

  it('says what of the local models was changed, with an Undo where there is one', async () => {
    const window = shown()
    const undo = { do: 'removeFolder', path: '/models' }
    await showAgentDid(told({ did: 'localModelsChanged', what: 'Added the model folder /models', undo }), window)
    await showAgentDid(told({ did: 'localModelsChanged', what: 'Unloaded One', undo: null }), window)
    const [[title, detail, act], [, , none]] = window.raise.mock.calls as [Parameters<AgentDidWindow['raise']>, Parameters<AgentDidWindow['raise']>]
    expect([title, detail, none]).toEqual(['buildbox 7 changed local models', 'Added the model folder /models', null])
    expect(await act!()).toBeNull()
    expect(window.undoLocalModels).toHaveBeenCalledExactlyOnceWith(HOST, undo)

    const server = { do: 'removeServer', address: 'http://a:1' }
    await showAgentDid(told({ did: 'localModelsChanged', what: 'Added the model server http://a:1', undo: server }), window)
    await (window.raise.mock.calls[2] as Parameters<AgentDidWindow['raise']>)[2]!()
    expect(window.undoLocalModels).toHaveBeenLastCalledWith(HOST, server)
  })

  it('undoes a change of the local models as they are now, and says why it could not', async () => {
    const asked: unknown[] = []
    const request = (channel: string, payload: unknown): Promise<unknown> => {
      asked.push([channel, payload])
      if (channel === 'localModels:stopDownload') return Promise.reject(new Error('The host is stopping.'))
      return Promise.resolve(channel === 'settings:read' ? { localModelFolders: ['/models', '/later'], localModelServers: ['http://a:1'] } : null)
    }
    const host = Promise.resolve({ request } as unknown as HostConnection)
    expect(await undoLocalModels(host, { do: 'removeFolder', path: '/models' })).toBeNull()
    expect(await undoLocalModels(host, { do: 'addServer', address: 'http://b:2' })).toBeNull()
    expect(await undoLocalModels(host, { do: 'options', id: 'one', options: null })).toBeNull()
    expect(await undoLocalModels(host, { do: 'stopDownload' })).toContain('The host is stopping.')
    expect(asked).toEqual([
      ['settings:read', null],
      ['settings:write', { localModelFolders: ['/later'] }],
      ['settings:read', null],
      ['settings:write', { localModelServers: ['http://a:1', 'http://b:2'] }],
      ['localModels:setOptions', { id: 'one', options: null }],
      ['localModels:stopDownload', null]
    ])
  })

  it('keeps the Undo of a deletion when another follows it', async () => {
    const { result } = renderHook(() => useAgentToast())
    const window = { ...shown(), raise: vi.fn(result.current.raise) }
    for (const [artifact, title] of [['a1', 'Plan'], ['a2', 'Report']])
      await act(async () => void (await showAgentDid(told({ did: 'artifactDeleted', artifact, title }), window)))
    expect(result.current.toasts.map(({ detail }) => detail)).toEqual(['Plan', 'Report'])

    await act(() => result.current.runUndo(result.current.toasts[0]!.key))
    expect(window.restoreArtifact).toHaveBeenCalledExactlyOnceWith(HOST, 'a1')
    expect(result.current.toasts.map(({ detail }) => detail)).toEqual(['Report'])
  })

  it('shows nothing for what it does not know', async () => {
    const window = shown()
    for (const args of [null, {}, { did: 'started' }, { did: 'closed', session: 1 }])
      expect((await showAgentDid(told(args), window)).isError).toBe(true)
    expect(window.raise).not.toHaveBeenCalled()
  })
})
