import { expect, it } from 'vitest'
import { paneId, sessionRef, type SessionRef } from '../panes'
import { arrangementOf, panelsOf, tabsOf, type Arrangement, type PanelRef } from './model'
import { floatPanel, openPanel } from './rules'
import { sessionsOf, whoseIs, withoutSession, withTheirs, type ParentOf } from './whose'

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
const [A, B, C] = [file('/work/a.ts'), file('/work/b.ts'), file('/work/c.ts')]
/** 3 was started by 1, and 4 by 3. */
const parentOf: ParentOf = ({ id }) => (id === 3 ? sessionRef(1) : id === 4 ? sessionRef(3) : null)
const gone: ParentOf = () => undefined
const open = (arrangement: Arrangement, ...panels: [PanelRef, SessionRef | null][]): Arrangement =>
  panels.reduce((now, [ref, maker]) => openPanel(now, ref, { maker, keep: true }), arrangement)
const ids = (arrangement: Arrangement): string[] => panelsOf(arrangement).map(paneId).sort()

it('has a panel of the session at the top of the line that opened it, whoever put that one there', () => {
  // A person opened 2 from a panel of 1: it is still a session for itself.
  const both = open(arrangementOf(sessionRef(1)), [sessionRef(2), sessionRef(1)], [sessionRef(4), sessionRef(3)], [A, sessionRef(4)], [B, sessionRef(2)], [C, null])
  expect([sessionRef(2), sessionRef(4), A, B, C].map((ref) => whoseIs(both, ref, parentOf))).toEqual([
    sessionRef(2),
    sessionRef(1),
    sessionRef(1),
    sessionRef(2),
    null
  ])
  expect(sessionsOf(both, parentOf).map(({ id }) => id).sort()).toEqual([1, 2])
})

it('knows a child a crash took by its panel', () => {
  const lost = open(arrangementOf(sessionRef(1)), [sessionRef(3), sessionRef(1)])
  expect(sessionsOf(lost, gone)).toEqual([sessionRef(1)])
})

it('brings what a session has minimized, tabs together, and one in a window stays in that', () => {
  const tabs = openPanel(openPanel(arrangementOf(sessionRef(2)), A, { maker: sessionRef(2), keep: true }), B, { maker: sessionRef(2), keep: true })
  const own = floatPanel(open(tabs, [C, null]), paneId(C))
  const now = withTheirs(arrangementOf(sessionRef(1)), own, sessionRef(2), { parentOf, isOwn: true })
  expect(now.tiled.places.map(({ ref }) => paneId(ref))).toEqual(['session:1'])
  expect(now.floating.map(({ ref }) => paneId(ref))).toEqual([paneId(C)])
  expect(now.aside.flatMap((ref) => tabsOf(now, paneId(ref)).map(paneId)).sort()).toEqual(tabsOf(tabs, paneId(B)).map(paneId).sort())
  // What was of nobody there is of the session now, so it leaves with it.
  expect(ids(withoutSession(now, sessionRef(2), parentOf))).toEqual(['session:1'])
  expect(withTheirs(now, own, sessionRef(2), { parentOf, isOwn: true })).toBe(now)
})
