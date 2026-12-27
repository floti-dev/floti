import { useEffect } from 'react'
import { browserPageBlank } from '@floti/ui'
import type { BrowserState } from '../../../shared/ipc'

/** The window's pages as `useBrowsers` holds them. */
export interface BrowserPagesView {
  views: ReadonlyMap<number, BrowserState>
  /** The page in front of the Browser tab. */
  active: number | null
  setShowing: (id: number, showing: boolean) => void
}

/**
 * Which page is on screen, told to every view: the one in front of the
 * Browser tab, while that tab is on show (`tabShown`). A page reports its own
 * rectangle while it is mounted; one that goes behind another page, or a
 * Browser tab that goes behind another tab, into a pane the maximized one
 * hides or into an arrangement that is not on show, has to be stood down by
 * something that is still rendering. It is hidden, never closed.
 */
export function useBrowserShowing({ views, active, setShowing }: BrowserPagesView, tabShown: boolean): void {
  useEffect(() => {
    // A blank page's view is clear and would take the clicks meant for the
    // empty state drawn under it, so it stays off the screen until it loads.
    for (const [id, page] of views) setShowing(id, tabShown && id === active && !browserPageBlank(page))
  }, [views, tabShown, active, setShowing])
}
