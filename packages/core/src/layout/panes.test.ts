import { describe, expect, it } from 'vitest'
import {
  activateTab,
  activeRef,
  closeTab,
  EMPTY_LAYOUT,
  fromSaved,
  hostOf,
  isPersistable,
  isSplit,
  neighbourAt,
  openTab,
  paneId,
  reconcile,
  replaceTab,
  resizeSplit,
  retitleTab,
  savedGroups,
  sessionRef,
  splitWith,
  toSaved,
  upgradeSavedLayout,
  type PaneLayout,
  type PaneNode,
  type PaneRef,
  type SavedPane,
  type SavedPaneGroup,
  type SavedPaneLayout,
  type SavedPaneNode
} from './panes'
import { LOCAL_HOST_KEY } from '../hosts'
import { validateSetting } from '../store/settings'

const session = (id: number): PaneRef => ({ kind: 'session', id })
const project = (path: string): PaneRef => ({ kind: 'project', path })
const BROWSER: PaneRef = { kind: 'browser' }
const HISTORY: PaneRef = { kind: 'agent', name: 'history' }
const ALPHA_DIR = 'C:\\work\\alpha'
const SETTINGS: PaneRef = { kind: 'settings' }
const PLANS: PaneRef = project('plans')
const LEAD: PaneRef = { kind: 'agent', name: 'lead' }
const plugin = (tab: string, params: Record<string, string | number | boolean> = {}, title: string | null = null): PaneRef => ({
  kind: 'plugin',
  plugin: 'sample',
  tab,
  params,
  title
})

/** A group of tabs, as a saved tree spells one. Browser tabs are let in for building live layouts. */
const g = (...tabs: PaneRef[]): SavedPaneGroup => ({ panes: tabs as SavedPane[], activeId: null })
const row = (children: SavedPaneNode[], sizes = children.map(() => 1 / children.length)): SavedPaneNode => ({
  axis: 'row',
  children,
  sizes
})
const column = (children: SavedPaneNode[], sizes = children.map(() => 1 / children.length)): SavedPaneNode => ({
  axis: 'column',
  children,
  sizes
})

/** A live layout, its groups numbered 1, 2, ... in reading order, focused on the one at `focused`. */
const layoutOf = (root: SavedPaneNode, focused = 0): PaneLayout => fromSaved({ root, focused })

/** The ids in each group in reading order, front tab marked with `*`, focused group with `>`. */
function shape(layout: PaneLayout): string[] {
  return layout.groups.map((group) => {
    const front = activeRef(group)
    const ids = group.tabs.map((ref) => (ref === front ? `*${paneId(ref)}` : paneId(ref)))
    return `${group.id === layout.focused ? '>' : ' '}${ids.join(' ')}`
  })
}

/** The tree by group id: `row(1, column(2, 3))`. */
function tree(node: PaneNode): string {
  return isSplit(node) ? `${node.axis}(${node.children.map(tree).join(', ')})` : String(node.group)
}

/** Every split's shares, depth first, to three places. */
function sizes(node: PaneNode): number[][] {
  if (!isSplit(node)) return []
  return [node.sizes.map((size) => Math.round(size * 1000) / 1000), ...node.children.flatMap(sizes)]
}

describe('paneId', () => {
  it('keeps the shapes the drivers address tabs by', () => {
    expect(paneId(session(12))).toBe('session:12')
    expect(paneId(project('C:\\work\\a#b:c'))).toBe('project:C:\\work\\a#b:c')
    expect(paneId(BROWSER)).toBe('browser')
    expect(paneId({ kind: 'browser', page: 3 })).toBe('browser:3')
    expect(paneId(HISTORY)).toBe('agent:history')
    expect(paneId({ kind: 'terminal', id: 4, path: ALPHA_DIR })).toBe('terminal:4')
  })

  it('writes down a terminal tab once its host has said which terminal it shows and when that started', () => {
    expect(isPersistable({ kind: 'terminal', id: 4, path: ALPHA_DIR })).toBe(false)
    expect(isPersistable({ kind: 'terminal', id: 4, path: ALPHA_DIR, pterm: 9 })).toBe(false)
    expect(isPersistable({ kind: 'terminal', id: 4, path: ALPHA_DIR, pterm: 9, startedAtMs: 5 })).toBe(true)
    expect(isPersistable(session(12))).toBe(true)
  })

  it('names a plugin tab by its parameters, in one spelling whatever order they were given in', () => {
    expect(paneId(plugin('detail'))).toBe('plugin:sample/detail')
    expect(paneId(plugin('run', { run: 7, live: true }))).toBe('plugin:sample/run?{"live":true,"run":7}')
    expect(paneId(plugin('run', { live: true, run: 7 }))).toBe(paneId(plugin('run', { run: 7, live: true })))
    expect(paneId(plugin('run', { run: 8 }))).not.toBe(paneId(plugin('run', { run: 7 })))
    // The title is what the tab is called, not which tab it is.
    expect(paneId(plugin('detail', {}, 'Renamed'))).toBe('plugin:sample/detail')
  })
})

describe('retitleTab', () => {
  it('renames a plugin tab in place, moving nothing', () => {
    const layout = layoutOf(row([g(HISTORY, plugin('run', { run: 1 })), g(SETTINGS)]), 1)
    const renamed = retitleTab(layout, 'plugin:sample/run?{"run":1}', 'Run 1')
    expect(renamed.groups[0]!.tabs[1]).toEqual(plugin('run', { run: 1 }, 'Run 1'))
    expect(shape(renamed)).toEqual(shape(layout))
    expect(retitleTab(renamed, 'plugin:sample/run?{"run":1}', null).groups[0]!.tabs[1]).toEqual(plugin('run', { run: 1 }))
  })

  it('leaves every other tab, a missing one and an unchanged title alone', () => {
    const layout = layoutOf(row([g(HISTORY, plugin('detail', {}, 'Same'))]))
    expect(retitleTab(layout, 'agent:history', 'Nope')).toBe(layout)
    expect(retitleTab(layout, 'plugin:sample/gone', 'Nope')).toBe(layout)
    expect(retitleTab(layout, 'plugin:sample/detail', 'Same')).toBe(layout)
  })
})

describe('replaceTab', () => {
  const draft: PaneRef = { kind: 'agent-draft', id: 1, copyOf: 'worker' }
  const lead: PaneRef = { kind: 'agent', name: 'lead' }

  it('makes a new agent page its agent in place, in front if it was', () => {
    const layout = layoutOf(row([g(HISTORY, draft), g(SETTINGS)]), 1)
    const saved = replaceTab(layout, 'agent-draft:1', lead)
    expect(saved.groups[0]!.tabs).toEqual([HISTORY, lead])
    expect(saved.groups[0]!.activeId).toBe('agent:lead')
    expect(saved.focused).toBe(layout.focused)
  })

  it('closes the old tab and fronts the one there already, and leaves a missing one alone', () => {
    const layout = layoutOf(row([g(lead, draft)]))
    const saved = replaceTab(layout, 'agent-draft:1', lead)
    expect(saved.groups[0]!.tabs).toEqual([lead])
    expect(replaceTab(layout, 'agent:gone', lead)).toBe(layout)
  })

  it('names an agent tab by host and keeps a new page out of the saved layout', () => {
    expect(paneId({ kind: 'agent', name: 'worker', host: 'box' })).toBe('host:box/agent:worker')
    expect(isPersistable(lead)).toBe(true)
    expect(isPersistable(draft)).toBe(false)
  })
})

describe('openTab', () => {
  it('opens an agent as a page tab in the focused pane, and fronts it where it is already open', () => {
    const lead: PaneRef = { kind: 'agent', name: 'lead' }
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS)]), 1)
    const opened = openTab(layout, lead)
    expect(opened.groups[1]!.tabs).toEqual([SETTINGS, lead])
    expect(opened.groups[1]!.activeId).toBe('agent:lead')
    expect(opened.groups[0]!.tabs).toEqual([HISTORY])
    const again = openTab({ ...opened, focused: opened.groups[0]!.id }, lead)
    expect(again.groups.flatMap((group) => group.tabs)).toEqual([HISTORY, SETTINGS, lead])
    expect(again.focused).toBe(opened.groups[1]!.id)
  })

  it('appends to the focused group and brings the tab to the front', () => {
    const layout = openTab(openTab(EMPTY_LAYOUT, HISTORY), session(1))
    expect(shape(layout)).toEqual(['>agent:history *session:1'])
  })

  it('activates a tab that is already open instead of opening it twice', () => {
    const layout = layoutOf(row([g(HISTORY, session(1)), g(SETTINGS)]), 1)
    expect(shape(openTab(layout, HISTORY))).toEqual(['>*agent:history session:1', ' *settings'])
  })

  it('opens into the group asked for by id, and the focused one when that group is gone', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS)]), 0)
    expect(shape(openTab(layout, PLANS, 2))).toEqual([' *agent:history', '>settings *project:plans'])
    expect(shape(openTab(layout, PLANS, 9))).toEqual(['>agent:history *project:plans', ' *settings'])
  })
})

describe('closeTab', () => {
  it('hands the front to the neighbour that slides into its place', () => {
    const layout = activateTab(layoutOf(g(HISTORY, SETTINGS, PLANS)), 'settings')
    expect(shape(closeTab(layout, 'settings'))).toEqual(['>agent:history *project:plans'])
  })

  it('takes the left neighbour when the last tab closes', () => {
    const layout = layoutOf(g(HISTORY, SETTINGS))
    expect(shape(closeTab(layout, 'settings'))).toEqual(['>*agent:history'])
  })

  it('leaves the front alone when a background tab closes', () => {
    const layout = layoutOf(g(HISTORY, SETTINGS, PLANS))
    expect(shape(closeTab(layout, 'agent:history'))).toEqual(['>settings *project:plans'])
  })

  it('drops a group that empties, giving its room and the focus to the pane before it', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS), g(PLANS)], [0.2, 0.3, 0.5]), 1)
    const closed = closeTab(layout, 'settings')
    expect(shape(closed)).toEqual(['>*agent:history', ' *project:plans'])
    expect(tree(closed.root)).toBe('row(1, 3)')
    expect(sizes(closed.root)).toEqual([[0.5, 0.5]])
  })

  it('gives a first pane’s room to the one after it', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS), g(PLANS)], [0.2, 0.3, 0.5]), 0)
    const closed = closeTab(layout, 'agent:history')
    expect(shape(closed)).toEqual(['>*settings', ' *project:plans'])
    expect(sizes(closed.root)).toEqual([[0.5, 0.5]])
  })

  it('collapses a split left holding one pane into that pane', () => {
    const layout = layoutOf(row([g(HISTORY), column([g(SETTINGS), g(PLANS)])]))
    const closed = closeTab(layout, 'project:plans')
    expect(tree(closed.root)).toBe('row(1, 2)')
    expect(shape(closed)).toEqual(['>*agent:history', ' *settings'])
  })

  it('leaves one empty group, keeping its id, when the last tab in the window closes', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS)]), 1)
    const closed = closeTab(closeTab(layout, 'agent:history'), 'settings')
    expect(closed.groups).toEqual([{ id: 2, tabs: [], activeId: null }])
    expect(closed.root).toEqual({ group: 2 })
    expect(closed.focused).toBe(2)
  })
})

describe('splitWith', () => {
  const lone = layoutOf(g(HISTORY, SETTINGS))

  it('opens a new pane on the side the tab was dropped, holding it, focused', () => {
    const right = splitWith(lone, 'settings', 1, 'right')
    expect(tree(right.root)).toBe('row(1, 2)')
    expect(shape(right)).toEqual([' *agent:history', '>*settings'])
    expect(sizes(right.root)).toEqual([[0.5, 0.5]])

    expect(tree(splitWith(lone, 'settings', 1, 'left').root)).toBe('row(2, 1)')
    expect(tree(splitWith(lone, 'settings', 1, 'bottom').root)).toBe('column(1, 2)')
    expect(tree(splitWith(lone, 'settings', 1, 'top').root)).toBe('column(2, 1)')
  })

  it('takes half of the room the pane it was dropped on had, in the same split', () => {
    const layout = layoutOf(row([g(HISTORY, SETTINGS), g(PLANS)], [0.6, 0.4]))
    const split = splitWith(layout, 'settings', 2, 'right')
    expect(tree(split.root)).toBe('row(1, 2, 3)')
    expect(sizes(split.root)).toEqual([[0.6, 0.2, 0.2]])
  })

  it('nests a split across the other axis', () => {
    const layout = layoutOf(row([g(HISTORY, SETTINGS), g(PLANS)]))
    const split = splitWith(layout, 'settings', 2, 'bottom')
    expect(tree(split.root)).toBe('row(1, column(2, 3))')
    expect(shape(split)).toEqual([' *agent:history', ' *project:plans', '>*settings'])
  })

  it('will not split a pane’s only tab off from that pane', () => {
    const layout = layoutOf(row([g(HISTORY), g(PLANS)]))
    expect(splitWith(layout, 'project:plans', 2, 'left')).toBe(layout)
  })

  it('moves another pane’s only tab, and that pane’s room goes beside it', () => {
    const layout = layoutOf(row([g(HISTORY), g(PLANS)]))
    const split = splitWith(layout, 'project:plans', 1, 'left')
    expect(tree(split.root)).toBe('row(3, 1)')
    expect(sizes(split.root)).toEqual([[0.25, 0.75]])
    expect(shape(split)).toEqual(['>*project:plans', ' *agent:history'])
  })

  it('ignores a tab nobody holds and a pane that does not exist', () => {
    expect(splitWith(lone, 'project:plans', 1, 'right')).toBe(lone)
    expect(splitWith(lone, 'settings', 7, 'right')).toBe(lone)
  })
})

describe('neighbourAt', () => {
  // 1 | 2
  //   |---
  //   | 3
  const grid = layoutOf(row([g(HISTORY), column([g(SETTINGS), g(PLANS)], [0.3, 0.7])]))

  it('finds the pane across each side, preferring the one sharing most of it', () => {
    expect(neighbourAt(grid, 1, 'right')).toBe(3)
    expect(neighbourAt(grid, 2, 'left')).toBe(1)
    expect(neighbourAt(grid, 3, 'left')).toBe(1)
    expect(neighbourAt(grid, 2, 'bottom')).toBe(3)
    expect(neighbourAt(grid, 3, 'top')).toBe(2)
    expect(neighbourAt(grid, 2, 'top')).toBeNull()
    expect(neighbourAt(grid, 1, 'left')).toBeNull()
  })

  it('takes the first in reading order on a tie', () => {
    const even = layoutOf(row([g(HISTORY), column([g(SETTINGS), g(PLANS)])]))
    expect(neighbourAt(even, 1, 'right')).toBe(2)
  })
})

describe('resizeSplit', () => {
  const layout = layoutOf(row([g(HISTORY), column([g(SETTINGS), g(PLANS)])]))

  it('sets the shares of the split a path names', () => {
    expect(sizes(resizeSplit(layout, [], [0.3, 0.7]).root)).toEqual([[0.3, 0.7], [0.5, 0.5]])
    expect(sizes(resizeSplit(layout, [1], [0.25, 0.75]).root)).toEqual([[0.5, 0.5], [0.25, 0.75]])
  })

  it('leaves the layout alone when the path no longer names a split of that many', () => {
    expect(resizeSplit(layout, [0], [0.5, 0.5])).toBe(layout)
    expect(resizeSplit(layout, [], [0.2, 0.3, 0.5])).toBe(layout)
    expect(resizeSplit(layout, [4], [0.5, 0.5])).toBe(layout)
  })
})

describe('reconcile', () => {
  it('drops tabs whose thing is gone and appends what has no tab to the focused group', () => {
    const layout = layoutOf(row([g(HISTORY, session(1)), g(session(2))]), 0)
    const reconciled = reconcile(
      layout,
      (ref) => ref.kind !== 'session' || ref.id !== 1,
      [session(2), session(3), BROWSER]
    )
    expect(shape(reconciled)).toEqual(['>agent:history session:3 *browser', ' *session:2'])
  })

  it('appends each extra once, however often it is offered', () => {
    const reconciled = reconcile(EMPTY_LAYOUT, () => true, [session(1), session(1)])
    expect(shape(reconciled)).toEqual(['>*session:1'])
  })

  it('closes a group whose every tab is gone, and its room goes beside it', () => {
    const layout = layoutOf(row([g(HISTORY), g(session(2)), g(SETTINGS)], [0.2, 0.3, 0.5]), 0)
    const reconciled = reconcile(layout, (ref) => ref.kind !== 'session', [])
    expect(shape(reconciled)).toEqual(['>*agent:history', ' *settings'])
    expect(sizes(reconciled.root)).toEqual([[0.5, 0.5]])
  })
})

describe('toSaved and fromSaved', () => {
  it('writes a plugin tab down with its parameters and title, and reads it back the same', () => {
    const layout = layoutOf(row([g(HISTORY, plugin('run', { run: 4 }, 'Run 4'))]))
    const saved = toSaved(layout)
    expect(saved.root).toEqual({
      panes: [HISTORY, plugin('run', { run: 4 }, 'Run 4')],
      activeId: 'plugin:sample/run?{"run":4}'
    })
    expect(shape(fromSaved(saved))).toEqual(shape(layout))
  })

  it('writes down the tree, its shares, and pages and sessions in their groups', () => {
    const layout = activateTab(
      layoutOf(
        row([g(project('C:\\a'), session(4), BROWSER), column([g(HISTORY, { kind: 'restore' }), g(SETTINGS)], [0.4, 0.6])], [0.7, 0.3]),
        0
      ),
      'browser'
    )
    expect(toSaved(layout)).toEqual({
      root: {
        axis: 'row',
        children: [
          { panes: [project('C:\\a'), session(4)], activeId: null },
          {
            axis: 'column',
            children: [
              { panes: [HISTORY], activeId: null },
              { panes: [SETTINGS], activeId: 'settings' }
            ],
            sizes: [0.4, 0.6]
          }
        ],
        sizes: [0.7, 0.3]
      },
      focused: 0
    })
  })

  it('writes down no group with nothing in it worth keeping, its room and focus going beside it', () => {
    const layout = layoutOf(row([g(HISTORY), g(BROWSER), g(SETTINGS)], [0.2, 0.3, 0.5]), 1)
    expect(toSaved(layout)).toEqual({
      root: {
        axis: 'row',
        children: [
          { panes: [HISTORY], activeId: 'agent:history' },
          { panes: [SETTINGS], activeId: 'settings' }
        ],
        sizes: [0.5, 0.5]
      },
      focused: 0
    })
  })

  it('writes the empty window as one empty group', () => {
    expect(toSaved(EMPTY_LAYOUT)).toEqual({ root: { panes: [], activeId: null }, focused: 0 })
    expect(toSaved(layoutOf(g(BROWSER)))).toEqual({ root: { panes: [], activeId: null }, focused: 0 })
  })

  it('reads back what it wrote, and writes that again unchanged', () => {
    const layout = layoutOf(
      row([g(HISTORY, LEAD), column([g(SETTINGS), row([g(PLANS), g(project('C:\\b'))], [0.3, 0.7])], [0.45, 0.55])], [0.37, 0.63]),
      3
    )
    const saved = toSaved(layout)
    const again = toSaved(fromSaved(JSON.parse(JSON.stringify(saved)) as SavedPaneLayout))
    expect(JSON.stringify(again)).toBe(JSON.stringify(saved))
    expect(saved.focused).toBe(3)
  })

  it('tidies a hand-edited tree: a split of one, a split inside its own axis, shares not summing to one', () => {
    const layout = fromSaved({
      root: {
        axis: 'row',
        children: [
          { axis: 'column', children: [g(HISTORY)], sizes: [1] },
          { axis: 'row', children: [g(SETTINGS), g(PLANS)], sizes: [1, 3] }
        ],
        sizes: [2, 2]
      },
      focused: 0
    } as SavedPaneLayout)
    expect(tree(layout.root)).toBe('row(1, 2, 3)')
    expect(sizes(layout.root)).toEqual([[0.5, 0.125, 0.375]])
  })

  it('shares a split evenly when its shares are missing or unusable', () => {
    const layout = fromSaved({
      root: { axis: 'row', children: [g(HISTORY), g(SETTINGS)], sizes: [0.5] },
      focused: 0
    })
    expect(sizes(layout.root)).toEqual([[0.5, 0.5]])
  })

  it('drops tab kinds an older build wrote and keeps the rest of its group', () => {
    const retired = [
      { kind: 'content' },
      { kind: 'pulls' },
      { kind: 'pr', repoPath: 'C:\\r', number: 7 },
      { kind: 'sessions' }
    ] as unknown as SavedPane[]
    const layout = fromSaved({
      root: { panes: [HISTORY, ...retired, SETTINGS], activeId: 'pulls' },
      focused: 0
    })
    expect(shape(layout)).toEqual(['>agent:history *settings'])
  })

  it('stores an artifact’s tab under a kind an older build accepts and drops, and reads it back', () => {
    const tabs: PaneRef[] = [
      { kind: 'artifacts' },
      { kind: 'artifact', artifact: 'ab12' },
      { kind: 'artifact', artifact: 'ab12', host: 'build-box' }
    ]
    const layout = tabs.reduce((current, ref) => openTab(current, ref), layoutOf(g(SETTINGS), 0))
    const written = toSaved(layout)
    expect(written.root).toEqual({
      panes: [
        SETTINGS,
        { kind: 'content', shows: 'artifacts' },
        { kind: 'content', shows: 'artifact', artifact: 'ab12' },
        { kind: 'content', shows: 'artifact', artifact: 'ab12', on: 'build-box' }
      ],
      activeId: 'host:build-box/artifact:ab12'
    })
    expect(validateSetting('paneLayout', written)).toBeNull()
    const bad = (tab: object) => ({ root: { panes: [tab], activeId: null }, focused: 0 })
    expect(validateSetting('paneLayout', bad({ kind: 'content', shows: 'artifact' }))).toContain("an artifact's id")
    expect(validateSetting('paneLayout', bad({ kind: 'content', shows: 'other' }))).toContain('what a content tab shows')
    expect(shape(fromSaved(written))).toEqual(['>settings artifacts artifact:ab12 *host:build-box/artifact:ab12'])
  })

  it('stores a project’s Files under a kind an older build accepts and drops, and reads it back', () => {
    const here: PaneRef = { kind: 'files', root: ALPHA_DIR }
    const there: PaneRef = { kind: 'files', root: '/srv/app', host: 'build-box' }
    const written = toSaved(layoutOf(row([g(here), g(there)]), 0))
    expect(written.root).toMatchObject({
      children: [
        { panes: [{ kind: 'content', files: ALPHA_DIR }], activeId: `files:${ALPHA_DIR}` },
        { panes: [{ kind: 'content', files: '/srv/app', on: 'build-box' }], activeId: 'host:build-box/files:/srv/app' }
      ]
    })
    expect(validateSetting('paneLayout', written)).toBeNull()
    expect(validateSetting('paneLayout', { root: { panes: [{ kind: 'content', files: ' ' }], activeId: null }, focused: 0 })).toContain("a project's folder")
    expect(fromSaved(written).groups.map((group) => group.tabs)).toEqual([[here], [there]])
  })

  it('opens a layout that had a History tab without it: History is a palette now', () => {
    const history = { kind: 'history' } as unknown as PaneRef
    const layout = fromSaved({ root: row([g(SETTINGS, history), g(history)]), focused: 0 })
    expect(shape(layout)).toEqual(['>*settings'])
  })

  it('never writes a conversation tab down, and names it by its conversation', () => {
    const tab: PaneRef = { kind: 'conversation', sessionId: 'AB12', title: 'Rate limits', project: '/work/api' }
    expect(isPersistable(tab)).toBe(false)
    expect(paneId(tab)).toBe('conversation:ab12')
    const layout = openTab(layoutOf(g(SETTINGS), 0), tab)
    const renamed = retitleTab(layout, 'conversation:ab12', 'Rate limits: per key')
    expect(renamed.groups.flatMap((group) => group.tabs).find((each) => each.kind === 'conversation')).toMatchObject({
      title: 'Rate limits: per key'
    })
    expect(retitleTab(renamed, 'conversation:ab12', null)).toBe(renamed)
  })

  it('opens a layout that had a Config tab without it, the rest where it was', () => {
    const config = { kind: 'config' } as unknown as PaneRef
    const layout = fromSaved({
      root: row([g(HISTORY, config, SETTINGS), g(config)]),
      focused: 0
    })
    expect(shape(layout)).toEqual(['>agent:history *settings'])
    const active = fromSaved({ root: { panes: [HISTORY, config] as SavedPane[], activeId: 'config' }, focused: 0 })
    expect(shape(active)).toEqual(['>*agent:history'])
  })

  it('restores a group of only sessions as no group at all, once nothing hosts them', () => {
    const layout = fromSaved({ root: row([g(HISTORY), g(session(4))]), focused: 1 })
    const reconciled = reconcile(layout, (ref) => ref.kind !== 'session', [])
    expect(shape(reconciled)).toEqual(['>*agent:history'])
  })

  it('reads null as the empty window', () => {
    expect(fromSaved(null)).toEqual(EMPTY_LAYOUT)
  })

  it('lists a saved layout’s groups in reading order', () => {
    const saved = { root: row([g(HISTORY), column([g(SETTINGS), g(PLANS)])]), focused: 0 }
    expect(savedGroups(saved).map((group) => group.panes.map((pane) => paneId(pane)))).toEqual([
      ['agent:history'],
      ['settings'],
      ['project:plans']
    ])
    expect(savedGroups(null)).toEqual([])
  })
})

describe('upgradeSavedLayout', () => {
  it('leaves out the arrangements of children an older build wrote beside the tree', () => {
    const tree = { root: g(HISTORY), focused: 0 }
    expect(upgradeSavedLayout({ ...tree, families: { 'session:1': { order: [2] } } }, null)).toEqual(tree)
  })

  const A = g(HISTORY)
  const B = g(SETTINGS)

  it('leaves a tree alone', () => {
    const saved: SavedPaneLayout = { root: row([A, B]), focused: 1 }
    expect(upgradeSavedLayout(saved, 70)).toBe(saved)
  })

  it('reads one or two groups side by side as the row they were', () => {
    expect(upgradeSavedLayout({ groups: [A], focused: 0 }, 70)).toEqual({ root: A, focused: 0 })
    expect(upgradeSavedLayout({ groups: [A, B], focused: 1 }, 70)).toEqual({
      root: { axis: 'row', children: [A, B], sizes: [0.30000000000000004, 0.7] },
      focused: 1
    })
  })

  it('reads an unusable divider as the old default', () => {
    for (const split of [null, '62', 0, 100, Number.NaN]) {
      expect(upgradeSavedLayout({ groups: [A, B], focused: 0 }, split)).toEqual({
        root: { axis: 'row', children: [A, B], sizes: [0.55, 0.45] },
        focused: 0
      })
    }
  })

  it('reads anything else as no layout', () => {
    for (const value of [null, 'agent:history', [], {}, { groups: [] }, { panes: [] }]) {
      expect(upgradeSavedLayout(value, 45)).toBeNull()
    }
  })
})

describe('tabs on more than one host', () => {
  const BUILD = 'h-build'
  const remote = (id: number, host = BUILD): PaneRef => ({ kind: 'session', id, host })
  const remoteProject = (path: string): PaneRef => ({ kind: 'project', path, host: BUILD })

  it('keeps this PC’s ids and gives another host’s tabs ids of their own, even for the same number or path', () => {
    expect(paneId(session(5))).toBe('session:5')
    expect(paneId(remote(5))).toBe('host:h-build/session:5')
    expect(paneId(remote(5))).not.toBe(paneId(session(5)))
    expect(paneId(remote(5, 'h-lab'))).not.toBe(paneId(remote(5)))
    expect(paneId(remoteProject('/srv/app'))).toBe('host:h-build/project:/srv/app')
    // A host whose id holds the separators still makes one unambiguous id.
    expect(paneId({ kind: 'session', id: 5, host: 'a/b:c' })).toBe('host:a%2Fb%3Ac/session:5')
    // A tab naming this PC's own key is this PC's tab.
    expect(paneId({ kind: 'session', id: 5, host: LOCAL_HOST_KEY })).toBe('session:5')
    expect(hostOf(session(5))).toBe(LOCAL_HOST_KEY)
    expect(hostOf(remote(5))).toBe(BUILD)
    expect(sessionRef(5)).toEqual({ kind: 'session', id: 5 })
    expect(sessionRef(5, BUILD)).toEqual({ kind: 'session', id: 5, host: BUILD })
  })

  it('keeps each tab’s host through being written down and read back, and a layout saved before reads as this PC’s', () => {
    const layout = layoutOf(row([g(session(5), remote(5)), g(remoteProject('/srv/app'), project('/work/a'))]), 1)
    const saved = toSaved(layout)
    expect(savedGroups(saved).map((group) => group.panes)).toEqual([
      [session(5), remote(5)],
      [remoteProject('/srv/app'), project('/work/a')]
    ])
    expect(shape(fromSaved(saved))).toEqual(shape(layout))

    const before: SavedPaneLayout = { root: g(session(5), project('/work/a')), focused: 0 }
    expect(fromSaved(before).groups[0]!.tabs.map(hostOf)).toEqual([LOCAL_HOST_KEY, LOCAL_HOST_KEY])
  })

  it('reconciles another host’s tab as a tab of its own beside this PC’s with the same number', () => {
    const layout = layoutOf(g(session(5)), 0)
    const reconciled = reconcile(layout, () => true, [remote(5), session(5)])
    expect(shape(reconciled)).toEqual(['>*session:5 host:h-build/session:5'])
  })
})
