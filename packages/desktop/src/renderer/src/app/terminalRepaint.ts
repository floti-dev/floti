import type { DesktopBridge } from '../../../shared/ipc'
import { repaintTerminals } from '../terminal'

/**
 * Redraws every terminal in the window with a fresh glyph atlas whenever the
 * GPU may have spoiled it: main says the computer woke or its screen was
 * unlocked (`power:resumed`), or the page comes back after being hidden, which
 * is when a minimised or covered window can have missed either. See
 * `repaintTerminals` for why a resize does not do it.
 *
 * Returns the function that stops watching.
 */
export function watchForRepaint(
  bridge: Pick<DesktopBridge, 'on'>,
  doc: Document = document,
  repaint: () => void = repaintTerminals
): () => void {
  const offResumed = bridge.on('power:resumed', () => repaint())
  let hidden = doc.visibilityState === 'hidden'
  const onVisibility = (): void => {
    if (doc.visibilityState === 'hidden') {
      hidden = true
      return
    }
    if (!hidden) return
    hidden = false
    repaint()
  }
  doc.addEventListener('visibilitychange', onVisibility)
  return () => {
    offResumed()
    doc.removeEventListener('visibilitychange', onVisibility)
  }
}
