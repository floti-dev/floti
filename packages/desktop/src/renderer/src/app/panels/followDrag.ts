import { desktop } from '../bridge'

/**
 * Tells main whether the pointer is in `view` while a panel is dragged, from
 * its start on: outside, no page is told of a key. Returns what says it ended.
 */
export function followDrag(view: Window): () => void {
  const listening = new AbortController()
  let isOutside = false
  const now = (outside: boolean): void => {
    if (outside === isOutside) return
    isOutside = outside
    desktop.send('panelWindow:drag', { at: outside ? 'outside' : 'inside' })
  }
  desktop.send('panelWindow:drag', { at: 'start' })
  const options = { capture: true, signal: listening.signal }
  view.addEventListener('dragenter', () => now(false), options)
  view.addEventListener('dragover', () => now(false), options)
  view.addEventListener('dragleave', (event) => event.relatedTarget === null && now(true), options)
  return () => {
    if (listening.signal.aborted) return
    listening.abort()
    desktop.send('panelWindow:drag', { at: 'end' })
  }
}
