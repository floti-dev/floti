import { useCallback, useRef, useState, type JSX } from 'react'
import { cn } from '../../lib/cn'
import { CloseIcon, ExternalIcon, UnmaximizeIcon } from '../icons'
import { Menu, type MenuEntry } from '../Menu'
import { NeedsYou } from '../NeedsYou'
import { StateMark } from '../StateMark'
import { DropTarget } from './DropTarget'
import type { PanelHeaderProps } from './PanelHeader'
import { PanelIconView } from './PanelIconView'
import { panelName, stateWord } from './panelState'
import { RenameField } from './RenameField'
import type { PanelSubject } from './types'
import { useFitting } from './useFitting'
import { usePanelDrag, type ScreenPoint } from './usePanelDrag'

/** A minimized panel: one with tabs is named by the one in front. */
export interface StripPanel extends Pick<PanelHeaderProps, 'menu' | 'onRename'> {
  id: string
  subject: PanelSubject
}

export interface PanelStripProps {
  /** The latest minimized last. Nothing is drawn for none. */
  panels: readonly StripPanel[]
  /** Puts it back where it was, with the keyboard in it. */
  onRestore: (id: string) => void
  /** Gives it a window of its own, where it was let go if it was dragged out. */
  onFloat: (id: string, at?: ScreenPoint) => void
  onClose: (id: string) => void
  /** Hears of one being dragged, and not any more (null). */
  onDragging: (id: string | null) => void
  /** A panel that can be minimized is being dragged: what a drop here does. */
  onDrop?: (() => void) | undefined
}

/** Pixels between two of them. */
const GAP = 2

/** Which of the panels have room, by where they are: as many as fit from the first, and whatever `stays`. */
export function stripThatFits(widths: readonly number[], stays: (at: number) => boolean, room: number, more: number): number[] {
  const all = widths.map((_, at) => at)
  const width = (shown: readonly number[]): number => shown.reduce((sum, at) => sum + widths[at]! + GAP, 0)
  if (width(all) - GAP <= room) return all
  for (let count = all.length - 1; count > 0; count -= 1) {
    const shown = all.filter((at) => at < count || stays(at))
    if (shown.length < all.length && width(shown) + more <= room) return shown
  }
  return all.filter(stays)
}

const RESTORE = 'strip:restore'
const FLOAT = 'strip:float'
const RENAME = 'strip:rename'
const CLOSE = 'strip:close'

const menuOf = ({ menu, onRename }: StripPanel): MenuEntry[] => {
  const own: MenuEntry[] = [...(onRename === undefined ? [] : [{ kind: 'item', id: RENAME, label: 'Rename' } as const]), ...(menu?.entries ?? [])]
  return [
    { kind: 'item', id: RESTORE, label: 'Restore', icon: <UnmaximizeIcon width={14} height={14} /> },
    { kind: 'item', id: FLOAT, label: 'Float', icon: <ExternalIcon width={14} height={14} /> },
    ...(own.length > 0 ? [{ kind: 'separator', id: 'strip:own' } as const, ...own] : []),
    { kind: 'separator', id: 'strip:end' },
    { kind: 'item', id: CLOSE, label: 'Close panel', icon: <CloseIcon width={14} height={14} /> }
  ]
}

/** The minimized panels, in one row under the others. */
export function PanelStrip({ panels, onRestore, onFloat, onClose, onDragging, onDrop }: PanelStripProps): JSX.Element | null {
  const row = useRef<HTMLDivElement>(null)
  const measure = useRef<HTMLDivElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const [more, setMore] = useState<DOMRect | null>(null)
  const [menu, setMenu] = useState<{ id: string; x: number; y: number } | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const waiting = panels.map(({ subject }) => (subject.state === 'waiting' ? '1' : '0')).join('')
  const said = panels.map(({ subject }) => `${panelName(subject)}${subject.icon.kind}`).join('\n')
  const shown = useFitting(
    row,
    measure,
    said,
    useCallback((widths, room, width) => stripThatFits(widths, (at) => waiting[at] === '1', room, width), [waiting])
  )
  if (panels.length === 0) return null

  const isShown = (at: number): boolean => shown === null || shown.includes(at)
  const hidden = panels.filter((_, at) => !isShown(at))
  const asked = panels.find(({ id }) => id === menu?.id)
  const choose = (panel: StripPanel, item: string): void => {
    if (item === RESTORE) onRestore(panel.id)
    else if (item === FLOAT) onFloat(panel.id)
    else if (item === RENAME) setRenaming(panel.id)
    else if (item === CLOSE) onClose(panel.id)
    else panel.menu?.onSelect(item)
  }
  return (
    <section aria-label="Minimized panels" data-panel-strip className="card relative flex h-8 shrink-0 items-center px-1 text-fg-muted">
      <div ref={row} className="flex min-w-0 flex-1 gap-0.5">
        {panels.map((panel, at) =>
          !isShown(at) ? null : panel.id === renaming && panel.onRename !== undefined ? (
            <span key={panel.id} className="w-56 shrink-0">
              <RenameField
                what="session"
                initial={panel.subject.name}
                onDone={(name) => {
                  setRenaming(null)
                  if (name !== undefined) panel.onRename?.(name)
                }}
              />
            </span>
          ) : (
            <StripItem
              key={panel.id}
              panel={panel}
              isAsked={menu?.id === panel.id}
              onRestore={() => onRestore(panel.id)}
              onMenu={(x, y) => setMenu({ id: panel.id, x, y })}
              onDragging={(dragging) => onDragging(dragging ? panel.id : null)}
              onFloat={(where) => onFloat(panel.id, where)}
            />
          )
        )}
        {hidden.length > 0 && (
          <button
            ref={moreRef}
            type="button"
            aria-haspopup="menu"
            aria-expanded={more !== null}
            onClick={(event) => {
              const rect = event.currentTarget.getBoundingClientRect()
              setMore((open) => (open === null ? rect : null))
            }}
            className={cn(ITEM, 'ml-auto shrink-0 hover:bg-fill hover:text-fg aria-expanded:bg-fill aria-expanded:text-fg')}
          >
            {hidden.length} more
          </button>
        )}
      </div>
      {/* What each would take, for how many there is room. */}
      <div aria-hidden className="pointer-events-none invisible absolute inset-0 overflow-hidden">
        <div ref={measure} className="flex w-max">
          {panels.map(({ id, subject }) => (
            <span key={id} className={cn(ITEM, 'shrink-0')}>
              <StripName subject={subject} />
            </span>
          ))}
          <span className={ITEM}>{panels.length} more</span>
        </div>
      </div>
      <DropTarget active={onDrop !== undefined} does="move" empty says="Minimize" onDrop={() => onDrop?.()} />
      {more !== null && hidden.length > 0 && (
        <Menu
          label="More minimized panels"
          at={{ below: more }}
          anchorRef={moreRef}
          entries={hidden.map(({ id, subject: { name, icon, state, isPublic } }) => ({
            kind: 'item',
            id,
            label: name,
            icon: <PanelIconView icon={icon} size={14} />,
            hintSans: true,
            ...(isPublic === true ? { hint: 'Public', hintTone: 'warn' } : state === undefined ? {} : { hint: stateWord(state) })
          }))}
          onSelect={onRestore}
          onDismiss={() => setMore(null)}
        />
      )}
      {menu !== null && asked !== undefined && (
        <Menu label={asked.subject.name} at={menu} entries={menuOf(asked)} onSelect={(item) => choose(asked, item)} onDismiss={() => setMenu(null)} />
      )}
    </section>
  )
}

const ITEM = 'flex h-6 max-w-[240px] items-center gap-[7px] rounded-small px-[9px] text-body font-medium whitespace-nowrap transition-colors'

const StripName = ({ subject: { name, icon, state, isPublic } }: { subject: PanelSubject }): JSX.Element => (
  <>
    <span className="shrink-0">
      <PanelIconView icon={icon} size={14} />
    </span>
    <span className="min-w-0 truncate">{name}</span>
    {isPublic === true && <span className="shrink-0 text-secondary font-normal text-warn">Public</span>}
    {state === 'waiting' ? (
      <span className="shrink-0 text-secondary">
        <NeedsYou />
      </span>
    ) : (
      state !== undefined && <StateMark state={state} />
    )}
  </>
)

interface StripItemProps {
  panel: StripPanel
  /** Its menu is open. */
  isAsked: boolean
  onRestore: () => void
  onMenu: (x: number, y: number) => void
  onDragging: (dragging: boolean) => void
  onFloat: (at: ScreenPoint) => void
}

function StripItem({ panel: { id, subject }, isAsked, onRestore, onMenu, onDragging, onFloat }: StripItemProps): JSX.Element {
  const { drag, ghost, isDragged } = usePanelDrag(subject, id, onDragging, onFloat)
  const about = [subject.owner, ...(subject.details ?? subject.facts)].filter((part) => part !== null && part !== '' && part !== subject.name)
  return (
    <>
      <button
        type="button"
        data-strip-panel={id}
        aria-label={panelName(subject)}
        title={about.length === 0 ? subject.name : `${subject.name}\n${about.join(', ')}`}
        onClick={onRestore}
        onContextMenu={(event) => {
          event.preventDefault()
          onMenu(event.clientX, event.clientY)
        }}
        {...drag}
        className={cn(ITEM, 'min-w-0 hover:bg-fill hover:text-fg', subject.state === 'waiting' && 'text-fg', isAsked && 'bg-fill text-fg', isDragged && 'opacity-50')}
      >
        <StripName subject={subject} />
      </button>
      {ghost}
    </>
  )
}
