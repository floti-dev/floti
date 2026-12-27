import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { floatsOver, overlayOpen } from '@floti/ui'

/**
 * Gives the keyboard to the panel that is marked: what was pressed to show it
 * is a button elsewhere, which would keep it. A web page has its own, which
 * only main can give it (`focusPage`, false for one that shows nothing yet),
 * and not while something floats over it: it is a still then. Not while a
 * dialog or a menu is up, which has it.
 */
export function keyboardToPanel(focusPage: (page: number) => boolean): void {
  if (overlayOpen()) return
  const panel = document.querySelector<HTMLElement>('[data-panel-focused]')
  if (panel === null) return
  const page = /^browser:(\d+)$/.exec(panel.dataset['panel'] ?? '')?.[1]
  if (page !== undefined && !floatsOver(panel.getBoundingClientRect(), Number(page)) && focusPage(Number(page))) return
  // In an artifact's page or a field already: it stays.
  if (panel.querySelector('.pane-body')?.contains(document.activeElement) === true) return
  const own = panel.querySelector<HTMLElement>('.xterm textarea') ?? panel.querySelector<HTMLElement>('iframe[data-plugin-frame]')
  ;(own ?? panel).focus({ preventScroll: true })
}

/**
 * Asks for the keyboard to go to the panel in focus. It is state, so it is
 * drawn together with whatever changed the panels in the same event, and the
 * keyboard goes where the mark is by then. A frame asked for instead can come
 * before React has drawn, and what is typed next would go to the old panel.
 */
export function useKeyboardToPanel(focusPage: (page: number) => boolean): () => void {
  const [asked, setAsked] = useState(0)
  const latest = useRef(focusPage)
  useLayoutEffect(() => {
    latest.current = focusPage
  })
  useEffect(() => {
    if (asked > 0) keyboardToPanel((page) => latest.current(page))
  }, [asked])
  return useCallback(() => setAsked((times) => times + 1), [])
}
