import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import {
  arrangementOf,
  arrangementsFromTabs,
  floatPanel,
  fromSavedArrangement,
  openPanel,
  toSavedArrangement,
  zoomPanel,
  type SavedArrangement
} from '../layout/arrangement'
import { paneId, sessionRef, type PaneRef } from '../layout/panes'
import {
  bringTabsOver,
  pruneArrangements,
  readArrangement,
  readArrangements,
  removeArrangement,
  renameArrangementOwner,
  tabsWereBroughtOver,
  writeArrangement
} from './arrangements'
import { openStore, type Store } from './db'
import { readSettings, writeSettings } from './settings'

let store: Store
let clock: number
const now = (): number => ++clock

beforeEach(() => {
  store = openStore({ file: ':memory:' })
  clock = 1_000
})
afterEach(() => store.close())

const CHAT = sessionRef(1)
const FILE = { kind: 'file', root: 'C:\\my work', path: 'C:\\my work\\a.ts' } as const
const ARTIFACT = { kind: 'artifact', artifact: 'k3', host: 'h-build' } as const
const full = zoomPanel(
  floatPanel(openPanel(openPanel(arrangementOf(CHAT), FILE, { maker: CHAT }), ARTIFACT, { maker: CHAT, keep: true }), paneId(ARTIFACT)),
  paneId(FILE)
)
const one = toSavedArrangement(arrangementOf(CHAT))
const kept = (owner: string, layout: SavedArrangement = one, host = 'local') => ({ owner, host, layout })
const put = (owner: string, layout: string): void => {
  store.raw.prepare('INSERT INTO arrangements (owner, host, layout, updated_at) VALUES (?, ?, ?, ?)').run(owner, 'local', layout, '2026')
}

describe('arrangements kept', () => {
  it('come back as they were left: split, floating, zoom and marks', () => {
    writeArrangement(store, kept('a', toSavedArrangement(full)))
    const back = fromSavedArrangement(readArrangement(store, 'local', 'a')!)
    expect(toSavedArrangement(back)).toEqual(toSavedArrangement(full))
    expect(back.marks).toEqual(full.marks)
  })

  it('leave out the Browser and what named it', () => {
    const browser: PaneRef = { kind: 'browser' }
    const saved = toSavedArrangement(zoomPanel(openPanel(arrangementOf(CHAT), browser), 'browser'))
    expect(saved).toEqual(one)
  })

  it('are read newest first, by host and owner, and one that cannot be read is dropped by itself', () => {
    writeArrangement(store, kept('a'), now)
    writeArrangement(store, kept('b'), now)
    writeArrangement(store, kept('a', one, 'h-build'), now)
    writeArrangement(store, kept('a'), now)
    put('broken', '{')
    put('newer', JSON.stringify({ ...one, format: 2 }))
    put('odd', JSON.stringify({ ...one, marks: { x: { maker: { kind: 'file' } } } }))
    put('two', JSON.stringify({ ...one, tiled: { root: { panes: [CHAT, FILE], activeId: null }, focused: 0 } }))
    expect(readArrangements(store).map(({ host, owner }) => `${host}/${owner}`)).toEqual(['local/a', 'h-build/a', 'local/b'])
    expect(readArrangement(store, 'local', 'newer')).toBeNull()
    expect(() => writeArrangement(store, kept('a', { ...one, floating: [{}] } as never))).toThrow(/rejected/)
  })

  it('are kept for the conversations used last, and for every group', () => {
    for (const owner of ['open-before', 'group:4', 'a', 'b', 'c']) writeArrangement(store, kept(owner), now)
    writeArrangement(store, kept('a', one, 'h-build'), now)
    writeArrangement(store, kept('a'), now)
    pruneArrangements(store, 2)
    expect(readArrangements(store).map(({ host, owner }) => `${host}/${owner}`)).toEqual([
      'local/a',
      'h-build/a',
      'local/group:4',
      'local/open-before'
    ])
  })

  it('move to the new id of their owner, and go with it', () => {
    writeArrangement(store, kept('old', toSavedArrangement(full)))
    writeArrangement(store, kept('new'))
    expect(renameArrangementOwner(store, 'local', 'old', 'new')).toBe(true)
    expect(readArrangements(store)).toEqual([kept('new', toSavedArrangement(full))])
    expect(renameArrangementOwner(store, 'local', 'old', 'new')).toBe(false)
    removeArrangement(store, 'local', 'new')
    expect(readArrangements(store)).toEqual([])
  })
})

describe('tabs brought over', () => {
  it('are kept once, and leave the layout an older build opens as it was written', () => {
    const tabs = {
      root: {
        axis: 'row' as const,
        children: [
          { panes: [CHAT, { kind: 'settings' as const }], activeId: paneId(CHAT) },
          { panes: [FILE], activeId: paneId(FILE) }
        ],
        sizes: [0.6, 0.4]
      },
      focused: 1
    }
    writeSettings(store, { paneLayout: tabs })
    const written = (): unknown => store.raw.prepare("SELECT * FROM app_settings WHERE key = 'paneLayout'").get()
    const before = written()

    const brought = arrangementsFromTabs(readSettings(store).paneLayout, { ownerOf: () => 'chat' })
    const rows = brought.arrangements.map(({ owner, host, arrangement }) => kept(owner, toSavedArrangement(arrangement), host))
    expect(tabsWereBroughtOver(store)).toBe(false)
    expect(bringTabsOver(store, rows)).toBe(true)
    removeArrangement(store, 'local', 'chat')

    expect(bringTabsOver(store, rows)).toBe(false)
    expect(readArrangements(store)).toEqual([])
    expect(written()).toEqual(before)
    expect(readSettings(store).paneLayout).toEqual(tabs)
  })

  it('are kept all or none, and never over one there already', () => {
    const bad = kept('b', { ...one, format: 9 } as never)
    expect(() => bringTabsOver(store, [kept('a'), bad])).toThrow()
    expect(readArrangements(store)).toEqual([])
    expect(tabsWereBroughtOver(store)).toBe(false)

    writeArrangement(store, kept('a', toSavedArrangement(full)))
    bringTabsOver(store, [kept('a'), kept('b')])
    expect(readArrangement(store, 'local', 'a')).toEqual(toSavedArrangement(full))
    expect(readArrangement(store, 'local', 'b')).toEqual(one)
  })
})
