import { useCallback, useRef, useState } from 'react'
import { bridgeFor } from '../bridge'
import { readable } from '../errors'

/** What a toast's one button says: Undo, or Show for what leads to what was done. */
export type ToastAction = 'Undo' | 'Show'

/** A change to an agent made without asking, with its Undo: null once Undo put it back, else why not. */
export interface AgentToast {
  key: number
  title: string
  detail: string | null
  undo: () => Promise<string | null>
  action: ToastAction
  undoing: boolean
  error: string | null
}

export interface AgentToastState {
  /** The one toast, until it is closed or the next replaces it; nothing closes it on a timer. */
  toast: AgentToast | null
  /** `gone` is run once there is no Undo any more: it was done, or the toast was closed or replaced. */
  raise: (
    title: string,
    detail: string | null,
    undo: () => Promise<string | null>,
    gone?: () => void,
    action?: ToastAction
  ) => void
  /** Runs the toast's Undo: it goes once that worked, and says why when it did not. */
  runUndo: () => Promise<void>
  close: () => void
}

export function useAgentToast(): AgentToastState {
  const [toast, setToast] = useState<AgentToast | null>(null)

  const whenGone = useRef<(() => void) | undefined>(undefined)
  const leave = useCallback((next?: () => void) => {
    const gone = whenGone.current
    whenGone.current = next
    gone?.()
  }, [])

  const raise = useCallback(
    (
      title: string,
      detail: string | null,
      undo: () => Promise<string | null>,
      gone?: () => void,
      action: ToastAction = 'Undo'
    ): void => {
      leave(gone)
      setToast((current) => ({ key: (current?.key ?? 0) + 1, title, detail, undo, action, undoing: false, error: null }))
    },
    [leave]
  )

  const runUndo = async (): Promise<void> => {
    if (toast === null || toast.undoing) return
    setToast({ ...toast, undoing: true, error: null })
    const gone = whenGone.current
    const problem = await toast.undo()
    if (problem === null && whenGone.current === gone) leave()
    setToast((current) =>
      current?.key !== toast.key ? current : problem === null ? null : { ...current, undoing: false, error: problem }
    )
  }

  const close = useCallback(() => {
    leave()
    setToast(null)
  }, [leave])
  return { toast, raise, runUndo, close }
}

/** Undo by the host's `agents:restore`: null once it put the agent back, else why not. */
export const restoreAgent =
  (host: string, name: string, after?: () => void) =>
  async (): Promise<string | null> => {
    try {
      const result = await bridgeFor(host).invoke('agents:restore', { name })
      if (result.refusal !== null) return result.refusal
      after?.()
      return null
    } catch (err) {
      return readable(err)
    }
  }
