import type { GlobalShortcut } from 'electron'
import type { PanelDragAt } from '../shared/panelWindows'

export interface PanelDrag {
  follow(at: PanelDragAt): void
  /** Whether Escape was pressed outside the window during the drag that ended last. Asked once. */
  cancelled(): boolean
}

/**
 * Hears Escape while a panel's header is dragged outside Floti's window. The
 * system has the keys then, and ends a drag that is cancelled there just as one
 * that is let go. The key is held for one press and for no longer than the
 * pointer is outside: a second press reaches the drag, which ends.
 */
export function createPanelDrag(keys: Pick<GlobalShortcut, 'register' | 'unregister'>): PanelDrag {
  let isHeld = false
  let isCancelled = false

  const letGo = (): void => {
    if (isHeld) keys.unregister('Escape')
    isHeld = false
  }

  return {
    follow(at) {
      letGo()
      if (at === 'start') isCancelled = false
      if (at !== 'outside' || isCancelled) return
      // Refused where another program has the key: a drag there ends as one that is let go.
      isHeld = keys.register('Escape', () => {
        isCancelled = true
        letGo()
      })
    },
    cancelled() {
      const was = isCancelled
      isCancelled = false
      return was
    }
  }
}
