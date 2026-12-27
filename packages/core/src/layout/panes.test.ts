import { describe, expect, it } from 'vitest'
import {
  hostOf,
  isPersistable,
  paneId,
  reopenedPanes,
  savedGroups,
  savedTree,
  sessionRef,
  storedPane,
  upgradeSavedLayout,
  type KeptPane,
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
const BUILD = 'h-build'
const remote = (id: number, host = BUILD): PaneRef => ({ kind: 'session', id, host })
const remoteProject = (path: string): PaneRef => ({ kind: 'project', path, host: BUILD })
const PLANS: PaneRef = project('plans')
const plugin = (tab: string, params: Record<string, string | number | boolean> = {}, title: string | null = null): PaneRef => ({
  kind: 'plugin',
  plugin: 'sample',
  tab,
  params,
  title
})

/** One place of a saved layout, as an earlier build's pane of tabs. */
const g = (...tabs: PaneRef[]): SavedPaneGroup => ({ panes: tabs as SavedPane[], activeId: null })
const row = (children: SavedPaneNode[], sizes = children.map(() => 1 / children.length)): SavedPaneNode => ({
  axis: 'row',
  children,
  sizes
})

describe('paneId', () => {
  it('keeps the shapes the drivers address panels by', () => {
    expect(paneId(session(12))).toBe('session:12')
    expect(paneId(project('C:\\work\\a#b:c'))).toBe('project:C:\\work\\a#b:c')
    expect(paneId(BROWSER)).toBe('browser')
    expect(paneId({ kind: 'browser', page: 3 })).toBe('browser:3')
    expect(paneId(HISTORY)).toBe('agent:history')
    expect(paneId({ kind: 'terminal', id: 4, path: ALPHA_DIR })).toBe('terminal:4')
  })

  it('writes down a terminal once its host has said which terminal it shows and when that started', () => {
    expect(isPersistable({ kind: 'terminal', id: 4, path: ALPHA_DIR })).toBe(false)
    expect(isPersistable({ kind: 'terminal', id: 4, path: ALPHA_DIR, pterm: 9 })).toBe(false)
    expect(isPersistable({ kind: 'terminal', id: 4, path: ALPHA_DIR, pterm: 9, startedAtMs: 5 })).toBe(true)
    expect(isPersistable(session(12))).toBe(true)
  })

  it('names a plugin’s panel by its parameters, in one spelling whatever order they were given in', () => {
    expect(paneId(plugin('detail'))).toBe('plugin:sample/detail')
    expect(paneId(plugin('run', { run: 7, live: true }))).toBe('plugin:sample/run?{"live":true,"run":7}')
    expect(paneId(plugin('run', { live: true, run: 7 }))).toBe(paneId(plugin('run', { run: 7, live: true })))
    expect(paneId(plugin('run', { run: 8 }))).not.toBe(paneId(plugin('run', { run: 7 })))
    // The title is what it is called, not which it is.
    expect(paneId(plugin('detail', {}, 'Renamed'))).toBe('plugin:sample/detail')
  })

  it('keeps this PC’s ids and gives what is another host’s an id of its own, even for the same number or path', () => {
    expect(paneId(session(5))).toBe('session:5')
    expect(paneId(remote(5))).toBe('host:h-build/session:5')
    expect(paneId(remote(5))).not.toBe(paneId(session(5)))
    expect(paneId(remote(5, 'h-lab'))).not.toBe(paneId(remote(5)))
    expect(paneId(remoteProject('/srv/app'))).toBe('host:h-build/project:/srv/app')
    // A host whose id holds the separators still makes one unambiguous id.
    expect(paneId({ kind: 'session', id: 5, host: 'a/b:c' })).toBe('host:a%2Fb%3Ac/session:5')
    // One naming this PC's own key is this PC's.
    expect(paneId({ kind: 'session', id: 5, host: LOCAL_HOST_KEY })).toBe('session:5')
    expect(hostOf(session(5))).toBe(LOCAL_HOST_KEY)
    expect(hostOf(remote(5))).toBe(BUILD)
    expect(sessionRef(5)).toEqual({ kind: 'session', id: 5 })
    expect(sessionRef(5, BUILD)).toEqual({ kind: 'session', id: 5, host: BUILD })
  })
})

describe('what is written down', () => {
  it('is no page of a conversation, no new agent and no restore offer', () => {
    const conversation: PaneRef = { kind: 'conversation', sessionId: 'AB12', title: 'Rate limits', project: '/work/api' }
    expect(paneId(conversation)).toBe('conversation:ab12')
    expect([conversation, { kind: 'agent-draft', id: 1, copyOf: null }, { kind: 'restore' }, BROWSER].map((ref) => isPersistable(ref as PaneRef))).toEqual(
      [false, false, false, false]
    )
    expect([HISTORY, SETTINGS, session(4), plugin('run', { run: 4 }, 'Run 4')].map(isPersistable)).toEqual([true, true, true, true])
  })

  it('stores artifacts and Files under a kind every older build accepts, and reads them back', () => {
    const refs: KeptPane[] = [
      { kind: 'artifacts' },
      { kind: 'artifact', artifact: 'ab12' },
      { kind: 'artifact', artifact: 'ab12', host: 'build-box' },
      { kind: 'files', root: ALPHA_DIR },
      { kind: 'files', root: '/srv/app', host: 'build-box' }
    ]
    const stored = refs.map(storedPane)
    expect(stored).toEqual([
      { kind: 'content', shows: 'artifacts' },
      { kind: 'content', shows: 'artifact', artifact: 'ab12' },
      { kind: 'content', shows: 'artifact', artifact: 'ab12', on: 'build-box' },
      { kind: 'content', files: ALPHA_DIR },
      { kind: 'content', files: '/srv/app', on: 'build-box' }
    ])
    expect(stored.flatMap(reopenedPanes)).toEqual(refs)
    expect(validateSetting('paneLayout', { root: { panes: stored, activeId: null }, focused: 0 })).toBeNull()
    const bad = (pane: object) => validateSetting('paneLayout', { root: { panes: [pane], activeId: null }, focused: 0 })
    expect(bad({ kind: 'content', shows: 'artifact' })).toContain("an artifact's id")
    expect(bad({ kind: 'content', shows: 'other' })).toContain('what a content panel shows')
    expect(bad({ kind: 'content', files: ' ' })).toContain("a project's folder")
  })

  it('opens nothing for a kind that is retired', () => {
    const retired = [{ kind: 'content' }, { kind: 'pulls' }, { kind: 'pr', repoPath: 'C:\\r', number: 7 }, { kind: 'sessions' }, { kind: 'history' }, { kind: 'config' }]
    expect((retired as unknown as SavedPane[]).flatMap(reopenedPanes)).toEqual([])
  })
})

describe('a saved layout', () => {
  it('lists its places in reading order, and names them so in its tree', () => {
    const saved = { root: row([g(HISTORY), { axis: 'column', children: [g(SETTINGS), g(PLANS)], sizes: [0.4, 0.6] }]), focused: 0 }
    expect(savedGroups(saved).map((group) => group.panes)).toEqual([[HISTORY], [SETTINGS], [PLANS]])
    expect(savedTree(saved)).toEqual({
      axis: 'row',
      children: [{ place: 0 }, { axis: 'column', children: [{ place: 1 }, { place: 2 }], sizes: [0.4, 0.6] }],
      sizes: [0.5, 0.5]
    })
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
