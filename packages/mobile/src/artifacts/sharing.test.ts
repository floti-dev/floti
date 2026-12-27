import { expect, it } from 'vitest'
import type { ArtifactShareLink, SharePhase, SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { isPublic, saysOf } from './sharing'

const link = (phase: SharePhase, problem: string | null = null): ArtifactShareLink => ({
  phase,
  address: null,
  askedBy: 'agent',
  problem,
  allowAt: null,
  settling: false
})
const state = (open: ArtifactShareLink | null): SharesState => ({
  on: true,
  problem: null,
  shares: [],
  artifacts: [{ artifact: 'ab12', tailnet: link('shared'), public: open }]
})

it('takes an artifact as public from when its link is asked for until it is stopped, up or not', () => {
  for (const phase of ['starting', 'shared', 'failed'] as const) expect(isPublic(state(link(phase)), 'ab12')).toBe(true)
  expect(isPublic(state(link('private')), 'ab12')).toBe(false)
  expect(isPublic(state(null), 'ab12')).toBe(false)
  expect(isPublic(state(link('shared')), 'other')).toBe(false)
  // A host with none shared, or from before this.
  expect(isPublic({ on: true, problem: null, shares: [] }, 'ab12')).toBe(false)
  expect(isPublic(null, 'ab12')).toBe(false)
})

it('says why a link opens nothing', () => {
  expect(saysOf(null, false)).toBe('Not shared')
  expect(saysOf(null, true)).toBe('Sharing…')
  expect(saysOf(link('private', 'Public links are off in your tailnet.'), false)).toBe('Public links are off in your tailnet.')
  expect(saysOf(link('starting'), false)).toBe('Sharing…')
  expect(saysOf(link('failed', 'Port 7440 is in use on this computer.'), false)).toBe('Port 7440 is in use on this computer.')
  expect(saysOf(link('failed'), false)).toBe('Not available now. Trying again.')
})
