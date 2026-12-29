import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import {
  arrangementOf,
  arrangementsFromTabs,
  floatPanel,
  fromSavedArrangement,
  openPanel,
  setAside,
  toSavedArrangement,
  zoomPanel,
  type SavedArrangement
} from '../layout/arrangement'
import { paneId, sessionRef, type PaneRef, type SavedPane } from '../layout/panes'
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
  floatPanel(
    floatPanel(openPanel(openPanel(arrangementOf(CHAT), FILE, { maker: CHAT }), ARTIFACT, { maker: CHAT, keep: true }), paneId(ARTIFACT)),
    paneId(ARTIFACT),
    { x: -900, y: 20.5, width: 800, height: 600, state: 'fullscreen' }
  ),
  paneId(FILE)
)
const one = toSavedArrangement(arrangementOf(CHAT))
const kept = (owner: string, layout: SavedArrangement = one, host = 'local') => ({ owner, host, layout })
const put = (owner: string, layout: string): void => {
  store.raw.prepare('INSERT INTO arrangements (owner, host, layout, updated_at) VALUES (?, ?, ?, ?)').run(owner, 'local', layout, '2026')
}

describe('arrangements kept', () => {
  it('come back as they were left: split, windows, zoom and marks', () => {
    writeArrangement(store, kept('a', toSavedArrangement(full)))
    const back = fromSavedArrangement(readArrangement(store, 'local', 'a')!)
    expect(toSavedArrangement(back)).toEqual(toSavedArrangement(full))
    expect(back.marks).toEqual(full.marks)
  })

  it('are read with every panel out in a window, and in the form an older build reads', () => {
    writeArrangement(store, kept('a', toSavedArrangement(floatPanel(arrangementOf(CHAT), paneId(CHAT)))))
    const read = readArrangement(store, 'local', 'a')!
    expect(fromSavedArrangement(read).floating.map(({ ref }) => ref)).toEqual([CHAT])
    // What it refuses a row without.
    expect(read).toMatchObject({ format: 1, floatFocused: null, floating: [{ at: { x: 0.2, y: 0.15, width: 0.6, height: 0.7 }, home: null }] })
  })

  it('open the same from a row of a build that floated panels inside its window: those go back beside what they stood by', () => {
    // As 3.6.0-preview.12 writes it: a session and a terminal, a file and an artifact over them, and a session set aside.
    put(
      'a',
      String.raw`{"format":1,"tiled":{"root":{"axis":"row","children":[{"panes":[{"kind":"session","id":1}],"activeId":"session:1"},{"panes":[{"kind":"terminal","id":5,"path":"C:\\my work","pterm":9,"startedAtMs":100}],"activeId":"terminal:5"}],"sizes":[0.6,0.4]},"focused":0},"floating":[{"pane":{"kind":"file","root":"C:\\my work","path":"C:\\my work\\a.ts"},"at":{"x":0.2,"y":0.15,"width":0.6,"height":0.7},"home":{"beside":"session:1","edge":"right"}},{"pane":{"kind":"content","shows":"artifact","artifact":"ab12"},"at":{"x":0.1,"y":0.1,"width":0.4,"height":0.5},"home":{"beside":"session:1","edge":"right"}}],"floatFocused":"artifact:ab12","aside":[{"kind":"session","id":2}],"zoomed":null,"marks":{"file:C:\\my work\\a.ts":{"maker":{"kind":"session","id":1},"placed":true},"artifact:ab12":{"maker":{"kind":"session","id":2},"placed":true},"terminal:5":{"maker":{"kind":"session","id":1}},"session:2":{"maker":{"kind":"session","id":1}}}}`
    )
    const saved = readArrangement(store, 'local', 'a')!
    const back = fromSavedArrangement(saved)
    const place = (pane: SavedPane, activeId: string) => ({ panes: [pane], activeId })
    expect(toSavedArrangement(back)).toEqual({
      ...saved,
      tiled: {
        root: {
          axis: 'row',
          children: [
            place(CHAT, 'session:1'),
            place({ kind: 'content', shows: 'artifact', artifact: 'ab12' }, 'artifact:ab12'),
            place(FILE, paneId(FILE)),
            place({ kind: 'terminal', id: 5, path: 'C:\\my work', pterm: 9, startedAtMs: 100 }, 'terminal:5')
          ],
          sizes: [0.15, 0.15, 0.3, 0.4]
        },
        focused: 1
      },
      floating: [],
      floatFocused: null
    })
    expect(back.aside).toEqual([sessionRef(2)])
  })

  it('open the same from a row of an earlier build with everything in its place, and are written as it was', () => {
    // As 3.6.0-preview.12 writes it.
    const row = String.raw`{"format":1,"tiled":{"root":{"axis":"row","children":[{"panes":[{"kind":"session","id":1}],"activeId":"session:1"},{"axis":"column","children":[{"panes":[{"kind":"file","root":"C:\\my work","path":"C:\\my work\\a.ts"}],"activeId":"file:C:\\my work\\a.ts"},{"panes":[{"kind":"content","files":"/srv/app","on":"h-build"}],"activeId":"host:h-build/files:/srv/app"}],"sizes":[0.25,0.75]}],"sizes":[0.7,0.3]},"focused":2},"floating":[],"floatFocused":null,"zoomed":"session:1","marks":{"file:C:\\my work\\a.ts":{"maker":{"kind":"session","id":1},"spot":true}}}`
    put('a', row)
    expect(JSON.stringify(toSavedArrangement(fromSavedArrangement(readArrangement(store, 'local', 'a')!)))).toBe(row)
  })

  it('come back with what a panel can go back to but its web pages, and are refused with a trail that is none', () => {
    const NOTE: PaneRef = { kind: 'file', root: '/work', path: '/work/note.md' }
    const saved = toSavedArrangement(openPanel(openPanel(arrangementOf(CHAT), NOTE, { maker: CHAT }), FILE, { maker: CHAT }))
    saved.marks[paneId(FILE)]!.trail!.behind.unshift({ kind: 'page', address: 'https://example.com/a' })
    writeArrangement(store, kept('a', saved))
    expect(fromSavedArrangement(readArrangement(store, 'local', 'a')!).marks[paneId(FILE)]!.trail).toEqual({
      behind: [NOTE],
      ahead: []
    })
    const withTrail = (trail: unknown) => kept('a', { ...one, marks: { x: { trail } } } as never)
    for (const trail of [[], { behind: [FILE] }, { behind: Array(31).fill(FILE), ahead: [] }, { behind: [{ kind: 'page', address: '' }], ahead: [] }, { behind: [{ kind: 'odd' }], ahead: [] }]) {
      expect(() => writeArrangement(store, withTrail(trail))).toThrow(/rejected/)
    }
  })

  it('come back with the tabs of a panel, and are refused with tabs that are none', () => {
    const tabs = openPanel(openPanel(arrangementOf(CHAT), FILE, { maker: CHAT, keep: true }), ARTIFACT, { maker: CHAT })
    writeArrangement(store, kept('a', toSavedArrangement(tabs)))
    expect(fromSavedArrangement(readArrangement(store, 'local', 'a')!)).toEqual({ ...tabs, tiled: expect.anything(), used: [] })
    for (const behind of [[], { before: [FILE] }, { before: Array(50).fill(FILE), after: [] }, { before: [], after: [{ kind: 'odd' }] }]) {
      expect(() => writeArrangement(store, kept('a', { ...one, tabs: { x: behind } } as never))).toThrow(/rejected/)
    }
  })

  it('come back with where what was set aside goes back to, and are refused with a place that is none', () => {
    const aside = setAside(openPanel(arrangementOf(CHAT), FILE, { maker: CHAT }), paneId(CHAT))
    writeArrangement(store, kept('a', toSavedArrangement(aside)))
    expect(fromSavedArrangement(readArrangement(store, 'local', 'a')!).homes).toEqual(aside.homes)
    const split = { axis: 'row', children: ['a', 'b'], sizes: [0.5, 0.5] }
    for (const home of [null, 4, { ...split, axis: 'odd' }, { ...split, sizes: [1] }, { ...split, sizes: [0, 1] }, { ...split, children: ['a', 4] }]) {
      expect(() => writeArrangement(store, kept('a', { ...one, homes: { x: home } } as never))).toThrow(/rejected/)
    }
  })

  it('open without where what was set aside goes back to when that is damaged', () => {
    const { homes, ...saved } = toSavedArrangement(setAside(openPanel(arrangementOf(CHAT), FILE, { maker: CHAT }), paneId(CHAT)))
    expect(homes).toBeDefined()
    for (const [at, damaged] of [null, 'x', [4], { x: { axis: 'row', children: ['a'], sizes: [1] } }].entries()) {
      put(`c${String(at)}`, JSON.stringify({ ...saved, homes: damaged }))
      expect(readArrangement(store, 'local', `c${String(at)}`)).toEqual(saved)
    }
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
    put('window', JSON.stringify({ ...one, floating: [{ ...toSavedArrangement(full).floating[0], window: { x: 1 } }] }))
    put('two', JSON.stringify({ ...one, tiled: { root: { panes: [CHAT, FILE], activeId: null }, focused: 0 } }))
    expect(readArrangements(store).map(({ host, owner }) => `${host}/${owner}`)).toEqual(['local/a', 'h-build/a', 'local/b'])
    expect(readArrangement(store, 'local', 'newer')).toBeNull()
    expect(() => writeArrangement(store, kept('a', { ...one, floating: [{}] } as never))).toThrow(/rejected/)
  })

  it('are read in the order they were written in, though that was in one millisecond', () => {
    for (const owner of ['a', 'b', 'c', 'a']) writeArrangement(store, kept(owner), () => 5000)
    expect(readArrangements(store).map(({ owner }) => owner)).toEqual(['a', 'c', 'b'])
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
    writeArrangement(store, kept('old', toSavedArrangement(full)), () => 5000)
    writeArrangement(store, kept('new'))
    expect(renameArrangementOwner(store, 'local', 'old', 'new')).toBe(true)
    expect(readArrangements(store)).toEqual([{ ...kept('new', toSavedArrangement(full)), usedAt: 5000 }])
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
