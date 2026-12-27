import { useId, useState, type JSX } from 'react'
import { cn } from '../../lib/cn'
import { CaretIcon, ChildIcon } from '../icons'
import { NeedsYou } from '../NeedsYou'
import { capsuleCount, groupCapsules, needsYou } from './capsuleGroups'
import { CapsuleRow, FinishedRow, QuietRow } from './CapsuleRow'
import type { Capsule, CapsuleAnswer, PageCapsule, PanelCapsule } from './types'

export interface CapsulesProps {
  /** The session's child sessions and commands. */
  capsules: readonly Capsule[]
  /** The web pages it drives that have no panel. Nothing is drawn when it has none of either. */
  pages: readonly PageCapsule[]
  /** The panels that are set aside here. */
  panels?: readonly PanelCapsule[] | undefined
  /** Whether its first request has the window's one main button. */
  main: boolean
  /** Opens a capsule's panel, or goes to it when it is open. */
  onOpen: (id: number) => void
  onOpenPage: (page: number) => void
  onOpenPanel?: ((panel: string) => void) | undefined
  onAnswer: (id: number, answer: CapsuleAnswer) => void
  /** Whether the user unfolded it. */
  unfolded: boolean
  onUnfolded: (unfolded: boolean) => void
}

/**
 * What a session started, under its terminal: one line until it is unfolded,
 * and under it what needs the user, which is there either way.
 */
export function Capsules({ capsules, pages, panels = [], main, onOpen, onOpenPage, onOpenPanel, onAnswer, unfolded, onUnfolded }: CapsulesProps): JSX.Element | null {
  const listId = useId()
  const [showsFinished, setShowsFinished] = useState(false)
  if (capsules.length === 0 && pages.length === 0 && panels.length === 0) return null
  const { rows, open, finished } = groupCapsules(capsules)
  const asking = rows.filter(needsYou)
  const working = capsules.filter(({ state }) => state === 'busy').length
  const first = rows.find(({ request }) => request !== null && request.answers.length > 0)
  const draw = (capsule: Capsule): JSX.Element => (
    <CapsuleRow key={capsule.id} capsule={capsule} main={main && capsule === first} onOpen={onOpen} onAnswer={onAnswer} />
  )
  return (
    <section aria-label={capsules.length > 0 ? 'Child sessions and commands' : panels.length > 0 ? 'Panels' : 'Web pages'} data-capsules className="@container flex min-h-0 flex-col text-fg">
      <div className="flex h-9 shrink-0 items-center gap-2.5 text-secondary text-fg-muted">
        <button
          type="button"
          aria-expanded={unfolded}
          aria-controls={listId}
          onClick={() => onUnfolded(!unfolded)}
          className="flex min-w-0 items-center gap-2.5 rounded-small py-1 pr-1.5 pl-0.5 hover:bg-fill-faint"
        >
          <CaretIcon width={11} height={11} className={cn('shrink-0', unfolded && 'rotate-90')} />
          <span className="truncate text-label text-fg">{capsuleCount(capsules, pages, panels)}</span>
        </button>
        {open.length > 0 && <span className="shrink-0">{open.length} open</span>}
        {!unfolded && working > 0 && <span className="shrink-0">{working} working</span>}
        {!unfolded && asking.length > 0 && <NeedsYou count={asking.length} />}
        <span className="ml-auto hidden min-w-0 justify-end gap-1 overflow-hidden @[380px]:flex">
          {open.map(({ id, name }) => (
            <button
              key={id}
              type="button"
              aria-label={`Go to ${name}`}
              title={name}
              onClick={() => onOpen(id)}
              className="flex min-w-0 max-w-[180px] items-center gap-1.5 rounded-small px-1.5 py-1 hover:bg-fill-faint hover:text-fg"
            >
              <ChildIcon width={14} height={14} className="shrink-0" />
              <span className="truncate">{name}</span>
            </button>
          ))}
        </span>
      </div>
      <ul id={listId} hidden={!unfolded && asking.length === 0} className="m-0 flex min-h-0 list-none flex-col gap-[3px] overflow-y-auto p-0">
        {(unfolded ? rows : asking).map(draw)}
        {unfolded && pages.map(({ page, name, site, picture }) => (
          <li key={`page:${String(page)}`} data-page-capsule={page}>
            <QuietRow name={name} icon={{ kind: 'page', picture }} what={site} said={['web page', site]} onOpen={() => onOpenPage(page)} />
          </li>
        ))}
        {unfolded && panels.map(({ panel, name, icon, what, isPublic }) => (
          <li key={`panel:${panel}`} data-panel-capsule={panel}>
            <QuietRow name={name} icon={icon} what={what} said={isPublic === true ? [what, 'public'] : [what]} isPublic={isPublic} onOpen={() => onOpenPanel?.(panel)} />
          </li>
        ))}
        {unfolded && finished.length > 0 && (
          <li>
            <FinishedRow count={finished.length} open={showsFinished} onPress={() => setShowsFinished(!showsFinished)} />
          </li>
        )}
        {unfolded && showsFinished && finished.map(draw)}
      </ul>
    </section>
  )
}
