import { pluginPagesId } from '../../plugins/tabs'
import {
  isPersistable,
  isSavedSplit,
  keptPages,
  paneId,
  reopenedPanes,
  storedPane,
  type PaneRef,
  type SavedPane,
  type SavedPaneLayout,
  type SavedPaneNode,
  type SessionRef
} from '../panes'
import type { PaneRect } from '../tree'
import { prunedHome, type HomeTree } from './home'
import {
  focusedPanel,
  isPanel,
  marksOf,
  NO_TRAIL,
  panelsOf,
  PLAIN_MARKS,
  settled,
  tabsOf,
  type Arrangement,
  type FloatingPanel,
  type FloatingWindow,
  type PanelMarks,
  type PanelRef,
  type TabsBehind,
  type Trail
} from './model'
import { closePanel, dockPanel, focusPanel } from './rules'
import { fromSavedTiled, toSavedTiled } from './tiles'

/** The number of the form below. A row of any other is not read. A build that floated panels inside its window reads this one too. */
export const ARRANGEMENT_FORMAT = 1

/**
 * An arrangement as `desktop.db` keeps it. The tiled panels are written in the
 * form `AppSettings.paneLayout` has, one panel in each place, so one reader and
 * one check serve both. What is not written down is what that leaves out: the
 * Browser, and a terminal its host has not named.
 */
export interface SavedArrangement {
  format: typeof ARRANGEMENT_FORMAT
  tiled: SavedPaneLayout
  floating: SavedFloatingPanel[]
  /** For the builds that floated panels inside their window, which want it there: null from this one. */
  floatFocused: string | null
  /** The panels set aside. Absent for none. */
  aside?: SavedPane[]
  /** Where each of those goes back to, by its `paneId` (`Arrangement.homes`). Absent for none, and from a build that did not write it down. */
  homes?: Record<string, HomeTree>
  /** The tabs behind a panel, by the `paneId` of the one in front, which stands where the panel does. Absent for none. */
  tabs?: Record<string, SavedTabs>
  zoomed: string | null
  marks: Record<string, SavedMarks>
}

export interface SavedTabs {
  before: SavedPane[]
  after: SavedPane[]
}

export interface SavedFloatingPanel {
  pane: SavedPane
  /** Where a build that floats panels inside its window puts it: always `FLOATING_AT` from this one. */
  at: PaneRect
  home: FloatingPanel['home']
  /** Where its window is, or null for wherever one opens. Absent from a build that floated it inside its window. */
  window?: FloatingWindow | null
}

const FLOATING_AT: PaneRect = { x: 0.2, y: 0.15, width: 0.6, height: 0.7 }

/** A panel's marks, those that are not plain. */
export interface SavedMarks {
  maker?: SessionRef
  spot?: true
  strip?: true
  placed?: true
  listed?: true
  /** What it can go back and forward to. Absent for nothing, and from a build that kept none. */
  trail?: SavedTrail
}

export interface SavedTrail {
  behind: SavedTrailEntry[]
  ahead: SavedTrailEntry[]
}

/** No web page is written down. A row that has one (`page`) reads as without it. */
export type SavedTrailEntry = SavedPane | { kind: 'page'; address: string }

/** The longest address of a web page that a trail has. */
export const TRAIL_ADDRESS_MAX = 8192

const savedEntry = (ref: PanelRef): SavedTrailEntry[] => (isPersistable(ref) ? [storedPane(ref)] : [])

const keptPanels = (pane: SavedPane): PanelRef[] => (reopenedPanes(pane) as PaneRef[]).filter(isPanel)

const keptEntry = (entry: SavedTrailEntry): PanelRef[] =>
  entry.kind === 'page' ? [] : keptPanels(entry)

const savedTrail = ({ behind, ahead }: Trail): SavedTrail => ({ behind: behind.flatMap(savedEntry), ahead: ahead.flatMap(savedEntry) })

const keptTrail = (trail: SavedTrail | undefined): Trail =>
  trail === undefined ? NO_TRAIL : { behind: trail.behind.flatMap(keptEntry), ahead: trail.ahead.flatMap(keptEntry) }

function savedMarks({ maker, spot, strip, placed, listed, trail }: PanelMarks): SavedMarks {
  const saved = savedTrail(trail)
  return {
    ...(maker === null ? {} : { maker }),
    ...(spot ? { spot } : {}),
    ...(strip ? { strip } : {}),
    ...(placed ? { placed } : {}),
    ...(listed ? { listed } : {}),
    ...(saved.behind.length + saved.ahead.length === 0 ? {} : { trail: saved })
  }
}

export function toSavedArrangement(held: Arrangement): SavedArrangement {
  // A tab that is not written down leaves its panel to the others, as when it closes.
  const arrangement = panelsOf(held)
    .filter((ref) => !isPersistable(ref) && tabsOf(held, paneId(ref)).length > 1)
    .reduce((rest, ref) => closePanel(rest, paneId(ref)), held)
  const kept = new Set<string>()
  const written = (ref: PanelRef): SavedPane[] => {
    if (!isPersistable(ref)) return []
    kept.add(paneId(ref))
    return [storedPane(ref)]
  }
  const floating = arrangement.floating.flatMap(({ ref, window, home }): SavedFloatingPanel[] => {
    if (!isPersistable(ref)) return []
    kept.add(paneId(ref))
    return [{ pane: storedPane(ref), at: FLOATING_AT, home, window }]
  })
  for (const { ref } of arrangement.tiled.places) if (isPersistable(ref)) kept.add(paneId(ref))
  const aside = arrangement.aside.flatMap(written)
  const tabs = Object.entries(arrangement.tabs).map(
    ([id, { before, after }]): [string, SavedTabs] => [id, { before: before.flatMap(written), after: after.flatMap(written) }]
  )
  const homes = Object.entries(arrangement.homes).flatMap(([id, tree]) => {
    const home = kept.has(id) ? prunedHome(tree, kept) : null
    return home === null || home === id ? [] : [[id, home] as const]
  })
  const named = (id: string | null): string | null => (id !== null && kept.has(id) ? id : null)
  return {
    format: ARRANGEMENT_FORMAT,
    tiled: toSavedTiled(arrangement.tiled),
    floating,
    floatFocused: null,
    ...(aside.length === 0 ? {} : { aside }),
    ...(homes.length === 0 ? {} : { homes: Object.fromEntries(homes) }),
    ...(tabs.length === 0 ? {} : { tabs: Object.fromEntries(tabs) }),
    zoomed: named(arrangement.zoomed),
    marks: Object.fromEntries(
      [...kept].flatMap((id) => {
        const marks = savedMarks(marksOf(arrangement, id))
        return Object.keys(marks).length === 0 ? [] : [[id, marks]]
      })
    )
  }
}

/** An arrangement of a build that kept a plugin's pages in one panel of a kind of its own, with each as a tab there. */
function pagesAsTabs(saved: SavedArrangement): SavedArrangement {
  const tabs = { ...saved.tabs }
  const marks = { ...saved.marks }
  const names = new Map<string, string>()
  const opened = (pane: SavedPane): SavedPane => {
    if (pane.kind !== 'plugin-pages') return pane
    const { front, before, after } = keptPages(pane)
    const { trail, spot: _, ...strip } = marks[pluginPagesId(pane.plugin)] ?? {}
    for (const page of [...before, front, ...after]) marks[paneId(page)] = { ...strip, strip: true, ...(page === front && trail !== undefined ? { trail } : {}) }
    if (before.length + after.length > 0) tabs[paneId(front)] = { before: before.map(storedPane), after: after.map(storedPane) }
    names.set(pluginPagesId(pane.plugin), paneId(front))
    return storedPane(front)
  }
  const node = (each: SavedPaneNode): SavedPaneNode =>
    isSavedSplit(each) ? { ...each, children: each.children.map(node) } : { ...each, panes: each.panes.map(opened) }
  const named = (id: string): string => names.get(id) ?? id
  const tiled = { ...saved.tiled, root: node(saved.tiled.root) }
  const floating = saved.floating.map((panel) => ({ ...panel, pane: opened(panel.pane) }))
  const aside = saved.aside?.map(opened)
  if (names.size === 0) return saved
  return {
    ...saved,
    tiled,
    floating: floating.map((panel) => ({ ...panel, home: panel.home === null ? null : { ...panel.home, beside: named(panel.home.beside) } })),
    ...(aside === undefined ? {} : { aside }),
    floatFocused: saved.floatFocused === null ? null : named(saved.floatFocused),
    zoomed: saved.zoomed === null ? null : named(saved.zoomed),
    tabs,
    marks
  }
}

/**
 * A saved arrangement, checked by the store, as the window holds it. A panel
 * that floated inside the window goes back among the others.
 */
export function fromSavedArrangement(written: SavedArrangement): Arrangement {
  const saved = pagesAsTabs(written)
  const inside = new Set<string>()
  const floating = saved.floating.flatMap(({ pane, home, window }) =>
    reopenedPanes(pane).flatMap((ref): FloatingPanel[] => {
      if (!isPanel(ref)) return []
      if (window === undefined) inside.add(paneId(ref))
      return [{ ref, window: window ?? null, home }]
    })
  )
  const tabs = Object.entries(saved.tabs ?? {}).map(
    ([id, { before, after }]): [string, TabsBehind] => [id, { before: before.flatMap(keptPanels), after: after.flatMap(keptPanels) }]
  )
  const read = settled({
    tiled: fromSavedTiled(saved.tiled, isPanel),
    floating,
    aside: (saved.aside ?? []).flatMap(keptPanels),
    homes: saved.homes ?? {},
    tabs: Object.fromEntries(tabs),
    used: [],
    zoomed: saved.zoomed,
    marks: Object.fromEntries(Object.entries(saved.marks).map(([id, marks]) => [id, { ...PLAIN_MARKS, ...marks, trail: keptTrail(marks.trail) }]))
  })
  if (inside.size === 0) return read
  const docked = [...inside].reduce(dockPanel, read)
  const before = focusedPanel(read)
  const focused = saved.floatFocused ?? (before === null ? null : paneId(before))
  return { ...(focused === null ? docked : focusPanel(docked, focused)), used: [], zoomed: read.zoomed }
}
