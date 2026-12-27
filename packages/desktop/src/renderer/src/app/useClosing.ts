import { useCallback } from 'react'
import { closePanel, hostOf, paneId, panelsOf, type SessionRef, type TerminalRef } from '@floti/core/types'
import { closeEverywhere, closePage, isHeld } from './arrangements'
import { bridgeFor } from './bridge'
import { disposeShell, holdsShell, shellRuns, terminalShellKey } from './pterms'
import type { ArrangementsState } from './useArrangements'

export interface ClosingDeps {
  arrangements: Pick<ArrangementsState, 'onShow' | 'notShown' | 'page' | 'change' | 'commit'>
  /** Whether a session has ended, and so is only here to be read. */
  hasEnded: (session: SessionRef) => boolean
  /** Forgets a session that has ended. */
  forget: (session: SessionRef) => void
  /** Closes a web page, once no panel shows it. */
  closePage: (page: number) => void
  /** The restore offer, set aside. */
  notNow: () => void
  /** Forgets what an agent's page was holding. */
  forgetAgentPage: (page: string) => void
}

export interface Closing {
  /** Closes a panel on show. Nothing it shows ends with it. */
  close: (id: string) => void
  /** Closes the page over the arrangement. */
  leavePage: () => void
  /** Ends a terminal and closes its panels. */
  endTerminal: (ref: TerminalRef) => void
}

/**
 * Closing a panel, and what goes with it. A session and a terminal run on, and
 * the sidebar lists them. What only the panel had - an ended session's last
 * screen, a web page - goes once no arrangement holds it.
 */
export function useClosing({ arrangements, hasEnded, forget, closePage: closeWebPage, notNow, forgetAgentPage }: ClosingDeps): Closing {
  const { onShow, notShown, page, change, commit } = arrangements

  const close = useCallback(
    (id: string) => {
      const ref = panelsOf(onShow).find((each) => paneId(each) === id)
      if (ref === undefined) return
      commit((current) => closePanel(current, id))
      if (isHeld(notShown, id)) return
      if (ref.kind === 'session' && hasEnded(ref)) forget(ref)
      if (ref.kind === 'terminal') {
        const shell = terminalShellKey(ref.id)
        void disposeShell(shell, hostOf(ref), shellRuns(shell, hostOf(ref)))
      }
      if (ref.kind === 'browser' && ref.page !== undefined) closeWebPage(ref.page)
    },
    [onShow, notShown, commit, hasEnded, forget, closeWebPage]
  )

  const endTerminal = useCallback(
    (ref: TerminalRef) => {
      const [shell, host] = [terminalShellKey(ref.id), hostOf(ref)]
      if (holdsShell(shell, host)) void disposeShell(shell, host)
      // One that was not drawn here since the window opened.
      else if (ref.pterm !== undefined) void bridgeFor(host).invoke('pterm:close', { id: ref.pterm })
      change((current) => closeEverywhere(current, paneId(ref)))
    },
    [change]
  )

  const leavePage = useCallback(() => {
    if (page === null) return
    // The shell on a project's page ends when that is closed, not when something is opened over it, and not while a panel shows it too.
    if (page.kind === 'project' && !isHeld([...panelsOf(onShow), ...notShown], paneId(page))) void disposeShell(page.path, hostOf(page))
    if (page.kind === 'agent' || page.kind === 'agent-draft') forgetAgentPage(paneId(page))
    // Closing the offer is "not now", the same as its button.
    if (page.kind === 'restore') notNow()
    change(closePage)
  }, [page, onShow, notShown, change, forgetAgentPage, notNow])

  return { close, leavePage, endTerminal }
}
