import { useCallback, useEffect, useRef, useState, type FocusEvent, type JSX, type KeyboardEvent, type PointerEvent, type RefObject } from 'react'
import { createPortal } from 'react-dom'
import { cn } from '../../lib/cn'
import { isNode, useOwnWindow } from '../../lib/ownWindow'
import { usePopup } from '../../lib/popup'
import { BesideIcon } from '../icons'
import { MENU_FRAME, MenuList } from '../Menu'
import { PanelIconView } from '../panels/PanelIconView'
import { TOOLTIP_DELAY_MS } from '../Tooltip'
import type { BesidePanel } from './types'

/** How long the card stays once the pointer has left the sign, so that it can be reached. */
export const CARD_STAYS_MS = 250
/** From a row's right end to the card, which stands past the sidebar's edge. */
const CARD_GAP = 14

interface SignHandlers {
  onPointerEnter: (event: PointerEvent<HTMLElement>) => void
  onPointerLeave: () => void
}

/** How many things are open beside a session. No control of its own: a press on it is one on its row. */
export function BesideSign({ count, ...handlers }: { count: number } & SignHandlers): JSX.Element {
  return (
    <span
      {...handlers}
      data-beside={count}
      // The row's own words under the pointer would stand over the card.
      title=""
      className="flex h-line shrink-0 items-center gap-[3px] text-meta text-fg-subtle tabular-nums transition-colors hover:text-fg"
    >
      <BesideIcon width={14} height={14} />
      {count}
    </span>
  )
}

interface RowHandlers {
  onPointerDown: () => void
  onFocus: (event: FocusEvent<HTMLElement>) => void
  onBlur: (event: FocusEvent<HTMLElement>) => void
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void
  'aria-haspopup': 'menu'
  'aria-expanded': boolean
}

/** Where the card is open, for which row, and whether the keyboard is in it. */
interface OpenCard {
  row: HTMLElement
  at: { x: number; y: number }
  hasKeys: boolean
}

export interface BesideCardOptions {
  /** The session's name. */
  name: string
  beside: readonly BesidePanel[]
  onPick: (panel: string) => void
}

/**
 * The card "Beside <name>" of a session's row (DESIGN.md 5, "Sidebar"). It
 * comes once the pointer has rested on the sign, or the keyboard on the row,
 * and the right arrow goes into it. `row` is for the row's button, `sign` for
 * the sign in it. A row with nothing beside it has no card.
 */
export function useBesideCard({ name, beside, onPick }: BesideCardOptions): {
  row: Partial<RowHandlers>
  sign: SignHandlers
  card: JSX.Element | null
} {
  const [open, setOpen] = useState<OpenCard | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  /** The row has the keyboard back from its card, and has not left it since. */
  const isBack = useRef(false)
  const card = useRef<HTMLDivElement>(null)
  useEffect(() => () => clearTimeout(timer.current), [])

  const close = useCallback(() => {
    clearTimeout(timer.current)
    setOpen(null)
  }, [])
  const show = (row: HTMLElement, hasKeys: boolean): void => {
    clearTimeout(timer.current)
    const { right, top } = row.getBoundingClientRect()
    setOpen((now) => ({ row, at: now?.at ?? { x: right + CARD_GAP, y: top }, hasKeys }))
  }
  const showSoon = (row: HTMLElement): void => {
    clearTimeout(timer.current)
    if (open === null) timer.current = setTimeout(() => show(row, false), TOOLTIP_DELAY_MS)
  }
  const closeSoon = (): void => {
    clearTimeout(timer.current)
    if (open?.hasKeys !== true) timer.current = setTimeout(close, CARD_STAYS_MS)
  }
  const backToRow = (): void => {
    isBack.current = true
    open?.row.focus({ preventScroll: true })
    close()
  }

  const sign: SignHandlers = {
    onPointerEnter: ({ currentTarget }) => showSoon(currentTarget.closest('button') ?? currentTarget),
    onPointerLeave: closeSoon
  }
  if (beside.length === 0) return { row: {}, sign, card: null }

  const row: RowHandlers = {
    onPointerDown: close,
    onFocus: ({ currentTarget }) => {
      if (!isBack.current && currentTarget.matches(':focus-visible')) showSoon(currentTarget)
    },
    onBlur: ({ relatedTarget }) => {
      if (isNode(relatedTarget) && card.current?.contains(relatedTarget)) return
      isBack.current = false
      close()
    },
    onKeyDown: (event) => {
      if (event.key === 'ArrowRight') {
        event.preventDefault()
        show(event.currentTarget, true)
      } else if (event.key === 'Escape' && open !== null) {
        event.preventDefault()
        event.stopPropagation()
        close()
      }
    },
    'aria-haspopup': 'menu',
    'aria-expanded': open !== null
  }
  return {
    row,
    sign,
    card:
      open === null ? null : (
        <BesideCard
          cardRef={card}
          name={name}
          beside={beside}
          at={open.at}
          hasKeys={open.hasKeys}
          onPick={onPick}
          onStay={() => clearTimeout(timer.current)}
          onLeave={closeSoon}
          onBack={backToRow}
          onClose={close}
        />
      )
  }
}

interface BesideCardProps extends BesideCardOptions {
  cardRef: RefObject<HTMLDivElement | null>
  at: OpenCard['at']
  hasKeys: boolean
  /** The pointer is on it. */
  onStay: () => void
  onLeave: () => void
  /** The keyboard goes back to the row, and the card closes. */
  onBack: () => void
  onClose: () => void
}

function BesideCard({ cardRef, name, beside, at, hasKeys, onPick, onStay, onLeave, onBack, onClose }: BesideCardProps): JSX.Element {
  const view = useOwnWindow()
  const place = usePopup({ ref: cardRef, at, onDismiss: onClose })
  const title = `Beside ${name}`
  return createPortal(
    <div
      ref={cardRef}
      style={{ left: place?.left ?? 0, top: place?.top ?? 0 }}
      className={cn('fixed z-50 flex max-h-[min(420px,calc(100vh-16px))] max-w-[300px] min-w-[196px] flex-col', MENU_FRAME, place === null && 'invisible')}
      onPointerEnter={onStay}
      onPointerLeave={onLeave}
      onKeyDown={(event) => {
        if (event.key !== 'ArrowLeft') return
        event.preventDefault()
        onBack()
      }}
    >
      <p className="m-0 shrink-0 truncate px-2.5 py-1 text-heading">{title}</p>
      <MenuList
        // Drawn anew for the keyboard, which starts on its first row.
        key={String(hasKeys)}
        label={title}
        entries={beside.map(({ id, name: label, icon }) => ({ kind: 'item', id, label, icon: <PanelIconView icon={icon} /> }))}
        role="menu"
        stayOpen={false}
        focus={hasKeys && place !== null}
        lit={hasKeys}
        onSelect={onPick}
        onDismiss={(why) => (why === 'pick' ? onClose() : onBack())}
        className="min-h-0 overflow-y-auto outline-none"
      />
    </div>,
    view.document.body
  )
}
