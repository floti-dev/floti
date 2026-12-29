import { beforeEach, describe, expect, it } from 'vitest'
import { arrangementOf, closePanel, fromSavedArrangement, openPanel, paneId, panelsOf, sessionRef, toSavedArrangement } from '@floti/core/types'
import { changeAt, NO_ARRANGEMENTS, openHere, showSession, type Arrangements } from './arrangements'
import { bridge } from './bridge.testkit'
import { createKeptArrangements, ownerName } from './keptArrangements'

const FILE = { kind: 'file', root: '/work', path: '/work/a.ts' } as const
const ownerOf = (names: Record<number, string>) => (held: { session: { id: number } | null }) => names[held.session!.id]!
const written = (): string[] => bridge.invoked('ownArrangements:write').map(({ owner }) => owner)

const answered = (kept: Array<{ host: string; owner: string; id: number }>, tabsBroughtOver = true): void => {
  bridge.answer('ownArrangements:read', () => ({
    kept: kept.map(({ host, owner, id }) => ({ host, owner, layout: toSavedArrangement(arrangementOf(sessionRef(id))) })),
    tabsBroughtOver
  }))
}

beforeEach(() => {
  bridge.reset()
  for (const channel of ['ownArrangements:write', 'ownArrangements:rename', 'ownArrangements:remove'] as const) bridge.answer(channel, () => undefined)
})

it('names a session by its conversation, and by its row until it has one', () => {
  expect([ownerName(3, 'c1'), ownerName(3, null)]).toEqual(['c1', 'row-3'])
})

describe('the arrangements kept on this device', () => {
  it('are read once, the one used last first', async () => {
    answered([{ host: 'local', owner: 'c2', id: 2 }, { host: 'build-box', owner: 'c1', id: 1 }])
    const kept = createKeptArrangements(bridge)
    expect(await kept.read()).toBe(false)
    expect(kept.owners()).toEqual([{ host: 'local', owner: 'c2' }, { host: 'build-box', owner: 'c1' }])
    expect(panelsOf(kept.get('build-box', 'c1')!)).toEqual([sessionRef(1)])
    expect(kept.get('local', 'c1')).toBeUndefined()
  })

  it('say when each was used last, where the read did', async () => {
    const layout = toSavedArrangement(arrangementOf(sessionRef(1)))
    bridge.answer('ownArrangements:read', () => ({ kept: [{ host: 'local', owner: 'c1', layout, usedAt: 5000 }, { host: 'local', owner: 'c2', layout }], tabsBroughtOver: true }))
    const kept = createKeptArrangements(bridge)
    await kept.read()
    expect(['c1', 'c2', 'c3'].map((owner) => kept.usedAt('local', owner))).toEqual([5000, null, null])
  })

  it('are written when they change and when another comes on show, the one on show last', async () => {
    answered([])
    const kept = createKeptArrangements(bridge)
    await kept.read()
    const names = ownerOf({ 1: 'c1', 2: 'c2' })
    const one = showSession(NO_ARRANGEMENTS, sessionRef(1))
    const both = showSession(one, sessionRef(2))
    kept.save(both, names)
    expect(written()).toEqual(['c1', 'c2'])
    kept.save(both, names)
    expect(written()).toHaveLength(2)
    kept.save(showSession(both, sessionRef(1)), names)
    expect(written().slice(2)).toEqual(['c1'])
  })

  it('leave the one on show the one used last, as one behind it changes', () => {
    const kept = createKeptArrangements(bridge)
    const names = ownerOf({ 1: 'c1', 2: 'c2' })
    const both = showSession(showSession(NO_ARRANGEMENTS, sessionRef(1)), sessionRef(2))
    kept.save(both, names)
    kept.save(changeAt(both, paneId(sessionRef(1)), (now) => openPanel(now, FILE, { keep: true })), names)
    expect(written().slice(2)).toEqual(['c1', 'c2'])
  })

  it('move to a session’s conversation once it has one', () => {
    const kept = createKeptArrangements(bridge)
    const window = openHere(showSession(NO_ARRANGEMENTS, sessionRef(1)), FILE, { host: 'local' })
    kept.save(window, ownerOf({ 1: 'row-1' }))
    kept.save(window, ownerOf({ 1: 'c1' }))
    expect(bridge.invoked('ownArrangements:rename')).toEqual([{ host: 'local', from: 'row-1', to: 'c1' }])
    expect(kept.get('local', 'row-1')).toBeUndefined()
    expect(panelsOf(kept.get('local', 'c1')!)).toHaveLength(2)
  })

  it('are found under a session’s row until its conversation has one', async () => {
    answered([{ host: 'local', owner: 'row-1', id: 1 }, { host: 'local', owner: 'row-2', id: 2 }, { host: 'local', owner: 'c2', id: 5 }])
    const kept = createKeptArrangements(bridge)
    await kept.read()
    expect(panelsOf(kept.ofSession(sessionRef(1), 'c1')!)).toEqual([sessionRef(1)])
    expect(panelsOf(kept.ofSession(sessionRef(2), 'c2')!)).toEqual([sessionRef(5)])
    expect(kept.ofSession(sessionRef(3), 'c3')).toBeUndefined()
    expect(bridge.invoked('ownArrangements:rename')).toEqual([{ host: 'local', from: 'row-1', to: 'c1' }])
  })

  it('are written with the sessions that took up others, shown since or not, in the order they were used in', async () => {
    const own = arrangementOf(sessionRef(1))
    const parent = openPanel(own, sessionRef(2), { maker: sessionRef(1) })
    const layouts = [parent, arrangementOf(sessionRef(3)), arrangementOf(sessionRef(4))].map(toSavedArrangement)
    bridge.answer('ownArrangements:read', () => ({
      kept: ['c1', 'c3', 'row-4'].map((owner, at) => ({ host: 'local', owner, layout: layouts[at]! })),
      tabsBroughtOver: true
    }))
    const kept = createKeptArrangements(bridge)
    await kept.read()
    kept.replace(new Map([[1, 11], [2, 12], [4, 14]]), 'local')
    expect(written()).toEqual(['row-14', 'c1'])
    expect(bridge.invoked('ownArrangements:rename')).toEqual([{ host: 'local', from: 'row-4', to: 'row-14' }])
    const again = bridge.invoked('ownArrangements:write').at(-1)!.layout
    expect(panelsOf(fromSavedArrangement(again))).toEqual([sessionRef(11), sessionRef(12)])
  })

  it('go once nothing in them can be kept', () => {
    const kept = createKeptArrangements(bridge)
    const window = showSession(NO_ARRANGEMENTS, sessionRef(1))
    kept.save(window, ownerOf({ 1: 'c1' }))
    const held = window.all.get('session:1')!
    const empty: Arrangements = {
      ...window,
      all: new Map([['session:1', { ...held, arrangement: closePanel(held.arrangement, paneId(sessionRef(1))) }]])
    }
    kept.save(empty, ownerOf({ 1: 'c1' }))
    kept.save(empty, ownerOf({ 1: 'c1' }))
    expect(bridge.invoked('ownArrangements:remove')).toEqual([{ host: 'local', owner: 'c1' }])
  })
})

describe('the tabs of an earlier build', () => {
  const tabs = {
    saved: { root: { panes: [sessionRef(1), { kind: 'settings' as const }], activeId: 'settings' }, focused: 0 },
    ownerOf: () => 'c1'
  }

  it('become arrangements once, and answer the page that was in front', async () => {
    answered([], false)
    bridge.answer('ownArrangements:bringOver', () => true)
    const kept = createKeptArrangements(bridge)
    expect(await kept.read()).toBe(true)
    expect(await kept.bringOver(tabs)).toEqual({ kind: 'settings' })
    expect(kept.owners()).toEqual([{ host: 'local', owner: 'c1' }])
  })

  it('change nothing where they were brought over already', async () => {
    answered([], false)
    bridge.answer('ownArrangements:bringOver', () => false)
    const kept = createKeptArrangements(bridge)
    await kept.read()
    expect(await kept.bringOver(tabs)).toBeNull()
    expect(kept.owners()).toEqual([])
  })
})
