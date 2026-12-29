import { useState, type CSSProperties, type JSX, type MouseEvent } from 'react'
import { cn } from '../../lib/cn'
import { SESSION_STATE_LABEL, commandTone } from '../../lib/sessionstate'
import { AgentTag } from '../AgentTag'
import { Button } from '../Button'
import { Facts } from '../Facts'
import { IconButton } from '../IconButton'
import { agentCliName, BackendIcon, ChildIcon, CloseIcon, CommandChildIcon, HistoryIcon, TerminalIcon } from '../icons'
import { LimitNotice } from '../LimitNotice'
import { rowClass } from '../ListRow'
import type { MenuEntry } from '../Menu'
import { NeedsYou } from '../NeedsYou'
import { usePanelDrag, type CapsuleAnswer, type PanelDragProps, type PanelSubject } from '../panels'
import { DropTarget } from '../panels/DropTarget'
import { PanelIconView } from '../panels/PanelIconView'
import { RenameField } from '../panels/RenameField'
import { SectionLabel } from '../SectionLabel'
import { StateMark } from '../StateMark'
import { BesideSign, useBesideCard } from './BesideCard'
import type { SidebarAsk, SidebarSession } from './types'

/** What a right-click on a row offers, and does. */
export interface RowMenus {
  /** `RENAME_ROW` turns the row's name into a field. */
  entriesOf: (host: string, id: string, group?: string) => MenuEntry[]
  onSelect: (host: string, id: string, item: string, group?: string) => void
  /** Names a session, or with null has it go by its own name again. */
  onRename: (host: string, id: string, name: string | null) => void
}

/** The menu's row that renames in place. */
export const RENAME_ROW = 'rename'

/** Opens a menu at the pointer. */
export type OpenRowMenu = (event: MouseEvent, menu: { label: string; entries: readonly MenuEntry[]; onSelect: (item: string) => void }) => void

/** What the rows of sessions do, under a group or in none. `group` is the one a row stands under. */
export interface SessionActs {
  onOpen: (host: string, id: string, group?: string) => void
  /** Goes to session `id` of `host` with `panel`, which is open beside it, in front. */
  onOpenBeside: (host: string, id: string, panel: string) => void
  /** Answers what session `id` of `host` asks. */
  onAnswer: (host: string, id: string, answer: CapsuleAnswer) => void
  /** Closes a session that has ended. */
  onClose: (host: string, id: string) => void
  menus: RowMenus
  /** A session is being dragged, to be put beside a panel or in a group, or null once the drag is over. */
  onDragging: (session: DraggedSession | null) => void
  noticeActions: {
    onAllowMore: (key: string) => void
    onSettings: () => void
    onDismiss: (key: string) => void
  }
}

export interface DraggedSession {
  host: string
  id: string
  /** The group its row stands under. */
  group?: string | undefined
}

export interface SessionListProps extends SessionActs {
  /** In the order they are listed: `needsUserFirst`. */
  sessions: readonly SidebarSession[]
  openMenu: OpenRowMenu
  onHistory: () => void
  /** Takes the session that is dragged out of its group, or null while none that is in one is dragged. */
  onTakeOut: (() => void) | null
}

/** The sessions of the sidebar that are in no group, each on one line, with what it asks under it. */
export function SessionList({ sessions, onHistory, onTakeOut, ...acts }: SessionListProps): JSX.Element {
  return (
    <section aria-label="Sessions" data-sidebar-sessions className="relative">
      <SectionLabel
        count={sessions.length}
        trailing={
          <IconButton size="xs" label="History" onClick={onHistory}>
            <HistoryIcon width={14} height={14} />
          </IconButton>
        }
      >
        Sessions
      </SectionLabel>
      <ul className="m-0 flex list-none flex-col p-0">
        {sessions.map((session) => (
          <SessionItem key={`${session.host} ${session.id}`} session={session} {...acts} />
        ))}
      </ul>
      <DropTarget active={onTakeOut !== null} does="move" empty says="Take out of group" onDrop={() => onTakeOut?.()} />
    </section>
  )
}

export interface SessionItemProps extends SessionActs {
  session: SidebarSession
  /** The group it stands under, further in than one of none. */
  group?: string | undefined
  openMenu: OpenRowMenu
}

/** A session's row, with what it asks under it. */
export function SessionItem({ session, group, onOpen, onOpenBeside, onAnswer, onClose, menus, openMenu, onDragging, noticeActions }: SessionItemProps): JSX.Element {
  const [isRenaming, setIsRenaming] = useState(false)
  const { host, id, name } = session
  const indent = group === undefined ? 0 : IN_GROUP
  const row = { session, indent, onOpen: () => onOpen(host, id, group), onOpenBeside }
  return (
    <li>
      <div
        className="group/row relative"
        onContextMenu={(event) =>
          openMenu(event, {
            label: name,
            entries: menus.entriesOf(host, id, group),
            onSelect: (item) => (item === RENAME_ROW ? setIsRenaming(true) : menus.onSelect(host, id, item, group))
          })
        }
      >
        {isRenaming ? (
          <div className={rowClass('line', session.shown === 'focused')} style={inset(indent)}>
            <Marks session={session} />
            <RenameField
              what="session"
              initial={name}
              onDone={(next) => {
                setIsRenaming(false)
                if (next !== undefined) menus.onRename(host, id, next)
              }}
            />
          </div>
        ) : session.drag === null ? (
          <Row {...row} />
        ) : (
          <DraggedRow {...row} subject={session.drag} onDragging={(isDragged) => onDragging(isDragged ? { host, id, group } : null)} />
        )}
        {session.ended && (
          <span
            className={cn(
              'absolute inset-y-0 flex items-center opacity-0 transition-opacity group-hover/row:opacity-100 focus-within:opacity-100',
              // Beside the sign, which stays.
              session.beside === undefined || session.beside.length === 0 ? 'right-1' : 'right-10'
            )}
          >
            <IconButton size="xs" label={`Close ${name}`} title="Close" onClick={() => onClose(host, id)}>
              <CloseIcon width={12} height={12} />
            </IconButton>
          </span>
        )}
      </div>
      {session.asks.map((ask) => (
        <Ask
          key={ask.id}
          ask={ask}
          of={name}
          indent={INDENT + indent}
          onOpen={(asking) => onOpen(host, asking)}
          onAnswer={(asking, answer) => onAnswer(host, asking, answer)}
        />
      ))}
      {session.notice !== undefined && (
        <LimitNotice
          text={session.notice.text}
          detail={session.notice.detail}
          allowMore={session.notice.allowMore}
          indent={INDENT + indent}
          onAllowMore={() => noticeActions.onAllowMore(session.notice!.key)}
          onSettings={noticeActions.onSettings}
          onDismiss={() => noticeActions.onDismiss(session.notice!.key)}
        />
      )}
    </li>
  )
}

/** How much further in the rows of a group start. */
const IN_GROUP = 22
/** A row's own space at its left. */
const ROW_INSET = 8
const inset = (indent: number): CSSProperties | undefined => (indent === 0 ? undefined : { paddingLeft: ROW_INSET + indent })

/** Where a row's name starts, which what stands under it lines up with. */
const INDENT = 49

interface RowProps {
  session: SidebarSession
  indent: number
  onOpen: () => void
  onOpenBeside: SessionActs['onOpenBeside']
  drag?: PanelDragProps | undefined
}

/** A row that can be dragged beside a panel. */
function DraggedRow({ subject, onDragging, ...row }: Omit<RowProps, 'drag'> & { subject: PanelSubject; onDragging: (isDragged: boolean) => void }): JSX.Element {
  const { drag, ghost } = usePanelDrag(subject, row.session.id, onDragging)
  return (
    <>
      <Row {...row} drag={drag} />
      {ghost}
    </>
  )
}

/** The marks a row starts with: its state's, and its program's, whose name is under the pointer. */
function Marks({ session: { kind, icon, backend, state, asks, outside } }: { session: SidebarSession }): JSX.Element {
  return (
    <>
      <span aria-hidden className={cn('grid size-3 shrink-0 place-items-center', outside && 'opacity-70')}>
        {kind !== 'panel' && <StateMark state={asks.length > 0 ? 'waiting' : state} />}
      </span>
      <span
        aria-hidden
        title={kind === 'agent' ? (backend === null ? undefined : agentCliName(backend)) : kind === 'command' ? 'Command' : kind === 'terminal' ? 'Terminal' : undefined}
        className={cn('grid size-[13px] shrink-0 place-items-center', kind === 'agent' || kind === 'panel' ? 'text-fg-muted' : commandTone(state))}
      >
        {icon !== undefined ? (
          <PanelIconView icon={icon} size={13} />
        ) : kind === 'command' ? (
          <CommandChildIcon />
        ) : kind === 'terminal' ? (
          <TerminalIcon width={13} height={13} />
        ) : (
          <BackendIcon backend={backend} width={13} height={13} />
        )}
      </span>
    </>
  )
}

/**
 * A row, always one line. Where there is no room its place goes first, then
 * its name is cut, and once little of that is left the state's word goes:
 * each wraps to a line under the row's own, which is not drawn.
 */
function Row({ session, indent, onOpen, onOpenBeside, drag }: RowProps): JSX.Element {
  const { host, id, name, apart, project, computer, kind, backend, state, note, hint, role, parent, outside, away, shown, isPublic = false, beside = [] } = session
  const card = useBesideCard({ name, beside, onPick: (panel) => onOpenBeside(host, id, panel) })
  const needsYou = state === 'waiting' || session.asks.length > 0
  const place = [parent === undefined ? null : `from ${parent}`, project, computer, session.openedBy].filter((part) => part !== null && part !== undefined && part !== '')
  const spoken = needsYou ? 'needs you' : note !== '' ? note : kind === 'panel' ? null : state === null ? 'state unknown' : SESSION_STATE_LABEL[state]
  const label = [name, apart, spoken, role === undefined ? null : `started as ${role}`, isPublic ? 'has a public artifact' : null, beside.length > 0 ? `${String(beside.length)} open beside it` : null, ...place, backend === null ? null : agentCliName(backend)]
  return (
    <>
      <button
        type="button"
        {...drag}
        {...card.row}
        onPointerDown={() => {
          drag?.onPointerDown()
          card.row.onPointerDown?.()
        }}
        data-session-row={id}
        title={hint}
        aria-current={shown === 'focused' ? 'true' : undefined}
        aria-label={label.filter(Boolean).join(', ')}
        onClick={onOpen}
        style={inset(indent)}
        className={cn(rowClass('line', shown === 'focused'), shown === 'visible' && 'bg-fill-faint hover:bg-fill', away && 'opacity-50')}
      >
        <Marks session={session} />
        <span className={LINE}>
          <span className={cn(LINE, 'basis-14')}>
            <span className="flex h-line max-w-full min-w-0 items-center gap-2">
              <span className={cn('min-w-0 truncate', outside ? 'text-fg-muted' : 'text-fg')}>{name}</span>
              {role !== undefined && <AgentTag name={role} className="max-w-[72px] min-w-0 shrink" />}
            </span>
            {place.length > 0 && (
              <span className="flex h-line min-w-0 flex-1 basis-10 items-center">
                <Facts facts={place} title={hint} className="gap-x-2 text-meta text-fg-subtle" />
              </span>
            )}
          </span>
          {isPublic && <span className="flex h-line shrink-0 items-center text-meta text-warn">Public</span>}
          {!needsYou && note !== '' && (
            <span
              className={cn(
                'flex h-line shrink-0 items-center text-meta tabular-nums',
                // Close takes its place.
                session.ended && 'group-focus-within/row:invisible group-hover/row:invisible',
                state === 'failed' || state === 'error' ? 'text-danger' : 'text-fg-subtle'
              )}
            >
              {note}
            </span>
          )}
        </span>
        {needsYou && (
          <span className={cn('shrink-0 text-meta', session.ended && 'group-focus-within/row:invisible group-hover/row:invisible')}>
            <NeedsYou mark={false} />
          </span>
        )}
        {beside.length > 0 && <BesideSign count={beside.length} {...card.sign} />}
      </button>
      {card.card}
    </>
  )
}

/** Parts on one line, of which the last ones go where they have no room. */
const LINE = 'flex h-line min-w-0 flex-1 flex-wrap content-start gap-x-2 overflow-hidden'

interface AskProps {
  ask: SidebarAsk
  /** The name of the row's session. */
  of: string
  /** Where its text starts, under the row's name. */
  indent: number
  onOpen: (id: string) => void
  onAnswer: (id: string, answer: CapsuleAnswer) => void
}

function Ask({ ask, of, indent, onOpen, onAnswer }: AskProps): JSX.Element | null {
  const { id, child, request } = ask
  if (child === null && request === null) return null
  const name = child ?? of
  return (
    <div data-ask={id} style={{ paddingLeft: indent }} className="flex min-w-0 flex-col items-start gap-1 pr-2 pb-2">
      {child !== null && (
        <button
          type="button"
          onClick={() => onOpen(id)}
          className="-ml-1 flex max-w-full items-center gap-1.5 rounded-small px-1 text-secondary text-fg-muted transition-colors hover:bg-fill-faint hover:text-fg"
        >
          <ChildIcon width={13} height={13} className="shrink-0" />
          <span className="truncate">{child}</span>
        </button>
      )}
      {request !== null && (
        <>
          <span className={cn('line-clamp-3 w-full break-words', request.isCommand ? 'font-mono text-code' : 'text-secondary')} title={request.text}>
            {request.text}
          </span>
          {request.answers.length > 0 && (
            <span className="flex items-center gap-1">
              {request.answers.includes('allowOnce') && (
                <Button size="sm" kind="plain" disabled={request.answered} aria-label={`Allow once: ${name}`} onClick={() => onAnswer(id, 'allowOnce')}>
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
            <p role="alert" className="text-secondary text-danger">
              {request.problem}
            </p>
          )}
        </>
      )}
    </div>
  )
}
