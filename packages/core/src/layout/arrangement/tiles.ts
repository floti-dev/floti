import {
  isPersistable,
  paneId,
  savedGroups,
  savedTree,
  storedPane,
  writtenTree,
  type PaneRef,
  type SavedPaneGroup,
  type SavedPaneLayout
} from '../panes'
import { inserted, placesIn, prune, resized, survivor, type PaneEdge, type PaneNode } from '../tree'
import type { PanelRef } from './model'

/** A place in the tree, and the panel in it. */
export interface Place {
  /** Its own for as long as it exists: a panel is drawn and measured by it. */
  readonly id: number
  readonly ref: PanelRef
}

/**
 * The panels side by side, one in each place of the tree.
 *
 * Every rule here returns it whole: each place in the tree holds a panel, no
 * panel stands in two, no split has fewer than two children or one split
 * across its own axis, a split's shares are positive and sum to one, and
 * `focused` names a place there is.
 */
export interface Tiled {
  /** Null while no panel is here. */
  readonly root: PaneNode | null
  /** Every place, in reading order. */
  readonly places: readonly Place[]
  /** The place with the keyboard. Null while no panel is here. */
  readonly focused: number | null
  /**
   * The id the next place takes. Never handed out twice, so an id held across
   * an `await` cannot come to mean another panel's place.
   */
  readonly nextId: number
}

export const NOTHING_TILED: Tiled = { root: null, places: [], focused: null, nextId: 1 }

/** The place panel `id` stands in, by its `paneId`. */
export const tiledPlace = ({ places }: Tiled, id: string): Place | undefined => places.find(({ ref }) => paneId(ref) === id)

/** The one shape every rule returns: see `Tiled`. A panel that is in two places keeps the first. */
export function whole({ root, places, focused, nextId }: Tiled): Tiled {
  const order = root === null ? [] : placesIn(root)
  const byId = new Map(places.map((place) => [place.id, place]))
  const seen = new Set<string>()
  const kept = order.flatMap((id): Place[] => {
    const place = byId.get(id)
    if (place === undefined || seen.has(paneId(place.ref))) return []
    seen.add(paneId(place.ref))
    return [place]
  })
  const keep = new Set(kept.map(({ id }) => id))
  return { root: root === null ? null : prune(root, keep), places: kept, focused: survivor(order, keep, focused), nextId }
}

/**
 * `ref`, which is not here yet, in a place of its own on `edge` of place
 * `target`, sharing its room, or along that whole side when `target` is null.
 * The focus stays where it was, and is on it when it is the first.
 */
export function tileAt(tiled: Tiled, ref: PanelRef, target: number | null, edge: PaneEdge): Tiled {
  const { root, places, focused, nextId: id } = tiled
  return whole({
    root: root === null ? { place: id } : inserted(root, id, target, edge),
    places: [...places, { id, ref }],
    focused: focused ?? id,
    nextId: id + 1
  })
}

/** Without the place `id`. Its room and the focus go to the one before it. */
export const withoutPlace = (tiled: Tiled, id: number): Tiled =>
  whole({ ...tiled, places: tiled.places.filter((place) => place.id !== id) })

/** Each panel as `change` gives it, where it stands. */
export const changePlaces = (tiled: Tiled, change: (ref: PanelRef) => PanelRef): Tiled => ({
  ...tiled,
  places: tiled.places.map((place) => {
    const ref = change(place.ref)
    return ref === place.ref ? place : { ...place, ref }
  })
})

/** The split at `path` given new shares. Left alone when the tree changed since and `path` names no split of that many children. */
export function resizeTiled(tiled: Tiled, path: readonly number[], sizes: readonly number[]): Tiled {
  const root = tiled.root === null ? null : resized(tiled.root, path, sizes)
  return root === null ? tiled : whole({ ...tiled, root })
}

/**
 * The tiled panels as they are written down (`SavedPaneLayout`), one in each
 * place. One that is not written down leaves its room where it would go if it
 * closed.
 */
export function toSavedTiled({ root, places, focused }: Tiled): SavedPaneLayout {
  const written = new Map(
    places.flatMap(({ id, ref }): Array<[number, SavedPaneGroup]> =>
      isPersistable(ref) ? [[id, { panes: [storedPane(ref)], activeId: paneId(ref) }]] : []
    )
  )
  const keep = new Set(written.keys())
  const left = root === null ? null : prune(root, keep)
  if (root === null || left === null) return { root: { panes: [], activeId: null }, focused: 0 }
  return {
    root: writtenTree(left, (id) => written.get(id)!),
    focused: placesIn(left).indexOf(survivor(placesIn(root), keep, focused)!)
  }
}

/** The tiled panels as they were written down: in each place the first that `isPanel`. */
export function fromSavedTiled(saved: SavedPaneLayout, isPanel: (ref: PaneRef) => ref is PanelRef): Tiled {
  const groups = savedGroups(saved)
  return whole({
    root: savedTree(saved),
    places: groups.flatMap(({ panes }, id): Place[] => {
      const ref = (panes as readonly PaneRef[]).find(isPanel)
      return ref === undefined ? [] : [{ id, ref }]
    }),
    focused: saved.focused,
    nextId: groups.length
  })
}
