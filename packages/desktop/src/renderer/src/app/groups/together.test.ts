import { describe, expect, it } from 'vitest'
import { arrangementOf, closePanel, EMPTY_ARRANGEMENT, holdsPanel, openPanel, paneId, panelsOf, placePanel, sessionRef, type Arrangement, type PanelRef } from '@floti/core/types'
import { arrangementOnShow, changeAt, changeOnShow, groupKey, NO_ARRANGEMENTS, openHere, showGroup, showSession, type Arrangements } from '../arrangements'
import { broughtIn, cameApart, dissolved, groupMade, inStep, takenBack, takenOut, type Kin } from './together'

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
const [A, B, NEW] = [file('/work/a.ts'), file('/work/b.ts'), file('/work/new.ts')]
const [a, b, fresh] = [A, B, NEW].map(paneId) as [string, string, string]
const HERE = { host: 'local' }
const kin: Kin = { parentOf: ({ id }) => (id === 9 ? sessionRef(8) : null), leftOf: () => undefined }
const G = groupKey('local', 'g')

/** Session 2 with b, and session 1 with a on show. */
const apart = openHere(showSession(openHere(showSession(NO_ARRANGEMENTS, sessionRef(2)), B, HERE), sessionRef(1)), A, HERE)
/** A session put at the right of what is on show, as a drag does it. */
const put = (window: Arrangements, id: number): Arrangements =>
  broughtIn(window, changeOnShow(window, (now) => placePanel(now, sessionRef(id), null, 'right')), window.shown!, sessionRef(id), kin, true)
const together = put(apart, 2)
const made = groupMade(together, 'session:1', 'g', kin)
const of = (window: Arrangements, key: string): Arrangement => window.all.get(key)?.arrangement ?? EMPTY_ARRANGEMENT
const ids = (arrangement: Arrangement): string[] => panelsOf(arrangement).map(paneId).sort()
const tiled = (arrangement: Arrangement): string[] => arrangement.tiled.places.map(({ ref }) => paneId(ref))

describe('a session put beside another', () => {
  it('brings what it has open, minimized, and its own arrangement stays as it was', () => {
    expect(tiled(arrangementOnShow(together))).toEqual(expect.arrayContaining(['session:1', 'session:2', a]))
    expect(arrangementOnShow(together).aside.map(paneId)).toEqual([b])
    expect(of(together, 'session:2')).toBe(of(apart, 'session:2'))
  })

  it('stands where it was put while its host makes the group, and drawn by the same numbers after', () => {
    expect(made.shown).toBe(G)
    expect(arrangementOnShow(made).tiled).toEqual(arrangementOnShow(together).tiled)
    expect(ids(of(made, 'session:1'))).toEqual(['session:1', a].sort())
    const numbers = [...made.all.values()].flatMap(({ arrangement }) => arrangement.tiled.places.map(({ id }) => id))
    expect(new Set(numbers).size).toBe(numbers.length)
  })

  it('is away again where the host makes none', () => {
    const back = cameApart(together, 'session:1', [sessionRef(1), sessionRef(2)])
    expect(ids(arrangementOnShow(back))).toEqual(ids(arrangementOnShow(apart)))
    expect(back.all.get('session:1')!.coming).toBeUndefined()
  })

  it('makes no group as a child, though it is not the parent’s panel it is put beside', () => {
    const child = put(apart, 9)
    expect(holdsPanel(arrangementOnShow(child), 'session:9')).toBe(true)
    expect(child.all.get('session:1')!.coming).toBeUndefined()
  })

  it('comes into a group this device knows already with what is there kept in its place', () => {
    const known = openPanel(openPanel(arrangementOf(sessionRef(2)), NEW, { keep: true }), sessionRef(1), { keep: true })
    const joined = groupMade(together, 'session:1', 'g', kin, known)
    expect(tiled(arrangementOnShow(joined))).toEqual(tiled(known))
    expect(arrangementOnShow(joined).aside.map(paneId).sort()).toEqual([a, b].sort())
  })
})

describe('a session of a group', () => {
  const opened = openHere(made, NEW, { ...HERE, keep: true })
  const grown = { ...opened, all: new Map(opened.all) }
  const maker = arrangementOnShow(grown).marks[fresh]!.maker!.id
  const [own, other] = [`session:${String(maker)}`, `session:${String(3 - maker)}`]

  it('takes what was opened for it along as it leaves, and what it had stands as it did', () => {
    const left = takenOut(grown, G, sessionRef(maker), kin, { goes: false })
    expect(left.shown).toBe(G)
    expect(panelsOf(of(left, G)).map(paneId)).not.toContain(own)
    expect(tiled(of(left, own))).toEqual(tiled(of(made, own)))
    expect(of(left, own).aside.map(paneId)).toContain(fresh)
    expect(ids(of(left, other))).toEqual(ids(of(made, other)))
  })

  it('leaves the last one all that stood there as its own, where the group goes', () => {
    const left = takenOut(grown, G, sessionRef(3 - maker), kin, { goes: true })
    expect([left.shown, left.all.has(G)]).toEqual([own, false])
    expect(ids(arrangementOnShow(left))).toEqual([own, maker === 1 ? a : b, fresh].sort())
    expect(ids(of(left, other))).toEqual([other, maker === 1 ? b : a].sort())
  })

  it('has its own back when the group is removed, the one in focus on show', () => {
    const gone = dissolved(grown, G, kin)
    expect(gone.all.has(G)).toBe(false)
    expect(gone.shown).toBe(own)
    expect(ids(of(gone, own))).toContain(fresh)
    expect(ids(of(gone, other))).toEqual([other, maker === 1 ? b : a].sort())
  })

  it('comes with what it has into a second group, and leaves that one alone', () => {
    const second = put(showGroup(grown, 'local', 'h', arrangementOf(sessionRef(3)), (same) => same), 2)
    expect(ids(arrangementOnShow(second))).toEqual(['session:2', 'session:3', b].sort())
    const left = takenOut(second, groupKey('local', 'h'), sessionRef(2), kin, { goes: false })
    expect(ids(of(left, groupKey('local', 'h')))).toEqual(['session:3'])
    expect(of(left, G)).toBe(of(grown, G))
  })

  it('has a panel closed in the group closed in its own arrangement', () => {
    const closed = inStep(made, changeAt(made, G, (now) => closePanel(now, a)), kin)
    expect(ids(of(closed, 'session:1'))).toEqual(['session:1'])
    expect(ids(of(closed, G))).toEqual(['session:1', 'session:2', b].sort())
  })

  it('is back where it was when the host refuses', () => {
    const back = takenBack(dissolved(grown, G, kin), grown, [G, 'session:1', 'session:2'])
    expect(back.shown).toBe(G)
    for (const key of [G, 'session:1', 'session:2']) expect(ids(of(back, key))).toEqual(ids(of(grown, key)))
  })
})
