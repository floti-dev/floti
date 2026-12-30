import { useCallback, useRef, useState } from 'react'
import { bridgeFor } from '../bridge'
import { readable } from '../errors'

/** What a toast's one button says: Undo, Resume for a session that was ended, Show for what leads to what was done, or Copy for words that went nowhere. */
export type ToastAction = 'Undo' | 'Resume' | 'Show' | 'Copy'

/** A change made without asking, with its Undo: null once Undo put it back, else why not. A null `undo` is no button. */
export interface AgentToast {
  key: number
  title: string
  detail: string | null
  undo: (() => Promise<string | null>) | null
  action: ToastAction
  undoing: boolean
  error: string | null
}

export interface AgentToastState {
  /**
   * The toasts, the newest last. Each stays until its Undo worked or it is
   * closed, and nothing closes one on a timer, so what follows a change never
   * takes the change's Undo away.
   */
  toasts: readonly AgentToast[]
  /**
   * `gone` is run once there is no Undo any more: it was done, or the toast was
   * closed or replaced. Two things are replaced: a toast with Show by the next
   * with Show, and one that is `about` something by the next about the same.
   */
  raise: (
    title: string,
    detail: string | null,
    undo: (() => Promise<string | null>) | null,
    gone?: () => void,
    action?: ToastAction,
    about?: string
  ) => void
  /** Runs a toast's Undo: the toast goes once that worked, and says why when it did not. */
  runUndo: (key: number) => Promise<void>
  close: (key: number) => void
}

/** A toast, and what only this hook reads of it. */
interface Standing extends AgentToast {
  gone: (() => void) | undefined
  about: string | undefined
}

export function useAgentToast(): AgentToastState {
  const [toasts, setToasts] = useState<readonly Standing[]>([])
  /** The toasts as they are now, before they are drawn. */
  const standing = useRef<readonly Standing[]>([])
  const lastKey = useRef(0)

  const stand = useCallback((next: readonly Standing[]): void => {
    const left = standing.current.filter(({ key }) => !next.some((each) => each.key === key))
    standing.current = next
    setToasts(next)
    for (const { gone } of left) gone?.()
  }, [])

  const raise = useCallback<AgentToastState['raise']>(
    (title, detail, undo, gone, action = 'Undo', about) => {
      const replaced = (each: Standing): boolean =>
        action === 'Show' ? each.action === 'Show' : about !== undefined && each.about === about
      lastKey.current += 1
      const toast = { key: lastKey.current, title, detail, undo, action, undoing: false, error: null, gone, about }
      stand([...standing.current.filter((each) => !replaced(each)), toast])
    },
    [stand]
  )

  const close = useCallback((key: number): void => stand(standing.current.filter((each) => each.key !== key)), [stand])

  const runUndo = useCallback(
    async (key: number): Promise<void> => {
      const change = (to: Partial<AgentToast>): void =>
        stand(standing.current.map((each) => (each.key === key ? { ...each, ...to } : each)))
      const toast = standing.current.find((each) => each.key === key)
      if (toast === undefined || toast.undo === null || toast.undoing) return
      change({ undoing: true, error: null })
      const problem = await toast.undo()
      if (problem === null) close(key)
      else change({ undoing: false, error: problem })
    },
    [stand, close]
  )

  return { toasts, raise, runUndo, close }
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
