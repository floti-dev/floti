import { useEffect } from 'react'
import type { BrowserCommand } from '../../../shared/browserKeys'
import { desktop } from './bridge'
import { windowNamed } from './panels/flotiWindows'

/** On the element that holds a page's view and its bar: the page's id. */
export const BROWSER_PAGE_ATTRIBUTE = 'data-browser-page'

/**
 * The mouse's back and forward buttons. Windows and Linux deliver them to the
 * window as an `app-command`, and main sends where the pointer was
 * (`browser:pointerCommand`); the page the pointer is over goes back or
 * forward - over its view or its bar, and for the page in front of the
 * browser over the strip too.
 *
 * It is a page on screen, not the focused pane's: a click in a page's native
 * view never focuses its pane, so with the browser beside a session the
 * buttons would otherwise do nothing over a page the user is looking at. A
 * page an agent drives in the background is never the target. macOS has no
 * such event, and the browser's own `onMouseUp` in `App.tsx` reads the
 * buttons there.
 */
export function useBrowserPointerCommands(
  onShow: ReadonlySet<number>,
  run: (page: number, command: BrowserCommand) => void
): void {
  useEffect(
    () =>
      desktop.on('browser:pointerCommand', ({ command, at, window }) => {
        for (const element of windowNamed(window)?.document.querySelectorAll(`[${BROWSER_PAGE_ATTRIBUTE}]`) ?? []) {
          const page = Number(element.getAttribute(BROWSER_PAGE_ATTRIBUTE))
          const box = element.getBoundingClientRect()
          if (!onShow.has(page) || at.x < box.left || at.x >= box.right || at.y < box.top || at.y >= box.bottom) continue
          run(page, command)
          return
        }
      }),
    [onShow, run]
  )
}
