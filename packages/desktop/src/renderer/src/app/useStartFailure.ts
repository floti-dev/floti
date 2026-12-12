import { useCallback, useState } from 'react'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import type { TreeLaunchFailure } from './launchNotice'

/** A project's folder and name, as a start from its row or page names it. */
export interface StartedIn {
  path: string
  name: string
}

export interface StartFailure {
  /** The failure of the last start from a project's row or page, on any host; null once a start begins. */
  failure: TreeLaunchFailure | null
  /**
   * A start from a project's row or page begins: whatever the one before it
   * left is cleared, the plain start's and a picked or remote one's alike.
   * `plainHere` names the project of a plain start on this PC, whose failure
   * the session list keeps (`plain.error`).
   */
  begin: (plainHere?: StartedIn) => void
  /** A picked start, or a start on a host on another computer, failed. */
  fail: (failure: TreeLaunchFailure) => void
  /** The failure's sentence where it was a start in `path` on `host`; null otherwise. */
  textFor: (host: string, path: string) => string | null
  /** Its Dismiss: both kinds go. */
  dismiss: () => void
}

/**
 * The one failure a project's `+`, its right-click menu or its page's Start
 * leaves, whichever of them started last. A plain start on this PC keeps its
 * error in the session list (`useSessions`); every other start keeps it here.
 * Each start clears both, so a start that succeeds after one that failed
 * leaves nothing of the earlier one on the page or over the panes.
 */
export function useStartFailure(plain: { error: string | null; dismiss: () => void }): StartFailure {
  const [own, setOwn] = useState<TreeLaunchFailure | null>(null)
  const [plainAt, setPlainAt] = useState<StartedIn | null>(null)
  const { error, dismiss: dismissPlain } = plain

  const begin = useCallback(
    (plainHere?: StartedIn) => {
      setOwn(null)
      dismissPlain()
      if (plainHere !== undefined) setPlainAt(plainHere)
    },
    [dismissPlain]
  )
  const dismiss = useCallback(() => {
    setOwn(null)
    dismissPlain()
  }, [dismissPlain])

  const failure: TreeLaunchFailure | null =
    own ?? (error !== null && plainAt !== null ? { host: LOCAL_HOST_KEY, ...plainAt, text: error } : null)
  const textFor = (host: string, path: string): string | null =>
    failure !== null && failure.host === host && failure.path === path ? failure.text : null

  return { failure, begin, fail: setOwn, textFor, dismiss }
}
