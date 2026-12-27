import { findTab, isSplit, paneId, reconcile, type PaneLayout, type PaneNode, type PaneRef } from '@floti/core/types'

/**
 * The arrangements of panes this window holds, and which of them is on show.
 *
 * Held and on show are two things. What is held is open: its terminals keep
 * their streams, its plugin pages their frames and its web pages stay, whether
 * or not it is drawn. What is on show is drawn, focused and measured, and is
 * where a new tab lands. An arrangement that is held and not on show is to the
 * window what a tab behind another is to its pane.
 *
 * The window has one arrangement now (`WINDOW_ARRANGEMENT`), always on show.
 */
export interface Arrangements {
  readonly all: ReadonlyMap<string, PaneLayout>
  /** The key of the one on show, always one of `all`. */
  readonly shown: string
}

/** The one arrangement a window has, which `AppSettings.paneLayout` keeps. */
export const WINDOW_ARRANGEMENT = 'window'

/** Where one arrangement stands while every one is changed (`changeHeld`). */
export interface ArrangementPlace {
  readonly onShow: boolean
  /** The other arrangements held, as they were before the change. */
  readonly others: readonly PaneLayout[]
}

/** A change to every arrangement held. */
export type HeldChange = (layout: PaneLayout, place: ArrangementPlace) => PaneLayout

export const windowOnly = (layout: PaneLayout): Arrangements => ({
  all: new Map([[WINDOW_ARRANGEMENT, layout]]),
  shown: WINDOW_ARRANGEMENT
})

export const arrangementOnShow = (arrangements: Arrangements): PaneLayout => arrangements.all.get(arrangements.shown)!

/** Whether any of `layouts` has tab `id`. */
export const heldIn = (layouts: readonly PaneLayout[], id: string): boolean =>
  layouts.some((layout) => findTab(layout, id) !== null)

/** The id no group of any arrangement has had. */
const freeGroupId = ({ all }: Arrangements): number => Math.max(...[...all.values()].map((layout) => layout.nextId))

/** The layout with its groups numbered from `first`. */
function numberedFrom(layout: PaneLayout, first: number): PaneLayout {
  const ids = new Map(layout.groups.map((group, at) => [group.id, first + at]))
  const node = (at: PaneNode): PaneNode =>
    isSplit(at) ? { ...at, children: at.children.map(node) } : { group: ids.get(at.group)! }
  return {
    ...layout,
    root: node(layout.root),
    groups: layout.groups.map((group) => ({ ...group, id: ids.get(group.id)! })),
    focused: ids.get(layout.focused)!,
    nextId: first + layout.groups.length
  }
}

/**
 * Holds `layout` as `key`, in place of the one it had. Its groups are numbered
 * anew: a pane is drawn, measured and maximized by its group's id, so no two
 * arrangements may share one.
 */
export const holdArrangement = (arrangements: Arrangements, key: string, layout: PaneLayout): Arrangements => ({
  ...arrangements,
  all: new Map(arrangements.all).set(key, numberedFrom(layout, freeGroupId(arrangements)))
})

/** Puts the arrangement `key` on show; one that is not held changes nothing. */
export const showArrangement = (arrangements: Arrangements, key: string): Arrangements =>
  key === arrangements.shown || !arrangements.all.has(key) ? arrangements : { ...arrangements, shown: key }

/** The layout, with the next group it opens numbered past every arrangement's. */
const numbering = (layout: PaneLayout, next: number): PaneLayout =>
  layout.nextId >= next ? layout : { ...layout, nextId: next }

/** Changes the arrangement on show. */
export function changeOnShow(arrangements: Arrangements, op: (layout: PaneLayout) => PaneLayout): Arrangements {
  const layout = numbering(arrangementOnShow(arrangements), freeGroupId(arrangements))
  return { ...arrangements, all: new Map(arrangements.all).set(arrangements.shown, op(layout)) }
}

/** Changes every arrangement held, for what is true of a tab wherever it is. */
export function changeHeld(arrangements: Arrangements, op: HeldChange): Arrangements {
  let next = freeGroupId(arrangements)
  const all = new Map<string, PaneLayout>()
  for (const [key, layout] of arrangements.all) {
    const others = [...arrangements.all.values()].filter((each) => each !== layout)
    const changed = op(numbering(layout, next), { onShow: key === arrangements.shown, others })
    next = Math.max(next, changed.nextId)
    all.set(key, changed)
  }
  return { ...arrangements, all }
}

/**
 * Every arrangement as it can be drawn (`reconcile`). What must have a tab and
 * has none in any of them is given one in the arrangement on show.
 */
export function reconcileArrangements(
  arrangements: Arrangements,
  keep: (ref: PaneRef) => boolean,
  extra: readonly PaneRef[]
): Arrangements {
  const layouts = [...arrangements.all.values()]
  const unplaced = extra.filter((ref) => !heldIn(layouts, paneId(ref)))
  return {
    ...arrangements,
    all: new Map(
      [...arrangements.all].map(([key, layout]) => [
        key,
        reconcile(layout, keep, key === arrangements.shown ? unplaced : [])
      ])
    )
  }
}
