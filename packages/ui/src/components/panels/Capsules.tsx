import { useId, useState, type JSX } from 'react'
import { cn } from '../../lib/cn'
import { commandTone } from '../../lib/sessionstate'
import { Button } from '../Button'
import { BackendIcon, CaretIcon, CommandChildIcon } from '../icons'
import { rowFill } from '../ListRow'
import { StateMark } from '../StateMark'
import { capsuleCount, groupCapsules, needsYou } from './capsuleGroups'
import { spokenState, stateWord } from './panelState'
import { PanelIconView } from './PanelIconView'
import type { Capsule, CapsuleAnswer, PageCapsule, PanelCapsule, PanelIcon } from './types'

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
}

/** What a session started, over its terminal or message box: the one that needs the user first, with its answers. */
export function Capsules({ capsules, pages, panels = [], main, onOpen, onOpenPage, onOpenPanel, onAnswer }: CapsulesProps): JSX.Element | null {
  const listId = useId()
  const [folded, setFolded] = useState(false)
  const [showsFinished, setShowsFinished] = useState(false)
  if (capsules.length === 0 && pages.length === 0 && panels.length === 0) return null
  const { rows, open, finished } = groupCapsules(capsules)
  const asking = capsules.filter(needsYou).length
  const first = rows.find(({ request }) => request !== null && request.answers.length > 0)
  const draw = (capsule: Capsule): JSX.Element => (
    <CapsuleRow key={capsule.id} capsule={capsule} main={main && capsule === first} onOpen={onOpen} onAnswer={onAnswer} />
  )
  return (
    <section aria-label={capsules.length > 0 ? 'Child sessions and commands' : panels.length > 0 ? 'Panels' : 'Web pages'} data-capsules className="@container flex min-h-0 flex-col text-fg">
      <div className="flex h-9 shrink-0 items-center gap-2.5 text-secondary text-fg-muted">
        <button
          type="button"
          aria-expanded={!folded}
          aria-controls={listId}
          onClick={() => setFolded(!folded)}
          className="flex min-w-0 items-center gap-2.5 rounded-small py-1 pr-1.5 pl-0.5 hover:bg-fill-faint"
        >
          <CaretIcon width={11} height={11} className={cn('shrink-0', !folded && 'rotate-90')} />
          <span className="truncate text-label text-fg">{capsuleCount(capsules, pages, panels)}</span>
        </button>
        {open.length > 0 && <span className="shrink-0">{open.length} open</span>}
        {folded && asking > 0 && (
          <span className="flex min-w-0 items-center gap-1.5 text-fg">
            <StateMark state="waiting" size={11} />
            <span className="truncate">{asking === 1 ? '1 needs you' : `${String(asking)} need you`}</span>
          </span>
        )}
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
              <BranchDownIcon />
              <span className="truncate">{name}</span>
            </button>
          ))}
        </span>
      </div>
      <ul id={listId} hidden={folded} className="m-0 flex min-h-0 list-none flex-col gap-[3px] overflow-y-auto p-0">
        {rows.map(draw)}
        {pages.map(({ page, name, site, picture }) => (
          <li key={`page:${String(page)}`} data-page-capsule={page}>
            <QuietRow name={name} icon={{ kind: 'page', picture }} what={site} said={['web page', site]} onOpen={() => onOpenPage(page)} />
          </li>
        ))}
        {panels.map(({ panel, name, icon, what, isPublic }) => (
          <li key={`panel:${panel}`} data-panel-capsule={panel}>
            <QuietRow name={name} icon={icon} what={what} said={isPublic === true ? [what, 'public'] : [what]} isPublic={isPublic} onOpen={() => onOpenPanel?.(panel)} />
          </li>
        ))}
        {finished.length > 0 && (
          <li>
            <button
              type="button"
              aria-expanded={showsFinished}
              onClick={() => setShowsFinished(!showsFinished)}
              className={cn(ROW, rowFill(), 'text-secondary text-fg-muted')}
            >
              <StateMark state="ended" size={13} className="mx-px" />
              <span className="flex-1">{finished.length} finished</span>
              <CaretIcon width={11} height={11} className={cn('shrink-0', showsFinished && 'rotate-90')} />
            </button>
          </li>
        )}
        {showsFinished && finished.map(draw)}
      </ul>
    </section>
  )
}

const ROW = 'flex min-h-[calc(var(--floti-line)+4px)] w-full min-w-0 items-center gap-2.5 rounded-sheet px-3 text-left transition-colors'

interface QuietRowProps {
  name: string
  icon: PanelIcon
  /** What it is, or where it is from. */
  what: string
  /** The same for its accessible name. */
  said: readonly string[]
  isPublic?: boolean | undefined
  onOpen: () => void
}

/** One with no state: a web page or a panel. */
function QuietRow({ name, icon, what, said, isPublic = false, onOpen }: QuietRowProps): JSX.Element {
  return (
    <button type="button" aria-label={[name, ...said].filter(Boolean).join(', ')} title={what} onClick={onOpen} className={cn(ROW, rowFill())}>
      <span className="grid size-4 shrink-0 place-items-center text-fg-muted">
        <PanelIconView icon={icon} />
      </span>
      <span className="min-w-0 truncate text-control @[300px]:max-w-[60%]">{name}</span>
      {what !== '' && what !== name && <span className="hidden min-w-0 truncate text-secondary text-fg-muted @[300px]:inline">{what}</span>}
      {isPublic && <span className="shrink-0 text-secondary text-warn">Public</span>}
      <CaretIcon width={11} height={11} className="ml-auto shrink-0 text-fg-muted" />
    </button>
  )
}

interface CapsuleRowProps extends Pick<CapsulesProps, 'onOpen' | 'onAnswer'> {
  capsule: Capsule
  /** Its answer is the main button. */
  main: boolean
}

function CapsuleRow({ capsule, main, onOpen, onAnswer }: CapsuleRowProps): JSX.Element {
  const { id, name, backend, state, below, doing, age, request, open } = capsule
  const isCommand = backend === null
  const spoken = spokenState(state)
  const belowSays = below === 'waiting' && state !== 'waiting' ? 'One it started needs you' : null
  const isPressing = spoken !== null || belowSays !== null
  const says = spoken ?? belowSays ?? doing ?? (state === null ? null : stateWord(state))
  const label = [name, stateWord(state), belowSays, doing, open && 'open', age].filter(Boolean).join(', ')
  return (
    <li data-capsule={id} className={cn(request !== null && 'rounded-sheet bg-fill-faint pb-1.5')}>
      <button type="button" aria-label={label} title={doing ?? undefined} onClick={() => onOpen(id)} className={cn(ROW, rowFill())}>
        <span className={cn('grid size-4 shrink-0 place-items-center', isCommand && commandTone(state === 'lost' ? null : state))}>
          {isCommand ? <CommandChildIcon width={14} height={14} /> : <BackendIcon backend={backend} width={16} height={16} />}
        </span>
        <span className={cn('min-w-0 truncate text-control @[300px]:max-w-[60%]', isCommand && 'font-mono')}>{name}</span>
        {says !== null && (
          <span
            className={cn(
              // Where there is no room for words, the mark says it, and a command's glyph does.
              'min-w-0 items-center gap-1.5 text-secondary',
              isCommand && belowSays === null ? 'hidden @[300px]:flex' : 'flex shrink-0 @[300px]:shrink',
              isPressing ? 'font-medium' : 'text-fg-muted @[300px]:rounded-sheet @[300px]:bg-fill-faint @[300px]:px-2.5 @[300px]:py-0.5'
            )}
          >
            {(!isCommand || belowSays !== null) && <StateMark state={belowSays === null ? state : 'waiting'} size={12} />}
            <span className={'hidden truncate @[300px]:inline'}>{says}</span>
          </span>
        )}
        <span className="ml-auto flex shrink-0 items-center gap-2.5 text-meta text-fg-muted tabular-nums">
          {open ? 'Open' : age}
          <CaretIcon width={11} height={11} />
        </span>
      </button>
      {request !== null && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 pr-2 pl-3 @[220px]:pl-[38px]">
          <span className={cn('min-w-0 flex-[1_1_140px] break-words', request.isCommand ? 'font-mono text-code' : 'text-secondary')}>{request.text}</span>
          {request.answers.length > 0 && (
            <span className="ml-auto flex shrink-0 items-center gap-1">
              {request.answers.includes('allowOnce') && (
                <Button size="sm" kind={main ? 'main' : 'plain'} disabled={request.answered} aria-label={`Allow once: ${name}`} onClick={() => onAnswer(id, 'allowOnce')}>
                  Allow once
                </Button>
              )}
              {request.answers.includes('deny') && (
                <Button size="sm" kind="quiet" className="px-2.5 font-medium text-fg" disabled={request.answered} aria-label={`Deny: ${name}`} onClick={() => onAnswer(id, 'deny')}>
                  Deny
                </Button>
              )}
            </span>
          )}
          {request.problem !== null && (
            <p role="alert" className="w-full text-secondary text-danger">
              {request.problem}
            </p>
          )}
        </div>
      )}
    </li>
  )
}

/** One of several under another: an open child, named in the heading. */
function BranchDownIcon(): JSX.Element {
  return (
    <svg viewBox="0 0 16 16" width={14} height={14} fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" aria-hidden className="shrink-0">
      <path d="M4 3v5.5a1.5 1.5 0 0 0 1.5 1.5H12M9.5 7.5 12 10l-2.5 2.5" />
    </svg>
  )
}
