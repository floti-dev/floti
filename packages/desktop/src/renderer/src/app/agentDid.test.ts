import { act, renderHook } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type * as P from '../../../shared/host/protocol'
import { profileFromHost } from '../../../shared/host/records'
import { type AgentDidWindow, showAgentDid } from './agentDid'
import { useAgentToast } from './agents/useAgentToast'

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
    profiles: vi.fn(() => Promise.resolve([])),
    saveProfile: vi.fn(() => Promise.resolve(null)),
    restoreProfile: vi.fn(() => Promise.resolve(null)),
    deleteProfile: vi.fn(() => Promise.resolve(null)),
    restoreArtifact: vi.fn(() => Promise.resolve(null)),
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
  it.each(['started', 'resumed'])('says a session was %s, and leads to it on its host', async (did) => {
    const window = shown()
    await showAgentDid(told({ did, session: 12 }), window)
    const [title, , act, , action] = window.raise.mock.calls[0]!
    expect(title).toBe(`buildbox 7 ${did} a session`)
    expect(action).toBe('Show')
    expect(await act()).toBeNull()
    expect(window.show).toHaveBeenCalledWith(HOST, 12)
  })

  it('says a session was renamed, and Undo gives it back the name it had, or none', async () => {
    for (const before of ['Billing', null]) {
      const window = shown()
      await showAgentDid(told({ did: 'renamed', conversation: 'c', name: 'Exports', before }), window)
      const [title, detail, act, , action] = window.raise.mock.calls[0]!
      expect([title, detail, action]).toEqual(['buildbox 7 renamed a session', 'It is now "Exports".', undefined])
      expect(await act()).toBeNull()
      expect(window.isNamed).toHaveBeenCalledWith(HOST, 'c', 'Exports')
      expect(window.rename).toHaveBeenCalledWith(HOST, 'c', before)
    }
  })

  it('leaves the name of a session renamed since, or one whose name its host cannot say, and says so', async () => {
    const undone = async (isNamed: AgentDidWindow['isNamed']): Promise<string | null> => {
      const window = { ...shown(), isNamed }
      await showAgentDid(told({ did: 'renamed', conversation: 'c', name: 'Exports', before: 'Billing' }), window)
      const why = await window.raise.mock.calls[0]![2]()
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
      expect(await undo()).toBeNull()
      if (before === null) expect(window.deleteProfile).toHaveBeenCalledWith(HOST, 4)
      else expect(window.saveProfile).toHaveBeenCalledWith(HOST, 4, expect.objectContaining({ name: 'Old', pinnedOrder: 5 }))
    }

    const window = { ...shown(), profiles: () => Promise.resolve([profileFromHost(profile({ updatedAt: '3' }))]) }
    await showAgentDid(told({ did: 'profileSaved', profile: saved, before: null }), window)
    expect(await window.raise.mock.calls[0]![2]()).toContain('changed since')
    expect(window.deleteProfile).not.toHaveBeenCalled()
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
    for (const [, , act] of window.raise.mock.calls) expect(await act()).toBeNull()
    expect(window.restoreProfile).toHaveBeenCalledWith(HOST, profileFromHost(profile({ pinnedOrder: 1 })))
    expect(window.restoreArtifact).toHaveBeenCalledWith(HOST, 'a1')
    expect(window.openProject).toHaveBeenCalledWith(HOST, '/work/new')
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
