import { describe, expect, it } from 'vitest'
import { paneId, sessionRef, upgradeSavedLayout, type PaneRef, type SavedPane, type SavedPaneLayout } from '../panes'
import { arrangementsFromTabs, focusedPanel, OPEN_BEFORE_OWNER, panelsOf, type TabsBroughtOver } from '.'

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
const held = (brought: TabsBroughtOver): Record<string, string[]> =>
  Object.fromEntries(brought.arrangements.map((each) => [each.owner, panelsOf(each.arrangement).map(paneId)]))

describe('tabs brought over', () => {
  it('gives each session its arrangement, and the rest to the session in front of their pane', () => {
    const brought = arrangementsFromTabs(
      { root: pane([sessionRef(1), file('a'), sessionRef(2), PLUGIN], sessionRef(2)), focused: 0 },
      owner
    )
    expect(held(brought)).toEqual({ c1: [paneId(sessionRef(1))], c2: [sessionRef(2), file('a'), PLUGIN].map(paneId) })
    expect(brought.shown).toBe(1)
  })

  it('goes to the nearest session when none is in front: in the strip, then in the nearest pane', () => {
    const strip = arrangementsFromTabs(
      { root: pane([sessionRef(1), sessionRef(2), file('a')], file('a')), focused: 0 },
      owner
    )
    expect(held(strip)).toEqual({ c1: [paneId(sessionRef(1))], c2: [sessionRef(2), file('a')].map(paneId) })
    expect(paneId(focusedPanel(strip.arrangements[strip.shown!]!.arrangement)!)).toBe(paneId(file('a')))

    const saved = row(pane([sessionRef(1)]), pane([TERMINAL]), pane([sessionRef(2)]), pane([file('a')]))
    expect(held(arrangementsFromTabs(saved, owner))).toEqual({
      c1: [sessionRef(1), TERMINAL].map(paneId),
      c2: [sessionRef(2), file('a')].map(paneId)
    })
  })

  it('makes a group for each host when there is no session', () => {
    const brought = arrangementsFromTabs(row(pane([file('a')]), pane([file('b', 'h-build'), TERMINAL])), owner)
    expect(brought.arrangements.map(({ session, owner: by, host }) => [session, by, host])).toEqual([
      [null, OPEN_BEFORE_OWNER, 'local'],
      [null, OPEN_BEFORE_OWNER, 'h-build']
    ])
    expect(brought.arrangements.map(({ arrangement }) => panelsOf(arrangement).length)).toEqual([2, 1])
  })

  it('loses none of many, passes over a session with no owner, and joins two with one', () => {
    const files = Array.from({ length: 8 }, (_, at) => file(String(at)))
    const saved = { root: pane([sessionRef(1), sessionRef(2), sessionRef(3), ...files], sessionRef(1)), focused: 0 }
    const brought = arrangementsFromTabs(saved, (ref) => (ref.id === 1 ? null : 'same'))
    expect(held(brought)).toEqual({ same: [sessionRef(2), ...files].map(paneId) })
  })

  it('hands back the tabs that are pages', () => {
    const settings: SavedPane & PaneRef = { kind: 'settings' }
    const brought = arrangementsFromTabs({ root: pane([sessionRef(1), settings], settings), focused: 0 }, owner)
    expect(brought.pages).toEqual([settings])
    expect(brought.pageShown).toEqual(settings)
    expect(brought.shown).toBeNull()
    expect(arrangementsFromTabs(null, owner)).toEqual({ arrangements: [], shown: null, pages: [], pageShown: null })
  })

  it('reads each older form: two panes and a divider, families, retired kinds and stored artifacts', () => {
    const two = upgradeSavedLayout({ groups: [pane([sessionRef(1)]), pane([file('a')])], focused: 1 }, 62)
    expect(held(arrangementsFromTabs(two, owner))).toEqual({ c1: [sessionRef(1), file('a')].map(paneId) })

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
    expect(held(arrangementsFromTabs(tree, owner))).toEqual({
      c1: [sessionRef(1), { kind: 'artifact', artifact: 'k3', host: 'h-build' } as PaneRef].map(paneId)
    })
  })
})
