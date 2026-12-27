import {
  fromSaved,
  isPersistable,
  paneId,
  reconcile,
  reopenedPanes,
  storedPane,
  toSaved,
  type PaneRect,
  type SavedPane,
  type SavedPaneLayout,
  type SessionRef
} from '../panes'
import { isPanel, marksOf, PLAIN_MARKS, settled, type Arrangement, type FloatingPanel, type PanelMarks } from './model'

/** The number of the form below. A row of any other is not read. */
export const ARRANGEMENT_FORMAT = 1

/**
 * An arrangement as `desktop.db` keeps it. The tiled panels are written as
 * `AppSettings.paneLayout` writes panes, one to a group, so one reader and one
 * check serve both. What is not written down is what that leaves out: the
 * Browser, and a terminal its host has not named.
 */
export interface SavedArrangement {
  format: typeof ARRANGEMENT_FORMAT
  tiled: SavedPaneLayout
  floating: SavedFloatingPanel[]
  floatFocused: string | null
  /** The panels set aside. Absent for none. */
  aside?: SavedPane[]
  zoomed: string | null
  marks: Record<string, SavedMarks>
}

export interface SavedFloatingPanel {
  pane: SavedPane
  at: PaneRect
  home: FloatingPanel['home']
}

/** A panel's marks, those that are not plain. */
export interface SavedMarks {
  maker?: SessionRef
  spot?: true
  placed?: true
  listed?: true
}

function savedMarks({ maker, spot, placed, listed }: PanelMarks): SavedMarks {
  return {
    ...(maker === null ? {} : { maker }),
    ...(spot ? { spot } : {}),
    ...(placed ? { placed } : {}),
    ...(listed ? { listed } : {})
  }
}

export function toSavedArrangement(arrangement: Arrangement): SavedArrangement {
  const kept = new Set<string>()
  const floating = arrangement.floating.flatMap(({ ref, at, home }): SavedFloatingPanel[] => {
    if (!isPersistable(ref)) return []
    kept.add(paneId(ref))
    return [{ pane: storedPane(ref), at, home }]
  })
  for (const ref of arrangement.tiled.groups.flatMap((group) => group.tabs)) if (isPersistable(ref)) kept.add(paneId(ref))
  const aside = arrangement.aside.flatMap((ref): SavedPane[] => {
    if (!isPersistable(ref)) return []
    kept.add(paneId(ref))
    return [storedPane(ref)]
  })
  const named = (id: string | null): string | null => (id !== null && kept.has(id) ? id : null)
  return {
    format: ARRANGEMENT_FORMAT,
    tiled: toSaved(arrangement.tiled),
    floating,
    floatFocused: named(arrangement.floatFocused),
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

/** A saved arrangement, checked by the store, as the window holds it. */
export function fromSavedArrangement(saved: SavedArrangement): Arrangement {
  const tiled = reconcile(fromSaved(saved.tiled), isPanel, [])
  let nextId = tiled.nextId
  const floating = saved.floating.flatMap(({ pane, at, home }) =>
    reopenedPanes(pane).flatMap((ref): FloatingPanel[] => (isPanel(ref) ? [{ id: nextId++, ref, at, home }] : []))
  )
  return settled({
    tiled: { ...tiled, nextId },
    floating,
    floatFocused: saved.floatFocused,
    aside: (saved.aside ?? []).flatMap((pane) => reopenedPanes(pane).filter((ref) => isPanel(ref))),
    used: [],
    zoomed: saved.zoomed,
    marks: Object.fromEntries(Object.entries(saved.marks).map(([id, marks]) => [id, { ...PLAIN_MARKS, ...marks }]))
  })
}
