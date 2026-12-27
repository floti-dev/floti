import { useCallback, useMemo, useRef } from 'react'

export interface KeyboardReturn {
  /** Notes what has the keyboard, before a dialog takes it. */
  note: () => void
  /** The dialog closed: the keyboard goes back there, or with `giveBack` false stays with what it opened. */
  end: (giveBack: boolean) => void
}

/** Gives the keyboard back to what had it before a dialog, or to the panel in focus when that is gone. */
export function useKeyboardReturn(keyboardToPanel: () => void): KeyboardReturn {
  const from = useRef<HTMLElement | null>(null)
  const note = useCallback(() => {
    const active = document.activeElement
    from.current = active instanceof HTMLElement && active !== document.body ? active : null
  }, [])
  const end = useCallback(
    (giveBack: boolean) => {
      const back = from.current
      from.current = null
      if (!giveBack) return
      if (back?.isConnected === true) requestAnimationFrame(() => back.focus())
      else keyboardToPanel()
    },
    [keyboardToPanel]
  )
  return useMemo(() => ({ note, end }), [note, end])
}
