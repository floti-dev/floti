import { describe, expect, it } from 'vitest'
import type { SessionActivity } from '../types'
import { pendingSessions, type PendingMember } from './pending'

type Told = PendingMember & { activity: SessionActivity | null }

const agent = (id: number, parentId: number | null, activity: SessionActivity | null, status = 'running'): Told => ({
  id,
  parentId,
  status,
  activity
})
const command = (id: number, parentId: number, status = 'running'): Told => ({
  ...agent(id, parentId, null, status),
  command: 'pnpm test'
})
const pending = (...sessions: Told[]): number[] =>
  [...pendingSessions(sessions, (id) => sessions.find((each) => each.id === id)?.activity)].sort((a, b) => a - b)

describe('pendingSessions', () => {
  it('has a session whose turn is over while its background task runs', () => {
    expect(pending(agent(1, null, 'shell'), agent(2, null, 'idle'))).toEqual([1])
  })

  it.each(['busy', 'waiting', 'shell'] as const)('has an idle one whose child is %s', (activity) => {
    expect(pending(agent(1, null, 'idle'), agent(2, 1, activity))).toContain(1)
  })

  it.each(['idle', 'error', null] as const)('has none whose only child is %s', (activity) => {
    expect(pending(agent(1, null, 'idle'), agent(2, 1, activity))).toEqual([])
  })

  it('has one whose command runs, whatever is said of the command, until it ends', () => {
    expect(pending(agent(1, null, 'idle'), command(2, 1))).toEqual([1])
    expect(pending(agent(1, null, 'idle'), { ...command(2, 1), activity: 'idle' })).toEqual([1])
    expect(pending(agent(1, null, 'idle'), command(2, 1, 'exited'))).toEqual([])
  })

  it('has everyone idle over work at any depth, in whatever order they are listed', () => {
    expect(pending(command(4, 3), agent(3, 2, 'idle'), agent(1, null, 'idle'), agent(2, 1, 'idle'))).toEqual([1, 2, 3])
    // One in between that says nothing, or has an error, holds nothing up.
    expect(pending(agent(1, null, 'idle'), agent(2, 1, 'error'), agent(3, 2, 'busy'))).toEqual([1])
  })

  it('never has one that works, needs the user, has an error or says nothing itself', () => {
    for (const activity of ['busy', 'waiting', 'error', null] as const) {
      expect(pending(agent(1, null, activity), agent(2, 1, 'busy'))).toEqual([])
    }
  })

  it('takes nothing from a session that ended or was lost, nor through one', () => {
    for (const status of ['exited', 'lost']) {
      expect(pending(agent(1, null, 'idle'), agent(2, 1, 'busy', status))).toEqual([])
      expect(pending(agent(1, null, 'shell', status))).toEqual([])
      expect(pending(agent(1, null, 'idle'), agent(2, 1, 'idle', status), agent(3, 2, 'busy'))).toEqual([])
    }
  })

  it('takes nothing from a sibling, or from the session over it', () => {
    expect(pending(agent(1, null, 'busy'), agent(2, 1, 'idle'), agent(3, 1, 'busy'))).toEqual([])
  })

  it('ends where the parents loop', () => {
    expect(pending(agent(1, 2, 'idle'), agent(2, 1, 'idle'))).toEqual([])
    expect(pending(agent(1, 2, 'idle'), agent(2, 1, 'idle'), agent(3, 2, 'busy'))).toEqual([1, 2])
    expect(pending(agent(1, 1, 'busy'))).toEqual([])
  })
})
