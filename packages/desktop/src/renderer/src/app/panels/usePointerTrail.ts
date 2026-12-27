import { useEffect, useLayoutEffect, useRef } from 'react'
import type { TrailWay } from '@floti/core/types'
import { isMac, overlayOpen } from '@floti/ui'
import { mouseButtonBrowserCommand } from '../../../../shared/browserKeys'
import { desktop } from '../bridge'
import { eachWindow, panelWindowName, windowNamed } from './flotiWindows'

/** Which panel is meant: the one `under` the pointer, the one in the `window` of its own, or, for neither, the one with the keyboard. */
export type TrailTarget = { under: string } | { window: Window } | null

/**
 * Back and forward that the window itself does not see as a key: the mouse's
 * side buttons, and the keys pressed in an artifact's page.
 *
 * Windows and Linux deliver the buttons to the window as an `app-command`, and
 * main sends where the pointer was (`browser:pointerCommand`), over a web page's
 * view too, which is not of this page. macOS has no such event, and its buttons
 * are read here. It is the panel under the pointer that goes, whichever has the
 * keyboard.
 */
export function usePointerTrail(go: (at: TrailTarget, way: TrailWay) => void): void {
  const latest = useRef(go)
  useLayoutEffect(() => {
    latest.current = go
  })
  useEffect(
    () =>
      desktop.on('browser:pointerCommand', ({ command, at, window: name }) => {
        const view = windowNamed(name)
        if (view === null || (command !== 'back' && command !== 'forward') || overlayOpen(view) || overlayOpen()) return
        if (at === null) latest.current(null, command)
        else if (panelWindowName(view) !== undefined) latest.current({ window: view }, command)
        else {
          const under = [...view.document.querySelectorAll<HTMLElement>('[data-panel]')].find((panel) => {
            const box = panel.getBoundingClientRect()
            return at.x >= box.left && at.x < box.right && at.y >= box.top && at.y < box.bottom
          })
          if (under !== undefined) latest.current({ under: under.dataset['panel']! }, command)
        }
      }),
    []
  )
  useEffect(() => {
    if (!isMac()) return undefined
    return eachWindow((view) => {
      const hear = (event: MouseEvent): void => {
        const command = mouseButtonBrowserCommand(event.button)
        if ((command !== 'back' && command !== 'forward') || overlayOpen(view) || overlayOpen()) return
        const under = (event.target as Element).closest<HTMLElement>('[data-panel]')?.dataset['panel']
        const target = panelWindowName(view) !== undefined ? { window: view } : under === undefined ? null : { under }
        if (target === null) return
        event.preventDefault()
        latest.current(target, command)
      }
      view.addEventListener('mouseup', hear)
      return () => view.removeEventListener('mouseup', hear)
    })
  }, [])
}
