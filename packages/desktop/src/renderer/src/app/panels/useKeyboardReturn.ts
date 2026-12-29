import { useCallback, useMemo, useRef } from 'react'
import { isHTMLElement } from '@floti/ui'

export interface KeyboardReturn {
  /** Notes what has the keyboard, before a dialog takes it. */
  note: () => void
  /** The dialog closed: the keyboard goes back there, or with `giveBack` false stays with what it opened. */
  end: (giveBack: boolean) => void
}

const FIELD = 'input, textarea, select, [contenteditable="true"]'

/**
 * Gives the keyboard back to what had it before a dialog or a drag, or to the panel in
 * focus when that is gone. A web page that has the keyboard leaves it on its
 * panel in the document, so in a panel anything but a field gives it to what
 * the panel shows.
 */
export function useKeyboardReturn(keyboardToPanel: () => void): KeyboardReturn {
  const from = useRef<HTMLElement | null>(null)
  const note = useCallback(() => {
    const active = document.activeElement
    from.current = isHTMLElement(active) && active !== document.body ? active : null
  }, [])
  const end = useCallback(
    (giveBack: boolean) => {
      const back = from.current
      from.current = null
      if (!giveBack) return
      if (back?.isConnected !== true) {
        keyboardToPanel()
        return
      }
      requestAnimationFrame(() => {
        back.focus()
        if (!back.matches(FIELD) && back.closest('[data-panel]') !== null) keyboardToPanel()
      })
    },
    [keyboardToPanel]
  )
  return useMemo(() => ({ note, end }), [note, end])
}
