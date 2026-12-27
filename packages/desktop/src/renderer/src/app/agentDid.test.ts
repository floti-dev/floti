import { describe, expect, it, vi } from 'vitest'
import { type AgentDidWindow, showAgentDid } from './agentDid'

const HOST = 'buildbox'

function shown(): AgentDidWindow & { raise: ReturnType<typeof vi.fn<AgentDidWindow['raise']>> } {
  return {
    sessionName: (host, id) => `${host} ${String(id)}`,
    show: vi.fn(),
    isNamed: vi.fn(() => Promise.resolve(true)),
    rename: vi.fn(() => Promise.resolve(null)),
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

  it('shows nothing for what it does not know', async () => {
    const window = shown()
    for (const args of [null, {}, { did: 'started' }, { did: 'closed', session: 1 }])
      expect((await showAgentDid(told(args), window)).isError).toBe(true)
    expect(window.raise).not.toHaveBeenCalled()
  })
})
