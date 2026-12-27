import type { ArtifactLink, KeptArtifact, SharePhase, SharesStatus } from '@floti/core/types'
import { expect, it, vi } from 'vitest'
import { isPublic, publicTitles } from './ArtifactShare'

vi.mock('./bridge', () => ({ bridgeFor: vi.fn() }))

it('takes an artifact as public from when its link is asked for until it is stopped, up or not', () => {
  const link = (phase: SharePhase): ArtifactLink => ({ phase, address: null, problem: null, allowAt: null, settling: false })
  const status = (tailnet: ArtifactLink | null, open: ArtifactLink | null): SharesStatus => ({
    on: true,
    problem: null,
    servers: [],
    artifacts: [{ artifact: 'ab12', tailnet, public: open }]
  })
  for (const phase of ['starting', 'shared', 'failed'] as const) expect(isPublic(status(null, link(phase)), 'ab12')).toBe(true)
  // One that could not be made is no link.
  expect(isPublic(status(null, link('private')), 'ab12')).toBe(false)
  expect(isPublic(status(link('shared'), null), 'ab12')).toBe(false)
  expect(isPublic(status(null, link('shared')), 'other')).toBe(false)
  expect(isPublic(undefined, 'ab12')).toBe(false)
})

it('names the public artifacts a session made, also under a number it had before', () => {
  const link: ArtifactLink = { phase: 'shared', address: null, problem: null, allowAt: null, settling: false }
  const status: SharesStatus = { on: true, problem: null, servers: [], artifacts: ['a', 'b', 'c'].map((artifact) => ({ artifact, tailnet: null, public: link })) }
  const kept = [
    { id: 'a', title: 'Costs', session: 1 },
    { id: 'b', title: 'Times', session: 9, thread: 't1' },
    { id: 'c', title: 'Another’s', session: 2, thread: 't2' },
    { id: 'd', title: 'Not public', session: 1 }
  ] as KeptArtifact[]
  expect(publicTitles(status, kept, { id: 1, thread: 't1' })).toEqual(['Costs', 'Times'])
  expect(publicTitles(undefined, kept, { id: 1 })).toEqual([])
})
