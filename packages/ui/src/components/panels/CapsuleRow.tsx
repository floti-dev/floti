import type { JSX, MouseEvent } from 'react'
import { cn } from '../../lib/cn'
import { commandTone } from '../../lib/sessionstate'
import { Button } from '../Button'
import { BackendIcon, CaretIcon, CommandChildIcon } from '../icons'
import { rowFill } from '../ListRow'
import { NeedsYou } from '../NeedsYou'
import { StateMark } from '../StateMark'
import { needsYou } from './capsuleGroups'
import { spokenState, stateWord } from './panelState'
import { PanelIconView } from './PanelIconView'
import type { Capsule, CapsuleAnswer, PanelIcon } from './types'

/** One line of what a session started, in its capsules and in its chat's side. */
export const ROW = 'flex min-h-[calc(var(--floti-line)+4px)] w-full min-w-0 items-center gap-2.5 rounded-sheet px-3 text-left transition-colors'

interface QuietRowProps {
  name: string
  icon: PanelIcon
  /** What it is, or where it is from. */
  what: string
  /** The same for its accessible name. */
  said: readonly string[]
  /** Said on hover, where that is not `what`. */
  tip?: string | undefined
  isPublic?: boolean | undefined
  /** Whose it is, where that is another session's. */
  from?: string | undefined
  /** It has a panel on show. */
  open?: boolean | undefined
  onOpen: () => void
  /** It has a menu, by a right-click or the keyboard's menu key. */
  onMenu?: ((event: MouseEvent) => void) | undefined
}

/** One with no state: a web page or a panel. */
export function QuietRow({ name, icon, what, said, tip = what, isPublic = false, from, open = false, onOpen, onMenu }: QuietRowProps): JSX.Element {
  return (
    <button type="button" aria-label={[name, ...said, open && 'open'].filter(Boolean).join(', ')} title={tip} data-opens-panel="" onClick={onOpen} onContextMenu={onMenu} className={cn(ROW, rowFill())}>
      <span className="grid size-4 shrink-0 place-items-center text-fg-muted">
        <PanelIconView icon={icon} />
      </span>
      <span className="min-w-0 truncate text-control @[300px]:max-w-[60%]">{name}</span>
      {what !== '' && what !== name && <span className="hidden min-w-0 truncate text-secondary text-fg-muted @[300px]:inline">{what}</span>}
      {isPublic && <span className="shrink-0 text-secondary text-warn">Public</span>}
      <span className={cn('ml-auto flex shrink-0 items-center gap-2.5 text-meta text-fg-muted', from !== undefined && 'max-w-1/3')}>
        {from !== undefined && <span className="min-w-0 truncate">{from}</span>}
        {open && 'Open'}
        <CaretIcon width={11} height={11} />
      </span>
    </button>
  )
}

interface CapsuleRowProps {
  capsule: Capsule
  /** Its answer is the main button. */
  main: boolean
  onOpen: (id: number) => void
  onAnswer: (id: number, answer: CapsuleAnswer) => void
}

export function CapsuleRow({ capsule, main, onOpen, onAnswer }: CapsuleRowProps): JSX.Element {
  const { id, name, backend, state, below, doing, age, request, open } = capsule
  const isCommand = backend === null
  const spoken = spokenState(state)
  const belowSays = below === 'waiting' && state !== 'waiting' ? 'One it started needs you' : null
  const says = spoken ?? doing ?? (state === null ? null : stateWord(state))
  const label = [name, stateWord(state), belowSays, doing, open && 'open', age].filter(Boolean).join(', ')
  return (
    <li data-capsule={id} className={cn(request !== null && 'rounded-sheet bg-fill-faint pb-1.5')}>
      <button type="button" aria-label={label} title={belowSays ?? doing ?? undefined} onClick={() => onOpen(id)} className={cn(ROW, rowFill())}>
        <span className={cn('grid size-4 shrink-0 place-items-center', isCommand && commandTone(state === 'lost' ? null : state))}>
          {isCommand ? <CommandChildIcon width={14} height={14} /> : <BackendIcon backend={backend} width={16} height={16} />}
        </span>
        <span className={cn('min-w-0 truncate text-control @[300px]:max-w-[60%]', isCommand && 'font-mono')}>{name}</span>
        {needsYou(capsule) ? (
          <span className="flex min-w-0 shrink-0 text-secondary @[300px]:shrink">
            <NeedsYou wordClass="hidden @[300px]:inline" />
          </span>
        ) : (
          says !== null && (
            <span
              className={cn(
                // Where there is no room for words, the mark says it, and a command's glyph does.
                'min-w-0 items-center gap-1.5 text-secondary',
                isCommand ? 'hidden @[300px]:flex' : 'flex shrink-0',
                // What it does gives way to the name; a word for its state is whole.
                doing !== null && spoken === null && '@[300px]:shrink',
                spoken !== null ? 'font-medium' : 'text-fg-muted @[300px]:rounded-sheet @[300px]:bg-fill-faint @[300px]:px-2.5 @[300px]:py-0.5'
              )}
            >
              {!isCommand && <StateMark state={state} size={12} />}
              <span className={'hidden truncate @[300px]:inline'}>{says}</span>
            </span>
          )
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

interface FinishedRowProps {
  count: number
  open: boolean
  onPress: () => void
}

/** Those that are done, in one row that opens. */
export function FinishedRow({ count, open, onPress }: FinishedRowProps): JSX.Element {
  return (
    <button type="button" aria-expanded={open} onClick={onPress} className={cn(ROW, rowFill(), 'text-secondary text-fg-muted')}>
      <StateMark state="ended" size={13} className="mx-px" />
      <span className="flex-1">{count} finished</span>
      <CaretIcon width={11} height={11} className={cn('shrink-0', open && 'rotate-90')} />
    </button>
  )
}
