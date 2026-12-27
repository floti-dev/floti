import type { JSX } from 'react'
import { useSecondsClock } from '../sessionView'
import { isCommandChild, sessionLabel, type FamilyRow, type SessionRecord, type UrgentState } from '@floti/core/types'
import { Capsules, capsulesOf, type PageCapsule, type PanelCapsule } from '@floti/ui'
import { childCapsule, type SessionNow } from './sessionSubject'
import { useAnswers } from './useAnswers'

export interface SessionCapsulesProps {
  host: string
  /** The session with what it started under it, once the window has it in a tree. */
  family: FamilyRow<SessionRecord> | undefined
  /** The web pages it drives that have no panel. */
  pages: readonly PageCapsule[]
  /** The panels set aside in the arrangement on show that are found here. */
  panels: readonly PanelCapsule[]
  /** What a child is doing now. */
  nowOf: (child: SessionRecord) => SessionNow
  /** Whether a child has a panel in the arrangement on show. */
  isOpen: (child: number) => boolean
  /** Whether its first request has the window's one main button. */
  main: boolean
  /** The window's clock, which moves every half minute. */
  now: number
  onOpen: (child: number) => void
  onOpenPage: (page: number) => void
  onOpenPanel: (panel: string) => void
  /** What they stand over: the terminal's foot, across the panel, or the chat's message box, in its column. */
  over?: 'terminal' | 'message'
}

/** Whether one of these waits on a question that can be answered in its capsule, and so has a main button. */
export const asksHere = (family: SessionCapsulesProps['family'], nowOf: SessionCapsulesProps['nowOf']): boolean =>
  family !== undefined &&
  family.children.some(({ session }) => {
    const { state, prompt } = nowOf(session)
    return state === 'waiting' && prompt !== undefined && prompt.answers.length > 0
  })

/** The child sessions and commands of the session they stand in, its web pages and the panels set aside. Nothing where it has none. */
export function SessionCapsules(props: SessionCapsulesProps): JSX.Element | null {
  const { host, family, pages, panels, nowOf, isOpen, main, now, onOpen, onOpenPage, onOpenPanel, over = 'terminal' } = props
  const children = (family?.children ?? []).map((row) => row.session)
  // The window's own clock is too coarse for a command, which counts its seconds.
  const clock = useSecondsClock(now, children.some((child) => child.status === 'running' && isCommandChild(child)))
  const stateOf = (session: SessionRecord): UrgentState | null => nowOf(session).state
  const promptOf = (child: SessionRecord) => {
    const { state, prompt } = nowOf(child)
    return state === 'waiting' ? prompt : undefined
  }
  const answers = useAnswers(host, children.map((child) => `${String(child.id)}:${promptOf(child)?.id ?? ''}`).join(' '))
  if (children.length === 0 && pages.length === 0 && panels.length === 0) return null
  const capsules = family === undefined ? [] : capsulesOf(
    family,
    (child) => {
      const prompt = promptOf(child)
      return {
        ...childCapsule(child, nowOf(child), sessionLabel(child), clock),
        request: prompt === undefined ? null : answers.requestOf(child.id, prompt),
        open: isOpen(child.id)
      }
    },
    stateOf
  )
  const drawn = (
    <Capsules
      capsules={capsules}
      pages={pages}
      panels={panels}
      main={main}
      onOpen={onOpen}
      onOpenPage={onOpenPage}
      onOpenPanel={onOpenPanel}
      onAnswer={(id, answer) => {
        const child = children.find((each) => each.id === id)
        const prompt = child && promptOf(child)
        if (prompt !== undefined) answers.give(id, prompt, answer)
      }}
    />
  )
  // The chat's box says how high the panel is (`SessionPanel`): the foot these stand in is as high as what is in it.
  if (over === 'message') return <div className="flex max-h-[40cqh] flex-col">{drawn}</div>
  return (
    <div className="flex max-h-[45%] shrink-0 flex-col border-t border-border bg-surface px-[22px] pb-3.5">
      <div className="flex min-h-0 w-full max-w-[760px] flex-col">{drawn}</div>
    </div>
  )
}
