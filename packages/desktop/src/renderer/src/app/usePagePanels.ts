import { useEffect, useLayoutEffect, useRef } from 'react'
import { hostOf, LOCAL_HOST_KEY, type PanelRef } from '@floti/core/types'
import type { PageCapsule } from '@floti/ui'
import type { BrowserState } from '../../../shared/ipc'
import type { PageOpening } from './useBrowsers'

export interface PagePanelsDeps {
  /** Every web page there is, by its number. */
  views: ReadonlyMap<number, BrowserState>
  /** How the pages that the window did not ask for came. */
  openings: ReadonlyMap<number, PageOpening>
  /** Every panel of every arrangement. */
  held: readonly PanelRef[]
  /** Whether the first arrangement is on show, so that there is somewhere to put a page. */
  settled: boolean
  /** Opens a panel for a page that has had none. */
  place: (page: BrowserState, opening: PageOpening | null) => void
  close: (page: number) => void
}

/** Whether a running session drives the page, or may. */
const isDriven = ({ openerRunning, sharedWith }: BrowserState): boolean => openerRunning || sharedWith !== null

export const NO_PAGES: readonly PageCapsule[] = []

/** The web pages a session of this PC drives that no arrangement holds: its capsules lead back to them. */
export function drivenPages(
  session: number,
  views: PagePanelsDeps['views'],
  held: readonly PanelRef[],
  icons: ReadonlyMap<number, string>
): readonly PageCapsule[] {
  const shown = new Set(held.flatMap((ref) => (ref.kind === 'browser' ? [ref.page] : [])))
  const pages = [...views.values()].filter(
    (page) =>
      !shown.has(page.id) && ((page.openerRunning && page.openerSession === session) || page.sharedWith?.session === session)
  )
  return pages.map(({ id, title, url, host }) => ({ page: id, name: title || url || 'New page', site: host, picture: icons.get(id) ?? null }))
}

/**
 * One panel for each web page. A page that a page or a session opened gets
 * its panel here, and so does one that was there before this window was. One
 * that no arrangement holds any more is closed, unless a running session still
 * drives it: that one stays until the session closes it or ends.
 */
export function usePagePanels({ views, openings, held, settled, place, close }: PagePanelsDeps): void {
  /** The pages a panel was asked for, and whether it has been there yet. */
  const placed = useRef(new Map<number, boolean>())
  const act = useRef({ place, close })
  useLayoutEffect(() => {
    act.current = { place, close }
  })
  useEffect(() => {
    if (!settled) return
    const shown = new Set(held.flatMap((ref) => (ref.kind === 'browser' && hostOf(ref) === LOCAL_HOST_KEY ? [ref.page] : [])))
    for (const id of placed.current.keys()) if (!views.has(id)) placed.current.delete(id)
    for (const [id, page] of views) {
      const wasThere = placed.current.get(id)
      if (shown.has(id)) placed.current.set(id, true)
      else if (wasThere === undefined) {
        placed.current.set(id, false)
        act.current.place(page, openings.get(id) ?? null)
      } else if (wasThere && !isDriven(page)) act.current.close(id)
    }
  }, [views, openings, held, settled])
}
