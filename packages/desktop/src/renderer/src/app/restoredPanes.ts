import {
  closeTab,
  openTab,
  paneId,
  placeRestored,
  replaceSessionTabs,
  sessionRef,
  type SavedPaneLayout
} from '@floti/core/types'
import { heldIn, type HeldChange } from './arrangements'

/**
 * Puts this PC's restored sessions where the lost ones were, and closes the
 * offer. `pairs` maps each lost session's row id to the one that reopened it.
 *
 * One lost with its host while its tab was open comes back in that tab, in
 * every arrangement that has it. One lost with the desktop goes back where the
 * saved layout had it, and one neither names still opens: it was asked for.
 * Those two land in the arrangement on show. `toTabs` are the sessions such a
 * tab is opened for: a child under a parent that runs is not among them
 * (`restoredToTabs`), and shows in its parent's.
 */
export const restoredInPlace =
  (saved: SavedPaneLayout | null, pairs: ReadonlyMap<number, number>, toTabs: readonly number[]): HeldChange =>
  (current, { onShow, others }) => {
    const inPlace = replaceSessionTabs(closeTab(current, 'restore'), pairs)
    if (!onShow) return inPlace
    const homeless = new Map([...pairs].filter(([lost]) => !heldIn([current, ...others], paneId(sessionRef(lost)))))
    let placed = placeRestored(inPlace, saved, homeless)
    // One with a tab already is brought forward by opening it, so only those without are opened.
    for (const id of homeless.values()) {
      if (toTabs.includes(id) && !heldIn([placed, ...others], paneId(sessionRef(id)))) placed = openTab(placed, sessionRef(id))
    }
    return placed
  }
