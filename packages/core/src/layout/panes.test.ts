import { describe, expect, it } from 'vitest'
import {
  activateTab,
  activeRef,
  besideOf,
  closeGroup,
  closeTab,
  cycleTab,
  EMPTY_LAYOUT,
  findTab,
  focusGroup,
  fromSaved,
  hostOf,
  isPersistable,
  isSessionOn,
  isSplit,
  moveTab,
  neighbourAt,
  notOpenHere,
  openBeside,
  openBesideAsPreview,
  openFile,
  openTabWithPreview,
  openTab,
  paneId,
  placeBeside,
  placeIn,
  placeRestored,
  reconcile,
  replaceSessionTabs,
  replaceTab,
  resizeSplit,
  retitleTab,
  savedGroups,
  sendBeside,
  sessionRef,
  sessionTabIds,
  splitWith,
  toSaved,
  unplacedSessionTabs,
  upgradeSavedLayout,
  visibleTabs,
  type FileRef,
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
const SESSIONS: PaneRef = { kind: 'sessions' }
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

describe('moveTab', () => {
  it('reorders within a group, counting the target after the tab has left', () => {
    const layout = layoutOf(g(HISTORY, SETTINGS, PLANS))
    expect(shape(moveTab(layout, 'agent:history', 1, 2))).toEqual(['>settings project:plans *agent:history'])
    expect(shape(moveTab(layout, 'project:plans', 1, 0))).toEqual(['>*project:plans agent:history settings'])
  })

  it('moves a tab to another group, in front there, and focuses it', () => {
    const layout = layoutOf(row([g(HISTORY, SETTINGS), g(PLANS)]), 0)
    expect(shape(moveTab(layout, 'agent:history', 2, 0))).toEqual([' *settings', '>*agent:history project:plans'])
  })

  it('collapses when the tab leaves a group empty', () => {
    const layout = layoutOf(row([g(HISTORY), g(PLANS)]), 0)
    const moved = moveTab(layout, 'agent:history', 2, 1)
    expect(shape(moved)).toEqual(['>project:plans *agent:history'])
    expect(moved.root).toEqual({ group: 2 })
  })

  it('ignores a tab nobody holds and a group that does not exist', () => {
    const layout = layoutOf(g(HISTORY))
    expect(moveTab(layout, 'settings', 1, 0)).toBe(layout)
    expect(moveTab(layout, 'agent:history', 5, 0)).toBe(layout)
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

  it('never reuses an id, so a pane held across an await cannot become another', () => {
    const layout = layoutOf(row([g(HISTORY), g(PLANS, SETTINGS)]))
    const closed = closeGroup(layout, 1)
    const split = splitWith(closed, 'settings', 2, 'right')
    expect(split.groups.map((group) => group.id)).toEqual([2, 3])
  })

  it('ignores a tab nobody holds and a pane that does not exist', () => {
    expect(splitWith(lone, 'project:plans', 1, 'right')).toBe(lone)
    expect(splitWith(lone, 'settings', 7, 'right')).toBe(lone)
  })
})

describe('neighbourAt and besideOf', () => {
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

  it('means right, then left, then below, then above, and nothing for a pane alone', () => {
    expect(besideOf(grid, 1)).toBe(3)
    expect(besideOf(grid, 2)).toBe(1)
    const stacked = layoutOf(column([g(HISTORY), g(SETTINGS)]))
    expect(besideOf(stacked, 1)).toBe(2)
    expect(besideOf(stacked, 2)).toBe(1)
    expect(besideOf(layoutOf(g(HISTORY)), 1)).toBeNull()
  })
})

describe('sendBeside', () => {
  it('splits the focused front tab into a new pane on the right', () => {
    const layout = layoutOf(g(HISTORY, SETTINGS))
    const sent = sendBeside(layout)
    expect(shape(sent)).toEqual([' *agent:history', '>*settings'])
    expect(tree(sent.root)).toBe('row(1, 2)')
  })

  it('appends to the other pane when there are two, from either side', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS, PLANS)]), 1)
    expect(shape(sendBeside(layout))).toEqual(['>agent:history *project:plans', ' *settings'])
    expect(shape(sendBeside(focusGroup(layout, 1)))).toEqual(['>settings project:plans *agent:history'])
  })

  it('goes to the pane on the right of the middle one of three', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS, SESSIONS), g(PLANS)]), 1)
    expect(shape(sendBeside(layout))).toEqual([' *agent:history', ' *settings', '>project:plans *sessions'])
  })

  it('does nothing to a lone tab in a lone pane', () => {
    const layout = layoutOf(g(HISTORY))
    expect(sendBeside(layout)).toBe(layout)
  })
})

describe('placeBeside', () => {
  it('opens a pane on the right for the tab when there is one', () => {
    const layout = layoutOf(g(HISTORY))
    expect(shape(placeBeside(layout, session(1)))).toEqual([' *agent:history', '>*session:1'])
  })

  it('appends to the pane beside the focused one when there are two', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS)]), 1)
    expect(shape(placeBeside(layout, session(1)))).toEqual(['>agent:history *session:1', ' *settings'])
  })

  it('moves a tab reconcile already put in the focused pane', () => {
    const layout = reconcile(layoutOf(g(HISTORY)), () => true, [session(1)])
    expect(shape(placeBeside(layout, session(1)))).toEqual([' *agent:history', '>*session:1'])
  })

  it('leaves a tab alone in an otherwise empty window', () => {
    expect(shape(placeBeside(EMPTY_LAYOUT, session(1)))).toEqual(['>*session:1'])
  })
})

describe('placeIn', () => {
  const layout = layoutOf(row([g(HISTORY), g(SETTINGS)]), 0)

  it('lands in the pane asked for, not the focused one, and focuses it', () => {
    expect(shape(placeIn(layout, session(1), 2))).toEqual([' *agent:history', '>settings *session:1'])
  })

  it('lands in the focused pane when that is the one asked for', () => {
    expect(shape(placeIn(layout, session(1), 1))).toEqual(['>agent:history *session:1', ' *settings'])
  })

  it('moves a tab reconcile already put in the focused pane', () => {
    const reconciled = reconcile(layout, () => true, [session(1)])
    expect(shape(placeIn(reconciled, session(1), 2))).toEqual([' *agent:history', '>settings *session:1'])
  })

  it('opens into a lone empty pane', () => {
    expect(shape(placeIn(EMPTY_LAYOUT, session(1), 1))).toEqual(['>*session:1'])
  })

  it('falls back to the focused pane when the one asked for has gone', () => {
    expect(shape(placeIn(layout, session(1), 9))).toEqual(['>agent:history *session:1', ' *settings'])
  })
})

describe('openBeside', () => {
  const file = (path: string): PaneRef => ({ kind: 'file', root: ALPHA_DIR, path: `${ALPHA_DIR}/${path}` })

  it('opens a new pane on the right of a lone pane and leaves the focus in the session', () => {
    const layout = layoutOf(g(session(1)))
    const opened = openBeside(layout, file('main.rs'), 'session:1')
    expect(shape(opened)).toEqual(['>*session:1', ` *file:${ALPHA_DIR}/main.rs`])
    expect(tree(opened.root)).toBe('row(1, 2)')
  })

  it('opens beside the anchor, and in a pane of its own when the pane beside is the focused one', () => {
    // The session is in the right pane; the user is in the left one.
    const layout = layoutOf(row([g(SETTINGS), g(session(1), PLANS)]), 0)
    const back = focusGroup(activateTab(layout, 'session:1'), 1)
    const opened = openBeside(back, SESSIONS, 'session:1')
    expect(shape(opened)).toEqual(['>*settings', ' *session:1 project:plans', ' *sessions'])
    expect(tree(opened.root)).toBe('row(1, 2, 3)')
    // The anchor's neighbour is the focused pane: a pane of its own, between them.
    const three = focusGroup(layoutOf(row([g(session(1)), g(SETTINGS), g(BROWSER)]), 0), 2)
    expect(shape(openBeside(three, PLANS, 'session:1'))).toEqual([' *session:1', ' *project:plans', '>*settings', ' *browser'])
  })

  it('leaves every other pane as it was, the focused one included', () => {
    const layout = layoutOf(row([g(session(1)), g(SETTINGS, PLANS), g(BROWSER)]), 0)
    const opened = openBeside(layout, file('a.ts'), 'session:1')
    expect(shape(opened)).toEqual(['>*session:1', ` settings project:plans *file:${ALPHA_DIR}/a.ts`, ' *browser'])
    expect(opened.root).toEqual(layout.root)
  })

  it('brings a tab already open elsewhere to the front where it is', () => {
    const layout = layoutOf(row([g(session(1)), g(SETTINGS, PLANS)]), 0)
    const opened = openBeside(layout, SETTINGS, 'session:1')
    expect(shape(opened)).toEqual(['>*session:1', ' *settings project:plans'])
    // Already in front: the very same layout.
    expect(openBeside(opened, SETTINGS, 'session:1')).toBe(opened)
  })

  it('never changes the focused pane’s front tab: one behind it there moves beside, one in front of it stays', () => {
    // The user types in the session; the file is open behind it in the same pane.
    const typing = activateTab(layoutOf(row([g(session(1), PLANS), g(SETTINGS)]), 0), 'session:1')
    const anchoredElsewhere = openBeside(typing, PLANS, null)
    expect(shape(anchoredElsewhere)).toEqual(['>*session:1', ' settings *project:plans'])
    // The caller's tab is in another pane, and the file is behind the focused one's front.
    const caller = focusGroup(layoutOf(row([g(session(2)), g(session(1), PLANS)]), 1), 2)
    const moved = openBeside(activateTab(caller, 'session:1'), PLANS, 'session:2')
    expect(shape(moved)).toEqual([' *session:2', ' *project:plans', '>*session:1'])
    // Already in front where the keyboard is: nothing moves.
    const shown = layoutOf(row([g(session(2)), g(PLANS)]), 1)
    expect(openBeside(shown, PLANS, 'session:2')).toBe(shown)
  })

  it('moves a tab out of the anchor’s own pane, keeping the anchor in front of it', () => {
    // The anchor's pane is not the focused one, and the tab hides the anchor there.
    const layout = focusGroup(layoutOf(row([g(session(1), SETTINGS), g(BROWSER)]), 0), 2)
    const opened = openBeside(layout, SETTINGS, 'session:1')
    expect(shape(opened)).toEqual([' *session:1', ' *settings', '>*browser'])
  })

  it('stands in the focused pane for an anchor in no pane, and still keeps the focus', () => {
    const layout = layoutOf(row([g(session(1)), g(SETTINGS)]), 1)
    expect(shape(openBeside(layout, PLANS, 'session:99'))).toEqual([' session:1 *project:plans', '>*settings'])
    expect(shape(openBeside(layoutOf(g(SETTINGS)), PLANS, null))).toEqual(['>*settings', ' *project:plans'])
  })

  it('opens into the only pane of an empty window', () => {
    expect(shape(openBeside(EMPTY_LAYOUT, PLANS, null))).toEqual(['>*project:plans'])
  })
})

describe('openBesideAsPreview', () => {
  const file = (path: string): PaneRef => ({ kind: 'file', root: ALPHA_DIR, path: `${ALPHA_DIR}/${path}` })

  it('opens the first as the preview beside the session, and each after in its place', () => {
    const layout = layoutOf(g(session(1)))
    const first = openBesideAsPreview(layout, file('a.ts'), 'session:1', null)
    expect(shape(first.layout)).toEqual(['>*session:1', ` *file:${ALPHA_DIR}/a.ts`])
    expect(first.preview).toBe(`file:${ALPHA_DIR}/a.ts`)
    const second = openBesideAsPreview(first.layout, file('b.ts'), 'session:1', first.preview)
    expect(shape(second.layout)).toEqual(['>*session:1', ` *file:${ALPHA_DIR}/b.ts`])
    expect(second.preview).toBe(`file:${ALPHA_DIR}/b.ts`)
  })

  it('leaves a kept tab alone, and opens beside it as the new preview', () => {
    const layout = layoutOf(row([g(session(1)), g(file('kept.ts'))]), 0)
    const opened = openBesideAsPreview(layout, file('c.ts'), 'session:1', null)
    expect(shape(opened.layout)).toEqual(['>*session:1', ` file:${ALPHA_DIR}/kept.ts *file:${ALPHA_DIR}/c.ts`])
    expect(opened.preview).toBe(`file:${ALPHA_DIR}/c.ts`)
  })

  it('never replaces a preview in the focused pane or the anchor’s', () => {
    const layout = activateTab(layoutOf(row([g(session(1), file('mine.ts')), g(SETTINGS)]), 0), 'session:1')
    const opened = openBesideAsPreview(layout, file('d.ts'), 'session:1', `file:${ALPHA_DIR}/mine.ts`)
    expect(shape(opened.layout)).toEqual([`>*session:1 file:${ALPHA_DIR}/mine.ts`, ` settings *file:${ALPHA_DIR}/d.ts`])
  })

  it('brings a tab already open beside, keeping the preview it had', () => {
    const layout = layoutOf(row([g(session(1)), g(SETTINGS, PLANS)]), 0)
    const opened = openBesideAsPreview(layout, SETTINGS, 'session:1', 'project:plans')
    expect(shape(opened.layout)).toEqual(['>*session:1', ' *settings project:plans'])
    expect(opened.preview).toBe('project:plans')
  })
})

describe('closeGroup', () => {
  it('merges the closed pane into the other rather than closing its tabs', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS, PLANS)]), 0)
    const closed = closeGroup(layout, 2)
    expect(shape(closed)).toEqual(['>*agent:history settings project:plans'])
    expect(closed.root).toEqual({ group: 1 })
  })

  it('hands a pane’s tabs to the same side its room goes to', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS), g(PLANS)], [0.2, 0.3, 0.5]), 2)
    const closed = closeGroup(layout, 2)
    expect(shape(closed)).toEqual(['>*agent:history settings', ' *project:plans'])
    expect(sizes(closed.root)).toEqual([[0.5, 0.5]])
  })

  it('hands a first pane to the one after it, across a split by the most shared edge', () => {
    const layout = layoutOf(row([g(HISTORY), column([g(SETTINGS), g(PLANS)], [0.3, 0.7])]))
    const closed = closeGroup(layout, 1)
    expect(tree(closed.root)).toBe('column(2, 3)')
    expect(shape(closed)).toEqual([' *settings', '>*project:plans agent:history'])
  })

  it('does nothing with one pane, or a pane that does not exist', () => {
    const layout = layoutOf(g(HISTORY))
    expect(closeGroup(layout, 1)).toBe(layout)
    const two = layoutOf(row([g(HISTORY), g(SETTINGS)]))
    expect(closeGroup(two, 9)).toBe(two)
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

  it('gives every session Floti’s own process hosts a tab, placed or not', () => {
    const layout = layoutOf(g(HISTORY), 0)
    const reconciled = reconcile(layout, () => true, unplacedSessionTabs([{ id: 1 }, { id: 2 }], false))
    expect(shape(reconciled)).toEqual(['>*agent:history session:1 session:2'])
  })

  it('gives a child no tab by itself, in Floti’s own process or in a host, though its parent has one', () => {
    const hosted = [{ id: 1 }, { id: 2, parentId: 1 }, { id: 3, parentId: null }]
    expect(unplacedSessionTabs(hosted, false)).toEqual([session(1), session(3)])
    expect(unplacedSessionTabs(hosted, true)).toEqual([])

    const reconciled = reconcile(layoutOf(g(HISTORY), 0), () => true, unplacedSessionTabs(hosted, false))
    expect(shape(reconciled)).toEqual(['>*agent:history session:1 session:3'])
  })

  it('with the layout kept per device, keeps this device’s tabs, panes and split sizes and opens no tab for a session it did not place', () => {
    const saved = layoutOf(row([g(session(1), HISTORY), g(session(2))], [0.3, 0.7]), 1)
    const hosted = [{ id: 1 }, { id: 2 }, { id: 3 }]
    const reconciled = reconcile(saved, () => true, unplacedSessionTabs(hosted, true))
    expect(shape(reconciled)).toEqual([' session:1 *agent:history', '>*session:2'])
    expect(sizes(reconciled.root)).toEqual([[0.3, 0.7]])
    expect(sessionTabIds(reconciled)).toEqual(new Set([1, 2]))
  })
})

describe('notOpenHere', () => {
  const running = (id: number) => ({ id, status: 'running' })

  it('lists the running sessions this device has no tab for, and none it has one for or that ended', () => {
    const layout = layoutOf(row([g(session(1)), g(HISTORY)]), 0)
    const sessions = [running(1), running(2), { id: 3, status: 'exited' }, running(4)]
    expect(notOpenHere(layout, sessions).map((s) => s.id)).toEqual([2, 4])
  })

  it('lists a session whose tab was closed and kept running, and not once its tab is opened again', () => {
    const open = layoutOf(g(session(1), session(2)), 0)
    const closed = closeTab(open, 'session:2')
    expect(notOpenHere(closed, [running(1), running(2)]).map((s) => s.id)).toEqual([2])
    const reopened = openTab(closed, session(2))
    expect(notOpenHere(reopened, [running(1), running(2)])).toEqual([])
  })
})

describe('cycleTab', () => {
  it('walks every group in reading order as one ring and takes the focus with it', () => {
    const layout = layoutOf(row([g(HISTORY, SETTINGS), column([g(PLANS), g(SESSIONS)])]), 0)
    const steps = [1, 1, 1, 1] as const
    const seen = steps.reduce<PaneLayout[]>((acc, step) => [...acc, cycleTab(acc.at(-1)!, step)], [
      activateTab(layout, 'agent:history')
    ])
    expect(seen.map((step) => paneId(activeRef(step.groups.find((group) => group.id === step.focused)!)!))).toEqual([
      'agent:history',
      'settings',
      'project:plans',
      'sessions',
      'agent:history'
    ])
    expect(paneId(activeRef(cycleTab(seen[0]!, -1).groups[2]!)!)).toBe('sessions')
  })

  it('does nothing with fewer than two tabs', () => {
    const layout = layoutOf(g(HISTORY))
    expect(cycleTab(layout, 1)).toBe(layout)
  })
})

describe('visibleTabs and findTab', () => {
  it('reports the front tab of each group and where any tab is, by group id', () => {
    const layout = layoutOf(row([g(HISTORY, SETTINGS), column([g(PLANS), g(SESSIONS)])]))
    expect(visibleTabs(layout).map(paneId)).toEqual(['settings', 'project:plans', 'sessions'])
    expect(findTab(layout, 'sessions')).toEqual({ group: 3, index: 0 })
    expect(findTab(layout, 'agent:history')).toEqual({ group: 1, index: 0 })
    expect(findTab(layout, 'nothing')).toBeNull()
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
      row([g(HISTORY, SESSIONS), column([g(SETTINGS), row([g(PLANS), g(project('C:\\b'))], [0.3, 0.7])], [0.45, 0.55])], [0.37, 0.63]),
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
      { kind: 'pr', repoPath: 'C:\\r', number: 7 }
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

describe('replaceSessionTabs', () => {
  it('puts each reopened session in the tab of the lost one it reopened: same pane, same place, in front if that was', () => {
    let layout = layoutOf(row([g(HISTORY, session(1), session(2)), g(session(3), SETTINGS)]))
    layout = activateTab(layout, 'session:2')
    // `reconcile` gave the reopened 12 a tab of its own before it was placed.
    layout = openTab(focusGroup(layout, 2), session(12))

    const replaced = replaceSessionTabs(
      layout,
      new Map([
        [2, 12],
        [3, 13],
        [9, 19]
      ])
    )

    expect(replaced.groups.map((group) => group.tabs.map(paneId))).toEqual([
      ['agent:history', 'session:1', 'session:12'],
      ['session:13', 'settings']
    ])
    expect(replaced.groups[0]!.activeId).toBe('session:12')
    expect(replaceSessionTabs(layout, new Map())).toBe(layout)
  })
})

describe('placeRestored', () => {
  // The saved layout of the crashed run: project a with session 1 behind it and
  // session 2 after it in the first pane, an agent and session 3 in the second.
  const saved: SavedPaneLayout = {
    root: row([
      { panes: [project('C:\\a') as SavedPane, session(1) as SavedPane, session(2) as SavedPane], activeId: 'session:1' },
      { panes: [HISTORY as SavedPane, session(3) as SavedPane], activeId: 'agent:history' }
    ]),
    focused: 0
  }

  /**
   * The start after the crash: the saved layout drawn with none of its sessions
   * hosted, then the reopened ones given tabs where `reconcile` puts them.
   */
  const restart = (reopened: number[], from: SavedPaneLayout = saved): PaneLayout => {
    const drawn = reconcile(fromSaved(from), (ref) => ref.kind !== 'session', [])
    return reconcile(drawn, (ref) => ref.kind !== 'session' || reopened.includes(ref.id), reopened.map(session))
  }

  it('puts each session back between the tabs it sat between, in the pane it was in', () => {
    const pairs = new Map([
      [1, 11],
      [2, 12],
      [3, 13]
    ])
    const restored = placeRestored(restart([11, 12, 13]), saved, pairs)
    expect(shape(restored)).toEqual(['>project:C:\\a *session:11 session:12', ' *agent:history session:13'])
  })

  it('opens a pane of only sessions again, on the side it was on', () => {
    const left: SavedPaneLayout = { root: row([g(session(1)), g(HISTORY)]), focused: 0 }
    const restoredLeft = placeRestored(restart([11], left), left, new Map([[1, 11]]))
    expect(tree(restoredLeft.root)).toBe('row(3, 2)')
    // It had the focus when the run crashed, and gets it back.
    expect(shape(restoredLeft)).toEqual(['>*session:11', ' *agent:history'])

    // Restored without asking, nothing is drawn first: the reopened session is
    // hosted before the saved layout's own session pane has been dropped.
    const unasked = reconcile(fromSaved(left), (ref) => ref.kind !== 'session' || ref.id === 11, [session(11)])
    expect(shape(placeRestored(unasked, left, new Map([[1, 11]])))).toEqual(shape(restoredLeft))

    const right: SavedPaneLayout = { root: row([g(HISTORY), g(session(1))]), focused: 0 }
    const restoredRight = placeRestored(restart([11], right), right, new Map([[1, 11]]))
    expect(shape(restoredRight)).toEqual(['>*agent:history', ' *session:11'])
  })

  it('opens it beside the nearest pane in the saved tree that is open now, on the side it was on', () => {
    // 1 | 2
    //   |---
    //   | sessions
    const grid: SavedPaneLayout = {
      root: row([g(project('C:\\a')), column([g(HISTORY), g(session(1), session(2))])]),
      focused: 0
    }
    const restored = placeRestored(
      restart([11, 12], grid),
      grid,
      new Map([
        [1, 11],
        [2, 12]
      ])
    )
    expect(tree(restored.root)).toBe('row(1, column(2, 4))')
    expect(shape(restored)).toEqual(['>*project:C:\\a', ' *agent:history', ' session:11 *session:12'])
  })

  it('keeps the order of what came back when a neighbour did not', () => {
    const restored = placeRestored(restart([12]), saved, new Map([[2, 12]]))
    // Its saved front was session 1, which did not come back, so the front stays put.
    expect(shape(restored)).toEqual(['>*project:C:\\a session:12', ' *agent:history'])
  })

  it('reopens into an empty window, a second pane of only sessions beside the first', () => {
    const both: SavedPaneLayout = { root: row([g(session(1)), g(session(2))]), focused: 0 }
    const restored = placeRestored(
      restart([11, 12], both),
      both,
      new Map([
        [1, 11],
        [2, 12]
      ])
    )
    expect(tree(restored.root)).toBe('row(1, 3)')
    expect(shape(restored)).toEqual(['>*session:11', ' *session:12'])
  })

  it('leaves a session the saved layout does not name where it is, and does nothing without a layout', () => {
    const layout = restart([11, 99])
    const restored = placeRestored(layout, saved, new Map([[1, 11]]))
    expect(shape(restored)).toEqual(['>project:C:\\a *session:11 session:99', ' *agent:history'])
    expect(placeRestored(layout, null, new Map([[1, 11]]))).toBe(layout)
  })
})

describe('openFile', () => {
  const file = (name: string): FileRef => ({ kind: 'file', root: 'C:\\r', path: `C:\\r\\${name}` })

  it('opens beside a session in front, in a pane of its own when there is only one', () => {
    const layout = layoutOf(g(session(1)))
    const { layout: opened, preview } = openFile(layout, file('a.ts'), null, false)
    expect(shape(opened)).toEqual([' *session:1', '>*file:C:\\r\\a.ts'])
    expect(preview).toBe('file:C:\\r\\a.ts')
  })

  it('opens in the pane beside when a session is in front of the focused one', () => {
    const layout = layoutOf(column([g(session(1)), g(HISTORY)]), 0)
    const { layout: opened } = openFile(layout, file('a.ts'), null, true)
    expect(shape(opened)).toEqual([' *session:1', '>agent:history *file:C:\\r\\a.ts'])
  })

  it('opens in the focused pane when what is in front is not a session', () => {
    const layout = layoutOf(row([g(HISTORY), g(session(1))]), 0)
    const { layout: opened } = openFile(layout, file('a.ts'), null, true)
    expect(shape(opened)).toEqual(['>agent:history *file:C:\\r\\a.ts', ' *session:1'])
  })

  it('replaces the preview in place on the next single click, and keeps a tab opened to stay', () => {
    const first = openFile(layoutOf(g(HISTORY)), file('a.ts'), null, false)
    const second = openFile(first.layout, file('b.ts'), first.preview, false)
    expect(shape(second.layout)).toEqual(['>agent:history *file:C:\\r\\b.ts'])
    expect(second.preview).toBe('file:C:\\r\\b.ts')
    const kept = openFile(second.layout, file('c.ts'), second.preview, true)
    expect(shape(kept.layout)).toEqual(['>agent:history file:C:\\r\\b.ts *file:C:\\r\\c.ts'])
    expect(kept.preview).toBe('file:C:\\r\\b.ts')
  })

  it('brings an open file forward, and keeping the preview ends it being one', () => {
    const first = openFile(layoutOf(g(HISTORY)), file('a.ts'), null, false)
    const away = activateTab(first.layout, 'agent:history')
    const back = openFile(away, file('a.ts'), first.preview, true)
    expect(shape(back.layout)).toEqual(['>agent:history *file:C:\\r\\a.ts'])
    expect(back.preview).toBeNull()
  })

  it('forgets a preview whose tab has been closed', () => {
    const first = openFile(layoutOf(g(HISTORY)), file('a.ts'), null, false)
    const closed = closeTab(first.layout, 'file:C:\\r\\a.ts')
    const next = openFile(closed, file('b.ts'), first.preview, true)
    expect(next.preview).toBeNull()
  })
})

describe('openTabWithPreview', () => {
  const file = (name: string): FileRef => ({ kind: 'file', root: 'C:\\r', path: `C:\\r\\${name}` })
  const id = (ref: PaneRef): string => paneId(ref)

  it('opens in the focused pane, and the next tab opened as a preview takes its place', () => {
    const first = openTabWithPreview(layoutOf(g(HISTORY)), plugin('item', { n: 1 }), null, false)
    expect(first.preview).toBe(id(plugin('item', { n: 1 })))
    const second = openTabWithPreview(first.layout, plugin('item', { n: 2 }), first.preview, false)
    expect(shape(second.layout)).toEqual([`>agent:history *${id(plugin('item', { n: 2 }))}`])
    expect(second.preview).toBe(id(plugin('item', { n: 2 })))
  })

  it('adds a tab opened to keep and leaves the preview standing', () => {
    const first = openTabWithPreview(layoutOf(g(HISTORY)), plugin('item', { n: 1 }), null, false)
    const kept = openTabWithPreview(first.layout, plugin('item', { n: 2 }), first.preview, true)
    expect(shape(kept.layout)).toEqual([`>agent:history ${id(plugin('item', { n: 1 }))} *${id(plugin('item', { n: 2 }))}`])
    expect(kept.preview).toBe(first.preview)
  })

  it("shares the one preview with files: a plugin's preview replaces a file's, and the other way round", () => {
    const viewed = openFile(layoutOf(g(HISTORY)), file('a.ts'), null, false)
    const swapped = openTabWithPreview(viewed.layout, plugin('item'), viewed.preview, false)
    expect(shape(swapped.layout)).toEqual([`>agent:history *${id(plugin('item'))}`])
    const back = openFile(swapped.layout, file('b.ts'), swapped.preview, false)
    expect(shape(back.layout)).toEqual(['>agent:history *file:C:\\r\\b.ts'])
  })

  it('does not reach into another pane for the preview to replace', () => {
    const layout = layoutOf(row([g(HISTORY), g(SETTINGS)]), 0)
    const first = openTabWithPreview(layout, plugin('item', { n: 1 }), null, false)
    const there = openTabWithPreview(focusGroup(first.layout, 2), plugin('item', { n: 2 }), first.preview, false)
    expect(shape(there.layout)).toEqual([
      ` agent:history *${id(plugin('item', { n: 1 }))}`,
      `>settings *${id(plugin('item', { n: 2 }))}`
    ])
    expect(there.preview).toBe(id(plugin('item', { n: 2 })))
  })

  it('brings an open tab forward, and opening the preview to keep ends it being one', () => {
    const first = openTabWithPreview(layoutOf(g(HISTORY)), plugin('item'), null, false)
    const away = activateTab(first.layout, 'agent:history')
    const again = openTabWithPreview(away, plugin('item'), first.preview, false)
    expect(shape(again.layout)).toEqual([`>agent:history *${id(plugin('item'))}`])
    expect(again.preview).toBe(first.preview)
    expect(openTabWithPreview(away, plugin('item'), first.preview, true).preview).toBeNull()
  })

  it('forgets a preview whose tab has been closed', () => {
    const first = openTabWithPreview(layoutOf(g(HISTORY)), plugin('item', { n: 1 }), null, false)
    const closed = closeTab(first.layout, id(plugin('item', { n: 1 })))
    const next = openTabWithPreview(closed, plugin('item', { n: 2 }), first.preview, true)
    expect(shape(next.layout)).toEqual([`>agent:history *${id(plugin('item', { n: 2 }))}`])
    expect(next.preview).toBeNull()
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
    const read = fromSaved(before)
    expect(read.groups[0]!.tabs.map(hostOf)).toEqual([LOCAL_HOST_KEY, LOCAL_HOST_KEY])
    expect(sessionTabIds(read)).toEqual(new Set([5]))
    expect(sessionTabIds(read, BUILD)).toEqual(new Set())
  })

  it('counts the sessions with a tab, and those not open here, per host', () => {
    const layout = layoutOf(g(session(5), remote(5), remote(7)), 0)
    expect(sessionTabIds(layout)).toEqual(new Set([5]))
    expect(sessionTabIds(layout, BUILD)).toEqual(new Set([5, 7]))
    const running = (id: number) => ({ id, status: 'running' })
    // This PC runs 5 and 7: its 7 has no tab here, whatever build-box's 7 has.
    expect(notOpenHere(layout, [running(5), running(7)]).map((s) => s.id)).toEqual([7])
    expect(notOpenHere(layout, [running(5), running(7), running(8)], BUILD).map((s) => s.id)).toEqual([8])
  })

  it('reconciles another host’s tab as a tab of its own beside this PC’s with the same number', () => {
    const layout = layoutOf(g(session(5)), 0)
    const reconciled = reconcile(layout, () => true, [remote(5), session(5)])
    expect(shape(reconciled)).toEqual(['>*session:5 host:h-build/session:5'])
  })

  it('swaps only the sessions on the host that reopened them', () => {
    const layout = layoutOf(g(session(2), remote(2)), 0)
    const local = replaceSessionTabs(layout, new Map([[2, 12]]))
    expect(local.groups[0]!.tabs.map(paneId)).toEqual(['session:12', 'host:h-build/session:2'])
    const there = replaceSessionTabs(layout, new Map([[2, 12]]), BUILD)
    expect(there.groups[0]!.tabs.map(paneId)).toEqual(['session:2', 'host:h-build/session:12'])
  })

  it('puts a reopened session back only where a session of its own host was', () => {
    const saved: SavedPaneLayout = {
      root: g(remote(1), project('/work/a'), session(1)),
      focused: 0
    }
    // build-box's 1 is still running; this PC's 1 was lost and reopened as 11.
    const drawn = reconcile(fromSaved(saved), (ref) => !isSessionOn(ref, LOCAL_HOST_KEY), [])
    const hosted = reconcile(drawn, () => true, [session(11)])
    const restored = placeRestored(hosted, saved, new Map([[1, 11]]))
    expect(restored.groups[0]!.tabs.map(paneId)).toEqual(['host:h-build/session:1', 'project:/work/a', 'session:11'])
    // Pairs on build-box move only its sessions.
    const there = placeRestored(
      reconcile(fromSaved(saved), (ref) => !isSessionOn(ref, BUILD), [remote(11)]),
      saved,
      new Map([[1, 11]]),
      BUILD
    )
    expect(there.groups[0]!.tabs.map(paneId)).toEqual(['host:h-build/session:11', 'project:/work/a', 'session:1'])
  })
})
