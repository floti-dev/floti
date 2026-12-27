import { useEffect } from 'react'
import { browserPageBlank } from '@floti/ui'
import type { BrowserState } from '../../../shared/ipc'

/** The window's pages as `useBrowsers` holds them. */
export interface BrowserPagesView {
  views: ReadonlyMap<number, BrowserState>
  setShowing: (id: number, showing: boolean) => void
}

/**
 * Which pages are on screen (`onShow`), told to every view. A page reports its
 * own rectangle while it is mounted; one that goes behind another page or tab,
 * into a pane the maximized one hides or into an arrangement that is not on
 * show, has to be stood down by something that is still rendering. It is
 * hidden, never closed.
 */
export function useBrowserShowing({ views, setShowing }: BrowserPagesView, onShow: ReadonlySet<number>): void {
  useEffect(() => {
    // A blank page's view is clear and would take the clicks meant for the
    // empty state drawn under it, so it stays off the screen until it loads.
    for (const [id, page] of views) setShowing(id, onShow.has(id) && !browserPageBlank(page))
  }, [views, onShow, setShowing])
}
