import { describe, expect, it } from 'vitest'
import { childMark, closeParentButton, closeParentPlan, type ChildMember } from './closeParent'
import type { UrgentState } from './family'

const session = (id: number, parentId?: number, extra: Partial<ChildMember> = {}): ChildMember => ({
  id,
  status: 'running',
  ...(parentId === undefined ? {} : { parentId, parentName: 'lead' }),
  ...extra
})

describe('a child’s mark', () => {
  it('is a dot for an agent, in the state it is given', () => {
    expect(childMark(session(2, 1), 'waiting')).toEqual({ glyph: 'dot', state: 'waiting' })
  })

  it('S26: is a terminal glyph for a command, toned by its own state: what it reports or success while it runs, fg-subtle after exit 0, danger otherwise', () => {
    const command = (extra: Partial<ChildMember>): ChildMember => session(3, 1, { command: 'npm test', ...extra })
    expect(childMark(command({}), 'waiting')).toEqual({ glyph: 'command', state: 'waiting' })
    expect(childMark(command({}), 'running')).toEqual({ glyph: 'command', state: 'running' })
    expect(childMark(command({}), null)).toEqual({ glyph: 'command', state: 'running' })
    // Once it ended, what it reported last is not read.
    expect(childMark(command({ status: 'exited', exitCode: 0 }), 'busy')).toEqual({ glyph: 'command', state: 'ended' })
    expect(childMark(command({ status: 'exited', exitCode: null }), 'busy')).toEqual({ glyph: 'command', state: 'ended' })
    expect(childMark(command({ status: 'exited', exitCode: 2 }), 'ended')).toEqual({ glyph: 'command', state: 'failed' })
    expect(childMark(command({ status: 'exited', exitCode: 137, stopped: true }), null)).toEqual({
      glyph: 'command',
      state: 'ended'
    })
  })
})

describe('closing a parent', () => {
  const none = (): UrgentState | null => null
  const names = (items: Array<{ child: ChildMember }>): number[] => items.map((item) => item.child.id)

  it('S18: ends every running descendant, and its button counts the parent with them', () => {
    const family = [session(1), session(2, 1), session(3, 1), session(4, 2), session(5, 4)]
    const plan = closeParentPlan(family, 1, none)
    expect(names(plan.ends)).toEqual([2, 3, 4, 5])
    expect(plan.outlives).toEqual([])
    expect(closeParentButton(plan.ends.length)).toBe('End 5 sessions')
  })

  it('S18: leaves a child started to outlive running, and what it started with it', () => {
    const family = [
      session(1),
      session(2, 1),
      session(3, 1, { outlive: true }),
      session(4, 3),
      session(5, 2, { outlive: true }),
      session(6, 5)
    ]
    const plan = closeParentPlan(family, 1, none)
    expect(names(plan.ends)).toEqual([2])
    expect(names(plan.outlives)).toEqual([3, 5])
    expect(closeParentButton(plan.ends.length)).toBe('End 2 sessions')
  })

  it('counts three children and the parent as End 4 sessions', () => {
    const plan = closeParentPlan([session(1), session(2, 1), session(3, 1), session(4, 1)], 1, none)
    expect(closeParentButton(plan.ends.length)).toBe('End 4 sessions')
  })

  it('does not count a child that has ended, or one of another parent', () => {
    const family = [session(1), { ...session(2, 1), status: 'exited' }, session(3, 9), session(4, 1)]
    expect(names(closeParentPlan(family, 1, none).ends)).toEqual([4])
  })

  it('gives each child its dot or glyph, in the order the sessions are listed', () => {
    const family = [session(1), session(3, 1, { command: 'npm test' }), session(2, 1)]
    const plan = closeParentPlan(family, 1, (child) => (child.id === 2 ? 'waiting' : 'running'))
    expect(plan.ends.map((item) => [item.child.id, item.mark])).toEqual([
      [3, { glyph: 'command', state: 'running' }],
      [2, { glyph: 'dot', state: 'waiting' }]
    ])
  })

  it('is End session when nothing else ends', () => {
    expect(closeParentPlan([session(1)], 1, none)).toEqual({ ends: [], outlives: [] })
    expect(closeParentButton(0)).toBe('End session')
    expect(closeParentButton(1)).toBe('End 2 sessions')
  })

  it('does not loop on links that come back round', () => {
    const family = [session(1, 2), session(2, 1)]
    expect(names(closeParentPlan(family, 1, none).ends)).toEqual([2])
  })
})
