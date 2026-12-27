import { useState, type JSX } from 'react'
import { Capsules, type PageCapsule, type PanelCapsule } from '@floti/ui'
import { useCapsules, type CapsulesFrom } from './useCapsules'

export interface SessionCapsulesProps extends CapsulesFrom {
  /** The session whose terminal it is under. */
  session: number
  /** The web pages it drives that have no panel. */
  pages: readonly PageCapsule[]
  /** The panels set aside in the arrangement on show that are found here. */
  panels: readonly PanelCapsule[]
  /** Whether its first request has the window's one main button. */
  main: boolean
  onOpen: (child: number) => void
  onOpenPage: (page: number) => void
  onOpenPanel: (panel: string) => void
}

/** The sessions whose list the user unfolded, as `host/session`: it is as they left it when they come back to the terminal. */
const unfoldedOf = new Set<string>()

/** Under a session's terminal: its child sessions and commands, its web pages and the panels set aside. Nothing where it has none. */
export function SessionCapsules({ session, pages, panels, main, onOpen, onOpenPage, onOpenPanel, ...from }: SessionCapsulesProps): JSX.Element | null {
  const { capsules, onAnswer } = useCapsules(from)
  const key = `${from.host}/${String(session)}`
  const [unfolded, setUnfolded] = useState(() => unfoldedOf.has(key))
  const onUnfolded = (now: boolean): void => {
    if (now) unfoldedOf.add(key)
    else unfoldedOf.delete(key)
    setUnfolded(now)
  }
  if (capsules.length === 0 && pages.length === 0 && panels.length === 0) return null
  return (
    <div className="flex max-h-[45%] shrink-0 flex-col border-t border-border bg-surface px-[22px] pb-3.5">
      <div className="flex min-h-0 w-full max-w-[760px] flex-col">
        <Capsules {...{ capsules, pages, panels, main, onOpen, onOpenPage, onOpenPanel, onAnswer, unfolded, onUnfolded }} />
      </div>
    </div>
  )
}
