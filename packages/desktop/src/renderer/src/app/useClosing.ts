import { useCallback, useEffect } from 'react'
import { hostOf, paneId, panelsOf, type Arrangement, type PanelRef, type SessionRef, type TerminalRef } from '@floti/core/types'
import { closeEverywhere, closePage } from './arrangements'
import { bridgeFor } from './bridge'
import { readable } from './errors'
import { terminalPanels } from './plainTerminals'
import { disposeShell, onShellExit, shellRuns, terminalShellKey } from './pterms'
import type { ArrangementsState } from './useArrangements'

export interface ClosingDeps {
  arrangements: Pick<ArrangementsState, 'onShow' | 'shown' | 'out' | 'page' | 'change' | 'closeAt' | 'at' | 'held'>
  /** Takes a session out of the group whose arrangement has this key. False for what is no group's session. */
  takeOut: (key: string, session: SessionRef) => boolean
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
  /** Says why a terminal was not ended, or null as another is asked for. */
  onProblem: (problem: string | null) => void
}

export interface Closing {
  /** Closes a panel on show, or one that is out in a window: a session of a group leaves that. Nothing it shows ends with it. */
  close: (id: string) => void
  /** Lets go of what only a panel had that no arrangement holds any more. */
  letGo: (ref: PanelRef) => void
  /** Closes the page over the arrangement. */
  leavePage: () => void
  /** Ends a terminal, and closes its panels once its host has ended it. */
  endTerminal: (ref: TerminalRef) => void
}

/**
 * Closing a panel, and what goes with it. A session and a terminal run on, and
 * the sidebar lists them. What only the panel had - an ended session's last
 * screen, a web page - goes once no arrangement holds it. A terminal whose
 * shell exits takes its panel with it, wherever that is.
 */
export function useClosing({ arrangements, takeOut, hasEnded, forget, closePage: closeWebPage, notNow, forgetAgentPage, onProblem }: ClosingDeps): Closing {
  const { onShow, shown, out, page, change, closeAt, at, held } = arrangements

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
      if (ref === undefined || key === null) return
      if (ref.kind === 'session' && takeOut(key, ref)) return
      if (!closeAt(key, id)) return
      letGo(ref)
    },
    [onShow, shown, out, at, takeOut, closeAt, letGo]
  )

  const endTerminal = useCallback(
    (ref: TerminalRef) => {
      const host = hostOf(ref)
      const end = async (): Promise<void> => {
        // By its number and start: it need not be drawn here, and its panel may have lost it while its host runs it still.
        if (ref.pterm !== undefined) await bridgeFor(host).invoke('pterm:close', { id: ref.pterm, startedAtMs: ref.startedAtMs ?? null })
        await disposeShell(terminalShellKey(ref.id), host)
        change((current) => closeEverywhere(current, paneId(ref)))
      }
      onProblem(null)
      end().catch((error: unknown) => onProblem(readable(error)))
    },
    [change, onProblem]
  )

  useEffect(
    () =>
      onShellExit((key, host) => {
        const ref = terminalPanels(held).find((each) => terminalShellKey(each.id) === key && hostOf(each) === host)
        if (ref === undefined) return
        void disposeShell(key, host)
        change((current) => closeEverywhere(current, paneId(ref)))
      }),
    [held, change]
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
