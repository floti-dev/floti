import { describe, expect, it } from 'vitest'
import { paneId, sessionRef, upgradeSavedLayout, type PaneRef, type SavedPane, type SavedPaneLayout } from '../panes'
import {
  arrangementsFromTabs,
  focusedPanel,
  fromSavedArrangement,
  marksOf,
  OPEN_BEFORE_OWNER,
  openPanel,
  panelsOf,
  standingPanels,
  tabsOf,
  toSavedArrangement,
  type PanelRef,
  type TabsBroughtOver
} from '.'
import { pluginPageId } from '../../plugins/tabs'

const file = (name: string, host?: string): SavedPane & PaneRef => ({
  kind: 'file',
  root: 'C:\\my work',
  path: `C:\\my work\\${name}`,
  ...(host === undefined ? {} : { host })
})
const TERMINAL: SavedPane & PaneRef = { kind: 'terminal', id: 5, path: 'C:\\my work', pterm: 9, startedAtMs: 100 }
const PLUGIN: SavedPane & PaneRef = { kind: 'plugin', plugin: 'trackr', tab: 'item', params: { id: 1 }, title: null }
const pane = (panes: SavedPane[], front: PaneRef | null = null) => ({ panes, activeId: front === null ? null : paneId(front) })
const row = (...children: SavedPaneLayout['root'][]): SavedPaneLayout => ({
  root: { axis: 'row', children, sizes: children.map(() => 1 / children.length) },
  focused: 0
})
const owner = (ref: { id: number }): string => `c${String(ref.id)}`
const facts = { ownerOf: owner }
const held = (brought: TabsBroughtOver): Record<string, string[]> =>
  Object.fromEntries(brought.arrangements.map((each) => [each.owner, panelsOf(each.arrangement).map(paneId)]))

describe('tabs brought over', () => {
  it('gives each session its arrangement, and the rest to the session in front of their pane', () => {
    const brought = arrangementsFromTabs(
      { root: pane([sessionRef(1), file('a'), sessionRef(2), PLUGIN], sessionRef(2)), focused: 0 },
      facts
    )
    expect(held(brought)).toEqual({ c1: [paneId(sessionRef(1))], c2: [sessionRef(2), file('a'), PLUGIN].map(paneId) })
    expect(brought.shown).toBe(1)
  })

  it('goes to the nearest session when none is in front: in the strip, then in the nearest pane', () => {
    const strip = arrangementsFromTabs(
      { root: pane([sessionRef(1), sessionRef(2), file('a')], file('a')), focused: 0 },
      facts
    )
    expect(held(strip)).toEqual({ c1: [paneId(sessionRef(1))], c2: [sessionRef(2), file('a')].map(paneId) })
    expect(paneId(focusedPanel(strip.arrangements[strip.shown!]!.arrangement)!)).toBe(paneId(file('a')))

    const saved = row(pane([sessionRef(1)]), pane([TERMINAL]), pane([sessionRef(2, 'h-build')]), pane([file('a')]))
    expect(held(arrangementsFromTabs(saved, facts))).toEqual({
      c1: [sessionRef(1), TERMINAL, file('a')].map(paneId),
      c2: [paneId(sessionRef(2, 'h-build'))]
    })
  })

  it('gives what is on a host only to a session there, else to that host’s group', () => {
    const far = file('b', 'h-build')
    const alone = arrangementsFromTabs({ root: pane([sessionRef(1), far, PLUGIN], far), focused: 0 }, facts)
    expect(held(alone)).toEqual({ c1: [sessionRef(1), PLUGIN].map(paneId), [OPEN_BEFORE_OWNER]: [paneId(far)] })
    expect(alone.arrangements[alone.shown!]).toMatchObject({ session: null, host: 'h-build' })

    const both = arrangementsFromTabs(row(pane([sessionRef(1), far]), pane([sessionRef(2, 'h-build')])), facts)
    expect(held(both)).toEqual({ c1: [paneId(sessionRef(1))], c2: [sessionRef(2, 'h-build'), far].map(paneId) })
  })

  it('keeps the pages a plugin had in one tab as the tabs of one panel, where its next page opens', () => {
    const page = (id: number): PanelRef => ({ kind: 'plugin', plugin: 'trackr', tab: 'item', params: { id }, title: null })
    const pages = [1, 2, 3, 4, 5].map((id) => ({ tab: 'item', params: { id }, title: null }))
    const strip: SavedPane = { kind: 'plugin-pages', plugin: 'trackr', pages, active: pluginPageId('trackr', pages[1]!) }
    const saved = row(pane([sessionRef(1), file('a')], sessionRef(1)), { panes: [strip], activeId: 'plugin-pages:trackr' })
    const { arrangement } = arrangementsFromTabs({ ...saved, focused: 1 }, facts).arrangements[0]!
    expect(standingPanels(arrangement)).toEqual([sessionRef(1), file('a'), page(2)])
    expect([tabsOf(arrangement, paneId(page(2))), focusedPanel(arrangement)]).toEqual([[1, 2, 3, 4, 5].map(page), page(2)])
    const next = openPanel(arrangement, page(6), { maker: sessionRef(1), strip: true })
    expect(tabsOf(next, paneId(page(6)))).toEqual([1, 2, 3, 4, 5, 6].map(page))
    expect(tabsOf(fromSavedArrangement(toSavedArrangement(arrangement)), paneId(page(2)))).toHaveLength(5)
  })

  it('makes a group for each host when there is no session', () => {
    const brought = arrangementsFromTabs(row(pane([file('a')]), pane([file('b', 'h-build'), TERMINAL])), facts)
    expect(brought.arrangements.map(({ session, owner: by, host }) => [session, by, host])).toEqual([
      [null, OPEN_BEFORE_OWNER, 'local'],
      [null, OPEN_BEFORE_OWNER, 'h-build']
    ])
    expect(brought.arrangements.map(({ arrangement }) => panelsOf(arrangement).length)).toEqual([2, 1])
  })

  it('loses none of many, passes over a session with no owner, and joins two with one', () => {
    const files = Array.from({ length: 8 }, (_, at) => file(String(at)))
    const saved = { root: pane([sessionRef(1), sessionRef(2), sessionRef(3), ...files], sessionRef(1)), focused: 0 }
    const brought = arrangementsFromTabs(saved, { ownerOf: (ref) => (ref.id === 1 ? null : 'same') })
    expect(held(brought)).toEqual({ same: [sessionRef(2), ...files].map(paneId) })
  })

  it('gives a place to the two seen last of many, and sets the rest aside', () => {
    const files = Array.from({ length: 9 }, (_, at) => file(String(at)))
    const saved = row(pane([sessionRef(1), ...files], sessionRef(1)), pane([TERMINAL]))
    const [one] = arrangementsFromTabs(saved, facts).arrangements
    expect(standingPanels(one!.arrangement).map(paneId)).toEqual([sessionRef(1), files[0]!, TERMINAL].map(paneId))
    expect(one!.arrangement.aside.map(paneId)).toEqual(files.slice(1).map(paneId))
    const again = fromSavedArrangement(toSavedArrangement(one!.arrangement))
    expect(again.aside).toEqual(one!.arrangement.aside)

    // One that is behind the others and has the keyboard is seen.
    const last = arrangementsFromTabs({ root: pane([sessionRef(1), ...files], files[8]), focused: 0 }, facts)
    expect(standingPanels(last.arrangements[0]!.arrangement).map(paneId)).toContain(paneId(files[8]!))
    expect(paneId(focusedPanel(last.arrangements[0]!.arrangement)!)).toBe(paneId(files[8]!))

    const none = arrangementsFromTabs({ root: pane(files), focused: 0 }, facts)
    expect(standingPanels(none.arrangements[0]!.arrangement)).toHaveLength(3)
  })

  it('stands sessions that were side by side beside the first, each with what is its own', () => {
    const saved = { ...row(pane([sessionRef(1)]), pane([sessionRef(2), file('a')], sessionRef(2))), focused: 1 }
    const brought = arrangementsFromTabs(saved, facts)
    expect(held(brought)).toEqual({
      c1: [sessionRef(1), file('a'), sessionRef(2)].map(paneId),
      c2: [sessionRef(2), file('a')].map(paneId)
    })
    expect(brought.shown).toBe(0)
    const { arrangement } = brought.arrangements[0]!
    expect(paneId(focusedPanel(arrangement)!)).toBe(paneId(sessionRef(2)))
    expect(marksOf(arrangement, paneId(sessionRef(2)))).toMatchObject({ maker: null, placed: true })
    expect(marksOf(arrangement, paneId(file('a'))).maker).toEqual(sessionRef(2))

    // Behind another in its strip it was not beside it, and one computer's never stands beside another's.
    expect(held(arrangementsFromTabs({ root: pane([sessionRef(1), sessionRef(2)]), focused: 0 }, facts)).c1).toHaveLength(1)
    expect(held(arrangementsFromTabs(row(pane([sessionRef(1)]), pane([sessionRef(2, 'h-build')])), facts)).c1).toHaveLength(1)
  })

  it('gives a tab to the session it is of, before the nearest', () => {
    const saved = { root: pane([sessionRef(1), file('a'), file('b'), sessionRef(2)], sessionRef(2)), focused: 0 }
    const claimOf = (ref: PaneRef, session: { id: number }): number => (ref.kind === 'file' && ref.path.endsWith('b') ? 3 - session.id : 0)
    expect(held(arrangementsFromTabs(saved, { ownerOf: owner, claimOf }))).toEqual({
      c1: [sessionRef(1), file('b')].map(paneId),
      c2: [sessionRef(2), file('a')].map(paneId)
    })
  })

  it('hands back the tabs that are pages', () => {
    const settings: SavedPane & PaneRef = { kind: 'settings' }
    const brought = arrangementsFromTabs({ root: pane([sessionRef(1), settings], settings), focused: 0 }, facts)
    expect(brought.pages).toEqual([settings])
    expect(brought.pageShown).toEqual(settings)
    expect(brought.shown).toBeNull()
    expect(arrangementsFromTabs(null, facts)).toEqual({ arrangements: [], shown: null, pages: [], pageShown: null })
  })

  it('reads a tab that was in two panes once, and a pane left empty by it as none', () => {
    const saved = row(pane([sessionRef(1)]), pane([sessionRef(1)]), pane([sessionRef(2), { kind: 'pulls' } as unknown as SavedPane]))
    const brought = arrangementsFromTabs({ ...saved, focused: 1 }, facts)
    expect(held(brought)).toEqual({ c1: [sessionRef(1), sessionRef(2)].map(paneId), c2: [paneId(sessionRef(2))] })
    expect(paneId(focusedPanel(brought.arrangements[brought.shown!]!.arrangement)!)).toBe(paneId(sessionRef(1)))
  })

  it('reads each older form: two panes and a divider, families, retired kinds and stored artifacts', () => {
    const two = upgradeSavedLayout({ groups: [pane([sessionRef(1)]), pane([file('a')])], focused: 1 }, 62)
    expect(held(arrangementsFromTabs(two, facts))).toEqual({ c1: [sessionRef(1), file('a')].map(paneId) })

    const tree = upgradeSavedLayout(
      {
        root: pane([
          sessionRef(1),
          { kind: 'history' } as unknown as SavedPane,
          { kind: 'content' } as unknown as SavedPane,
          { kind: 'content', shows: 'artifact', artifact: 'k3', on: 'h-build' }
        ]),
        focused: 0,
        families: { 'session:1': { order: [4] } }
      },
      null
    )
    expect(held(arrangementsFromTabs(tree, facts))).toEqual({
      c1: [paneId(sessionRef(1))],
      [OPEN_BEFORE_OWNER]: [paneId({ kind: 'artifact', artifact: 'k3', host: 'h-build' })]
    })
  })
})
