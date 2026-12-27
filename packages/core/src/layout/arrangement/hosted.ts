import { paneId, type SessionRef } from '../panes'
import { marksOf, panelIdOf, panelsOf, withMarks, type Arrangement, type PanelRef } from './model'
import { closePanel, keepPanel, openPanel, opensInSpot, spotOf } from './rules'

/** A panel as its host lists it for an owner, in this device's words. */
export interface ListedPanel {
  ref: PanelRef
  maker: SessionRef | null
  /** Whether it was kept, on any device. */
  kept: boolean
}

/**
 * The arrangement set against the panels its host lists for the same owner:
 * what belongs here is the host's to say, and where it stands is this device's.
 *
 * - `null` is a host that could not be asked, and changes nothing.
 * - One listed and not here was opened on another device: it opens by the
 *   rules of `openPanel`, without the keyboard, in the place of what it
 *   replaced there when that was in the reused spot.
 * - One here that the host listed before and lists no more was closed on
 *   another device, and closes. One it never listed stays: it is on its way to
 *   the host, or is a child session, a command or an artifact, which are not
 *   listed at all.
 * - One kept on another device is kept here.
 *
 * The caller leaves out of `listed` what it has asked the host to remove and
 * the host has not answered yet, or it would open again.
 */
export function settleListed(arrangement: Arrangement, listed: readonly ListedPanel[] | null): Arrangement {
  if (listed === null) return arrangement
  let next = arrangement
  const here = new Set<string>()
  for (const { ref } of listed) {
    const id = panelIdOf(next, ref)
    if (id !== null) here.add(id)
  }
  for (const { ref, maker, kept } of listed) {
    let id = panelIdOf(next, ref)
    if (id === null) {
      // Two in one spot, from devices that opened at once: both are listed, so both stand.
      const spot = kept || !opensInSpot(ref) ? null : spotOf(next, maker)
      next = openPanel(next, ref, { maker, focus: false, keep: kept || (spot !== null && here.has(spot)) })
      id = paneId(ref)
      here.add(id)
    } else if (kept) {
      next = keepPanel(next, id)
    }
    if (!marksOf(next, id).listed) next = withMarks(next, id, { listed: true })
  }
  for (const id of panelsOf(next).map(paneId)) {
    if (marksOf(next, id).listed && !here.has(id)) next = closePanel(next, id)
  }
  return next
}
