import { describe, expect, it } from 'vitest'
import { arrangementOf, keepPanel, openPanel, paneId, sessionRef, type Arrangement, type PanelRef } from '@floti/core/types'
import type { PanelSubject } from '@floti/ui'
import { stopAt, stopBeside, stopsOf, tilesNamed, tilesOf, usedBefore, type Stop, type StopFacts } from './stops'
import { groupRow, sessionRow } from './stops.testkit'

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/redirects.md' }
const OTHER: PanelRef = { kind: 'file', root: '/work', path: '/work/notes.md' }
const HOUR = 3_600_000

const INSIDE: Record<string, string[]> = { shop: ['session:1', 'session:2'], empty: [] }
const groups = [groupRow('shop'), groupRow('empty')]
const sessions = [sessionRow(1, { state: 'busy' }), sessionRow(3), sessionRow(2), sessionRow(4)]
const stops = (rows = sessions, isChild: (id: string) => boolean = () => false): Stop[] =>
  stopsOf(groups, rows, (_, id) => INSIDE[id] ?? [], ({ id }) => isChild(id))
const keys = (all: ReadonlyArray<{ key: string }>): string[] => all.map(({ key }) => key)

describe('the stops', () => {
  it('are the groups and the sessions in none, in the order of the sidebar', () => {
    expect(keys(stops())).toEqual(['group:local:shop', 'group:local:empty', 'session:3', 'session:4'])
  })

  it('leave out what is no running session of its own on a computer that can be reached', () => {
    const rows = [
      sessionRow(5, { ended: true }), sessionRow(6, { outside: true }), sessionRow(7, { away: true }),
      sessionRow(8, { kind: 'terminal' }), sessionRow(9, { kind: 'command' }), sessionRow(10), sessionRow(11)
    ]
    expect(keys(stops(rows, (id) => id === 'session:10')).slice(2)).toEqual(['session:11'])
    expect(stopsOf([groupRow('open-before', { loose: true }), groupRow('far', { away: true })], [], () => [], () => false)).toEqual([])
  })

  it('go round at both ends, and from nowhere to the first or the last', () => {
    const all = stops()
    expect(stopBeside(all, all[3], 1)).toBe(all[0])
    expect(stopBeside(all, all[0], -1)).toBe(all[3])
    expect([stopBeside(all, undefined, 1), stopBeside(all, undefined, -1)]).toEqual([all[0], all[3]])
    expect(stopBeside([], undefined, 1)).toBeUndefined()
  })

  it('are at a group on show, the session in focus among several, and the group of a session shown by itself', () => {
    const at = (shown: string | null, inFocus: string | null) => stopAt(stops(), { shown, inFocus })?.key
    expect(at('group:local:shop', 'session:3')).toBe('group:local:shop')
    expect(at('session:3', 'session:4')).toBe('session:4')
    expect(at('session:3', 'file:x')).toBe('session:3')
    expect(at('session:2', 'session:2')).toBe('group:local:shop')
    expect(at('loose:local', null)).toBeUndefined()
  })
})

const shop = openPanel(arrangementOf(sessionRef(1)), FILE, { maker: sessionRef(1) })
/** The same, with another file as a tab in front of the first. */
const tabs = openPanel(keepPanel(shop, paneId(FILE)), OTHER, { maker: sessionRef(1) })
const NAMES: Record<string, string> = { 'session:1': 'Stock levels', 'session:3': 's3', 'session:4': 's4', [paneId(FILE)]: 'redirects.md', [paneId(OTHER)]: 'notes.md' }

function tiles(rows = sessions, { here = 'session:3' as string | null, arrangement = shop } = {}) {
  const used: Record<string, number> = { 'group:local:shop': 5 * HOUR, 'session:3': 7 * HOUR, 'session:4': 6 * HOUR }
  const facts: StopFacts = {
    now: 8 * HOUR,
    here,
    usedAt: ({ key }) => used[key] ?? null,
    arrangementOf: ({ key, kind }): Arrangement => (kind === 'session' ? arrangementOf(sessionRef(Number(key.split(':')[1]))) : key.endsWith('shop') ? arrangement : { ...arrangement, tiled: { ...arrangement.tiled, root: null, places: [] }, tabs: {} }),
    subjectOf: (ref): PanelSubject | undefined => ({ name: NAMES[paneId(ref)] ?? '?', icon: { kind: paneId(ref) === paneId(FILE) ? 'file' : 'artifact' }, owner: null, facts: [] }),
    sessionOf: (id) => rows.find((row) => row.id === id)
  }
  return tilesOf(stops(rows), facts)
}

describe('the tiles', () => {
  it('have what needs the user first, then what was used last, and start at the one used before this', () => {
    expect(keys(tiles())).toEqual(['session:3', 'session:4', 'group:local:shop', 'group:local:empty'])
    expect(usedBefore(tiles())).toBe('session:4')
    const asking = tiles(sessions.map((row) => (row.id === 'session:2' ? { ...row, state: 'waiting' as const } : row)))
    expect(keys(asking)[0]).toBe('group:local:shop')
    expect(usedBefore(asking)).toBe('session:4')
    // Under a page nothing is here, and the first way back is to what the page is over.
    expect(usedBefore(tiles(sessions, { here: null }))).toBe('session:3')
    expect(usedBefore([])).toBeNull()
  })

  it('say the state, what is in it and how long ago it was used', () => {
    const rows = sessions.map((row) => (row.id === 'session:2' ? { ...row, state: 'waiting' as const } : row))
    expect(tiles(rows)).toMatchObject([
      { name: 'shop', state: 'waiting', needing: 1, facts: ['1 working'], age: '3h', isHere: false },
      { name: 's3', state: 'idle', needing: 0, facts: ['Idle', 'cove'], isHere: true },
      { name: 's4', facts: ['Idle', 'cove'], age: '2h' },
      { name: 'empty', state: undefined, facts: [], age: null, panels: [] }
    ])
  })

  it('draw each panel where it stands, a strip of tabs by the one in front', () => {
    const plan = tiles(sessions, { arrangement: tabs }).find(({ name }) => name === 'shop')!.panels
    expect(plan.map(({ name, rect }) => [name, rect.x, rect.width])).toEqual([
      ['Stock levels', 0, plan[0]!.rect.width],
      ['notes.md', plan[0]!.rect.width, plan[1]!.rect.width]
    ])
  })

  it('are found by their own name, or by that of a panel in them, a tab behind another too', () => {
    const tabbed = tiles(sessions, { arrangement: tabs })
    expect(tilesNamed(tabbed, ' ')).toBe(tabbed)
    expect(tilesNamed(tabbed, 'SHO')).toMatchObject([{ name: 'shop', found: null }])
    expect(tilesNamed(tabbed, 'stock lev')).toMatchObject([{ name: 'shop', found: { id: 'session:1' } }])
    const [behind] = tilesNamed(tabbed, 'redirects')
    expect(behind).toMatchObject({ name: 'shop', found: { id: paneId(FILE) } })
    expect(behind!.panels.map(({ name, icon }) => [name, icon?.kind])).toEqual([
      ['Stock levels', 'artifact'],
      ['redirects.md', 'file']
    ])
    expect(tilesNamed(tabbed, 'nothing')).toEqual([])
  })
})
