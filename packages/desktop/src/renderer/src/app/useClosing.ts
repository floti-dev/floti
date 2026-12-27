import { useCallback } from 'react'
import { hostOf, paneId, panelsOf, type Arrangement, type PanelRef, type SessionRef, type TerminalRef } from '@floti/core/types'
import { closeEverywhere, closePage } from './arrangements'
import { bridgeFor } from './bridge'
import { disposeShell, holdsShell, shellRuns, terminalShellKey } from './pterms'
import type { ArrangementsState } from './useArrangements'

export interface ClosingDeps {
  arrangements: Pick<ArrangementsState, 'onShow' | 'shown' | 'out' | 'page' | 'change' | 'closeAt' | 'at'>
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
  /** Closes a panel on show, or one that is out in a window. Nothing it shows ends with it. */
  close: (id: string) => void
  /** Lets go of what only a panel had that no arrangement holds any more. */
  letGo: (ref: PanelRef) => void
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
  const { onShow, shown, out, page, change, closeAt, at } = arrangements

  const letGo = useCallback(
    (ref: PanelRef) => {
      if (ref.kind === 'session' && hasEnded(ref)) forget(ref)
      if (ref.kind === 'terminal') {
        const shell = terminalShellKey(ref.id)
        void disposeShell(shell, hostOf(ref), shellRuns(shell, hostOf(ref)))
      }
      if (ref.kind === 'browser' && ref.page !== undefined) closeWebPage(ref.page)
    },
    [hasEnded, forget, closeWebPage]
  )

  const close = useCallback(
    (id: string) => {
      const panelIn = (arrangement: Arrangement): PanelRef | undefined => panelsOf(arrangement).find((each) => paneId(each) === id)
      const here = panelIn(onShow)
      const away = here === undefined ? out.find(({ key }) => panelIn(at(key)) !== undefined) : undefined
      const [ref, key] = away === undefined ? [here, shown] : [panelIn(at(away.key)), away.key]
      if (ref === undefined || key === null || !closeAt(key, id)) return
      letGo(ref)
    },
    [onShow, shown, out, at, closeAt, letGo]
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
    if (page.kind === 'agent' || page.kind === 'agent-draft') forgetAgentPage(paneId(page))
    // Closing the offer is "not now", the same as its button.
    if (page.kind === 'restore') notNow()
    change(closePage)
  }, [page, change, forgetAgentPage, notNow])

  return { close, letGo, leavePage, endTerminal }
}
