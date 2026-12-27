import { isPersistable, paneId, reopenedPanes, storedPane, type PaneRef, type SavedPane, type SavedPaneLayout, type SessionRef } from '../panes'
import type { PaneRect } from '../tree'
import {
  focusedPanel,
  isPanel,
  marksOf,
  NO_TRAIL,
  PLAIN_MARKS,
  settled,
  type Arrangement,
  type FloatingPanel,
  type FloatingWindow,
  type PanelMarks,
  type PanelRef,
  type Trail
} from './model'
import { dockPanel, focusPanel } from './rules'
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
  zoomed: string | null
  marks: Record<string, SavedMarks>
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
  placed?: true
  listed?: true
  /** What it can go back and forward to. Absent for nothing, and from a build that kept none. */
  trail?: SavedTrail
}

export interface SavedTrail {
  behind: SavedTrailEntry[]
  ahead: SavedTrailEntry[]
}

/** A web page is kept by its address: its number is another at the next start. */
export type SavedTrailEntry = SavedPane | { kind: 'page'; address: string }

/** The longest address of a web page that a trail keeps. */
export const TRAIL_ADDRESS_MAX = 8192

function savedEntry(ref: PanelRef): SavedTrailEntry[] {
  if (ref.kind === 'browser') return ref.address === undefined ? [] : [{ kind: 'page', address: ref.address }]
  return isPersistable(ref) ? [storedPane(ref)] : []
}

const keptEntry = (entry: SavedTrailEntry): PanelRef[] =>
  entry.kind === 'page' ? [{ kind: 'browser', address: entry.address }] : (reopenedPanes(entry) as PaneRef[]).filter(isPanel)

const savedTrail = ({ behind, ahead }: Trail): SavedTrail => ({ behind: behind.flatMap(savedEntry), ahead: ahead.flatMap(savedEntry) })

const keptTrail = (trail: SavedTrail | undefined): Trail =>
  trail === undefined ? NO_TRAIL : { behind: trail.behind.flatMap(keptEntry), ahead: trail.ahead.flatMap(keptEntry) }

function savedMarks({ maker, spot, placed, listed, trail }: PanelMarks): SavedMarks {
  const saved = savedTrail(trail)
  return {
    ...(maker === null ? {} : { maker }),
    ...(spot ? { spot } : {}),
    ...(placed ? { placed } : {}),
    ...(listed ? { listed } : {}),
    ...(saved.behind.length + saved.ahead.length === 0 ? {} : { trail: saved })
  }
}

export function toSavedArrangement(arrangement: Arrangement): SavedArrangement {
  const kept = new Set<string>()
  const floating = arrangement.floating.flatMap(({ ref, window, home }): SavedFloatingPanel[] => {
    if (!isPersistable(ref)) return []
    kept.add(paneId(ref))
    return [{ pane: storedPane(ref), at: FLOATING_AT, home, window }]
  })
  for (const { ref } of arrangement.tiled.places) if (isPersistable(ref)) kept.add(paneId(ref))
  const aside = arrangement.aside.flatMap((ref): SavedPane[] => {
    if (!isPersistable(ref)) return []
    kept.add(paneId(ref))
    return [storedPane(ref)]
  })
  const named = (id: string | null): string | null => (id !== null && kept.has(id) ? id : null)
  return {
    format: ARRANGEMENT_FORMAT,
    tiled: toSavedTiled(arrangement.tiled),
    floating,
    floatFocused: null,
    ...(aside.length === 0 ? {} : { aside }),
    zoomed: named(arrangement.zoomed),
    marks: Object.fromEntries(
      [...kept].flatMap((id) => {
        const marks = savedMarks(marksOf(arrangement, id))
        return Object.keys(marks).length === 0 ? [] : [[id, marks]]
      })
    )
  }
}

/**
 * A saved arrangement, checked by the store, as the window holds it. A panel
 * that floated inside the window goes back among the others.
 */
export function fromSavedArrangement(saved: SavedArrangement): Arrangement {
  const inside = new Set<string>()
  const floating = saved.floating.flatMap(({ pane, home, window }) =>
    reopenedPanes(pane).flatMap((ref): FloatingPanel[] => {
      if (!isPanel(ref)) return []
      if (window === undefined) inside.add(paneId(ref))
      return [{ ref, window: window ?? null, home }]
    })
  )
  const aside: readonly PaneRef[] = (saved.aside ?? []).flatMap(reopenedPanes)
  const read = settled({
    tiled: fromSavedTiled(saved.tiled, isPanel),
    floating,
    aside: aside.filter(isPanel),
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
