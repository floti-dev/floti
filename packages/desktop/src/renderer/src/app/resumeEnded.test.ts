import { describe, expect, it, vi } from 'vitest'
import type { SessionRecord } from '@floti/core'
import { LOCAL_HOST_KEY, PLAIN_BACKEND } from '@floti/core/types'
import { endedConversation, goOnInPlace, rowsLeft, wentOnAs } from './resumeEnded'

const ended = (more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id: 3, status: 'exited', exitCode: 3, claudeSessionId: 'c1', backend: 'claude-code', ...more }) as SessionRecord

describe('the conversation an ended session is resumed by', () => {
  it('is there however it ended, with the agent it was started as', () => {
    expect(endedConversation(ended())).toEqual({ id: 'c1', agent: undefined })
    expect(endedConversation(ended({ exitCode: 0, agent: 'reviewer' }))).toEqual({ id: 'c1', agent: 'reviewer' })
    expect(endedConversation(ended({ stopped: true, endedBy: 'person' }))).not.toBeNull()
  })

  it.each<[string, Partial<SessionRecord>]>([
    ['runs', { status: 'running' }],
    ['was lost with its host', { status: 'lost' }],
    ['has no conversation', { claudeSessionId: null }],
    ['is a command', { command: 'pnpm test' }],
    ['is a plain terminal', { backend: PLAIN_BACKEND }]
  ])('is not there for one that %s', (_, more) => {
    expect(endedConversation(ended(more))).toBeNull()
  })
})

it('takes the place of every row its session ended in, and of the commands it had', () => {
  const rows = [
    ended({ id: 1, status: 'lost', thread: 'a' }),
    ended({ id: 2, status: 'exited', thread: 'a' }),
    ended({ id: 3, status: 'lost', thread: 'b' }),
    ended({ id: 4, status: 'lost', command: 'pnpm dev', parentId: 1 }),
    ended({ id: 5, status: 'running', command: 'pnpm dev', parentId: 1 }),
    ended({ id: 6, status: 'lost' }),
    ended({ id: 9, status: 'running', thread: 'a' })
  ]
  const pairs = wentOnAs(rows)
  expect([...pairs]).toEqual([[1, 9], [2, 9]])
  expect([...rowsLeft(rows, pairs)]).toEqual([1, 2, 4])
})

describe('a resumed session', () => {
  const steps = (isHeld: boolean) => ({ adopt: vi.fn(), isHeld, replace: vi.fn(), show: vi.fn(), close: vi.fn(() => Promise.resolve(true)) })
  const resumed = ended({ id: 9, status: 'running' })

  it('is in the place of the one it goes on from, which is forgotten after that', () => {
    const did = steps(true)
    goOnInPlace(LOCAL_HOST_KEY, 3, resumed, did)
    expect(did.adopt).toHaveBeenCalledWith(resumed)
    expect(did.replace).toHaveBeenCalledWith(new Map([[3, 9]]), LOCAL_HOST_KEY)
    expect(did.show).not.toHaveBeenCalled()
    expect(did.close.mock.invocationCallOrder[0]).toBeGreaterThan(did.replace.mock.invocationCallOrder[0]!)
  })

  it('is shown on its own where the ended one was closed meanwhile', () => {
    const did = steps(false)
    goOnInPlace('build-box', 3, resumed, did)
    expect(did.show).toHaveBeenCalledWith({ kind: 'session', id: 9, host: 'build-box' })
  })
})
