import { expect, it } from 'vitest'
import type { Share, SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostSession } from '../runtime/types'
import { linkTo, serversOf, wordOf } from './shares'

const share = (session: number, port: number, phase: Share['phase'], address: string | null = null): Share => ({
  source: { kind: 'sessionPort', session, port },
  scope: 'tailnet',
  phase,
  address,
  askedBy: null
})

it('finds the servers of a session and of those under it, by port, without a debugger’s or another kind', () => {
  const sessions = [
    { id: 1, parentId: null },
    { id: 2, parentId: 1 },
    { id: 3, parentId: 2 },
    { id: 4, parentId: null }
  ] as HostSession[]
  const link = 'https://computer.example.ts.net:5173'
  const later = { ...share(1, 1, 'shared'), source: { kind: 'storedPage', session: 1 } } as unknown as Share
  const state: SharesState = {
    on: true,
    problem: null,
    shares: [share(3, 8080, 'private'), share(1, 5173, 'shared', link), share(1, 9229, 'debugger'), share(4, 80, 'shared'), later]
  }
  expect(serversOf(state, sessions, 1)).toEqual([
    { session: 1, port: 5173, phase: 'shared', address: link },
    { session: 3, port: 8080, phase: 'private', address: null }
  ])
  expect(serversOf(state, sessions, 3).map(({ port }) => port)).toEqual([8080])
  expect(serversOf(null, sessions, 1)).toEqual([])
})

it('says that a server is public, whatever its link on the tailnet is', () => {
  const link = { phase: 'shared', address: 'https://a', askedBy: 'agent', problem: null, allowAt: null, settling: false } as const
  const server = { session: 1, port: 80, phase: 'stopped', address: null } as const
  expect(wordOf({ ...server, public: link })).toBe('Public')
  expect(wordOf({ ...server, public: { ...link, phase: 'starting', address: null } })).toBe('Not shared')
  expect(wordOf(server)).toBe('Not shared')
})

it('opens a page of the computer’s own only by the link its server is shared with', () => {
  const link = 'https://computer.example.ts.net:5173'
  const state: SharesState = { on: true, problem: null, shares: [share(1, 5173, 'shared', link), share(1, 80, 'private')] }
  expect(linkTo(state, 'http://localhost:5173/a?b=c')).toBe(`${link}/a?b=c`)
  expect(linkTo(state, 'http://localhost/')).toBeNull()
  expect(linkTo(state, 'https://example.com:5173/')).toBeNull()
  expect(linkTo(null, 'http://localhost:5173/')).toBeNull()
})
