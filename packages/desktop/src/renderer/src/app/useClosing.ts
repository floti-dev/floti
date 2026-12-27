import { useCallback } from 'react'
import {
  closeTab,
  findTab,
  groupById,
  hostOf,
  LOCAL_HOST_KEY,
  paneId,
  returnsToFamily,
  type TerminalRef
} from '@floti/core/types'
import { heldIn } from './arrangements'
import { hostSessionTabs } from './bridge'
import { carriedSessionIds, closeKeepingRunning, type FamilyScope } from './hostTabs'
import { disposeShell, terminalShellKey } from './pterms'
import { disposeTerminal } from './terminals'
import type { ArrangementsState } from './useArrangements'

export interface ClosingDeps {
  arrangements: Pick<ArrangementsState, 'onShow' | 'notShown' | 'commit' | 'commitHeld'>
  family: FamilyScope | null
  /** Ends a session, asking first while it runs; its tab goes once it has ended. */
  endSession: (host: string, id: number) => void
  /** Whether a terminal is not this device's own, which closing its tab leaves running. */
  isElsewhere: (ref: TerminalRef) => boolean
  closePages: () => void
  /** The restore offer, set aside. */
  notNow: () => void
  /** Forgets what an agent's page in this tab was holding. */
  forgetAgentPage: (tab: string) => void
}

export interface Closing {
  /** Closes the tab with this id on show, ending what goes with it. */
  closeAny: (tab: string) => void
  /** Closes a terminal's tab, ending its shell or leaving it running on its host. */
  closeTerminal: (ref: TerminalRef, keepRunning: boolean) => void
  /** Closes a session's tab and leaves the session running. */
  keepRunning: (id: number, host?: string) => void
}

/**
 * Closing a tab, and what ends with it. A tab goes from the arrangement on
 * show. What it held (a shell, pages, a draft, a session's stream) ends with it
 * only where no other arrangement holds the same tab. A session or a terminal
 * that is itself ended goes from every arrangement.
 */
export function useClosing({
  arrangements: { onShow, notShown, commit, commitHeld },
  family,
  endSession,
  isElsewhere,
  closePages,
  notNow,
  forgetAgentPage
}: ClosingDeps): Closing {
  const keepRunning = useCallback(
    (id: number, host: string = LOCAL_HOST_KEY) =>
      closeKeepingRunning(
        id,
        host,
        { release: (session, on) => hostSessionTabs.release(session, on), disposeTerminal, commit },
        // What is still open here stays on its stream: a child its parent's
        // tab shows next, and a session another arrangement holds.
        returnsToFamily(onShow, family?.sessions.get(host) ?? [], id, host, family) ||
          carriedSessionIds(notShown, host, family).includes(id)
      ),
    [commit, onShow, notShown, family]
  )

  const closeTerminal = useCallback(
    (ref: TerminalRef, keep: boolean) => {
      const id = paneId(ref)
      if (keep && heldIn(notShown, id)) {
        commit((current) => closeTab(current, id))
        return
      }
      void disposeShell(terminalShellKey(ref.id), hostOf(ref), keep)
      commitHeld((current) => closeTab(current, id))
    },
    [commit, commitHeld, notShown]
  )

  const closeAny = useCallback(
    (id: string) => {
      const at = findTab(onShow, id)
      const ref = at === null ? undefined : groupById(onShow, at.group)?.tabs[at.index]
      if (ref === undefined) return
      if (ref.kind === 'session') {
        endSession(hostOf(ref), ref.id)
        return
      }
      if (ref.kind === 'terminal') {
        // What another device opened is that device's: it runs on.
        closeTerminal(ref, isElsewhere(ref))
        return
      }
      if (!heldIn(notShown, id)) {
        // The shell dies with its tab, not with a render: hiding the page
        // keeps it, closing the project ends it.
        if (ref.kind === 'project') void disposeShell(ref.path, hostOf(ref))
        // Hiding the pane keeps the pages; closing the tab destroys them all.
        if (ref.kind === 'browser') closePages()
        if (ref.kind === 'agent' || ref.kind === 'agent-draft') forgetAgentPage(id)
      }
      // Closing the offer is "not now", the same as its button.
      if (ref.kind === 'restore') notNow()
      commit((current) => closeTab(current, id))
    },
    [onShow, notShown, commit, endSession, closeTerminal, isElsewhere, closePages, notNow, forgetAgentPage]
  )

  return { closeAny, closeTerminal, keepRunning }
}
