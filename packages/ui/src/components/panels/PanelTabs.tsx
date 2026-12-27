import { useLayoutEffect, useRef, useState, type JSX, type KeyboardEvent, type RefObject } from 'react'
import { cn } from '../../lib/cn'
import { windowOf } from '../../lib/ownWindow'
import { CaretIcon, CloseIcon } from '../icons'
import { Menu, type MenuEntry } from '../Menu'
import { PanelIconView } from './PanelIconView'
import type { PanelSubject } from './types'
import { usePanelDrag, type ScreenPoint } from './usePanelDrag'

/** One of the things a panel holds. */
export interface PanelTab {
  id: string
  subject: PanelSubject
  /** The next thing opened takes its place. */
  replacedNext: boolean
}

/** The things a panel holds, in their order, and what is done with one. */
export interface PanelTabRow {
  tabs: readonly PanelTab[]
  /** The one in front. */
  front: string
  /** With the keyboard in it, unless that `stays` among the tabs. */
  onShow: (id: string, stays: boolean) => void
  onClose: (id: string) => void
}

export interface PanelTabsProps extends PanelTabRow {
  /** Hears of a tab being dragged, and not any more (null). Absent, none can be. */
  onDragging?: ((id: string | null) => void) | undefined
  /** A tab was let go outside the window. */
  onFloat?: ((id: string, at: ScreenPoint) => void) | undefined
}

/** Pixels between two tabs. */
const GAP = 3

/**
 * Which of the tabs have room, by where they are in the row: as many as fit
 * from the first, beside `more` when that is not all of them, and the one in
 * `front` whatever its width.
 */
export function tabsThatFit(widths: readonly number[], front: number, room: number, more: number): number[] {
  const all = widths.map((_, at) => at)
  const width = (tabs: readonly number[]): number => tabs.reduce((sum, at) => sum + widths[at]! + GAP, -GAP)
  if (width(all) <= room) return all
  for (let count = all.length - 1; count > 0; count -= 1) {
    const first = all.slice(0, count)
    const shown = first.includes(front) ? first : [...first.slice(0, -1), front]
    if (width(shown) + GAP + more <= room) return shown
  }
  return [front]
}

/** The tabs of a panel, under its name. One by itself has no row. */
export function PanelTabs({ tabs, front, onShow, onClose, onDragging, onFloat }: PanelTabsProps): JSX.Element | null {
  const row = useRef<HTMLDivElement>(null)
  const measure = useRef<HTMLDivElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const [menu, setMenu] = useState<DOMRect | null>(null)
  const at = Math.max(0, tabs.findIndex(({ id }) => id === front))
  const said = tabs.map(({ subject }) => subject.name).join('\n')
  const shown = useFitting(row, measure, at, said)
  if (tabs.length < 2) return null

  const isFront = (index: number): boolean => index === at
  const inRow = tabs.flatMap((tab, index) => (shown === null || shown.includes(index) ? [{ tab, index }] : []))
  const hidden = tabs.length - inRow.length
  /** The arrows go round the tabs, those in the menu too: each comes in front as it is reached. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>): void => {
    if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    if (step !== 0) {
      const { id } = tabs[(at + step + tabs.length) % tabs.length]!
      const view = windowOf(event.currentTarget)
      onShow(id, true)
      // Its panel is drawn anew with it in front.
      view.requestAnimationFrame(() => view.document.querySelector<HTMLElement>(`[data-panel-tab="${CSS.escape(id)}"]`)?.focus())
    } else if (event.key === 'Delete') onClose(front)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  const entries: MenuEntry[] = [
    { kind: 'heading', id: 'count', label: `${String(tabs.length)} tabs` },
    ...tabs.map(({ id, subject, replacedNext }, index): MenuEntry => ({
      kind: 'item',
      id,
      label: subject.name,
      icon: <PanelIconView icon={subject.icon} size={14} />,
      hint: replacedNext ? 'Replaced next' : 'Kept',
      hintTone: replacedNext ? 'accent' : undefined,
      hintSans: true,
      checked: isFront(index)
    }))
  ]

  return (
    <div className="relative flex h-[37px] min-w-0 px-2.5">
      <div ref={row} className="flex min-w-0 flex-1 gap-[3px]">
        <div role="tablist" aria-label="Tabs" onKeyDown={onKeyDown} className="flex min-w-0 gap-[3px]">
          {inRow.map(({ tab, index }) => (
            <Tab
              key={tab.id}
              tab={tab}
              isFront={isFront(index)}
              onShow={() => onShow(tab.id, false)}
              onClose={() => onClose(tab.id)}
              onDragging={onDragging && ((dragging) => onDragging(dragging ? tab.id : null))}
              onFloat={onFloat && ((where) => onFloat(tab.id, where))}
            />
          ))}
        </div>
        {hidden > 0 && (
          <button
            ref={moreRef}
            type="button"
            aria-label={`${String(hidden)} more tabs`}
            aria-haspopup="menu"
            aria-expanded={menu !== null}
            onClick={(event) => {
              const rect = event.currentTarget.getBoundingClientRect()
              setMenu((open) => (open === null ? rect : null))
            }}
            className={cn(MORE, 'hover:bg-fill hover:text-fg aria-expanded:bg-fill aria-expanded:text-fg')}
          >
            +{hidden}
            <CaretIcon width={10} height={10} className="rotate-90" />
          </button>
        )}
      </div>
      {/* What each would take, for how many there is room. */}
      <div aria-hidden className="pointer-events-none invisible absolute inset-0 overflow-hidden">
        <div ref={measure} className="flex w-max">
          {tabs.map((tab) => (
            <span key={tab.id} className={cn(TAB, 'shrink-0')}>
              <TabName tab={tab} />
            </span>
          ))}
          <span className={MORE}>
            +{tabs.length}
            <CaretIcon width={10} height={10} />
          </span>
        </div>
      </div>
      {menu !== null && (
        <Menu label="Tabs" role="listbox" at={{ below: menu }} anchorRef={moreRef} entries={entries} onSelect={(id) => onShow(id, false)} onDismiss={() => setMenu(null)} />
      )}
    </div>
  )
}

const TAB = 'relative flex h-[30px] max-w-[200px] items-center gap-1.5 rounded-raised px-2.5 text-body font-medium'
const MORE = 'flex h-[30px] shrink-0 items-center gap-1.5 rounded-raised px-2.5 text-body font-medium transition-colors'

const TabName = ({ tab: { subject, replacedNext } }: { tab: PanelTab }): JSX.Element => (
  <>
    <span className="shrink-0">
      <PanelIconView icon={subject.icon} size={14} />
    </span>
    <span className={cn('min-w-0 truncate', replacedNext && 'pr-0.5 italic')}>{subject.name}</span>
  </>
)

interface TabProps {
  tab: PanelTab
  isFront: boolean
  onShow: () => void
  onClose: () => void
  onDragging: ((dragging: boolean) => void) | undefined
  onFloat: ((at: ScreenPoint) => void) | undefined
}

function Tab({ tab, isFront, onShow, onClose, onDragging, onFloat }: TabProps): JSX.Element {
  const { subject, replacedNext } = tab
  const { drag, ghost, isDragged } = usePanelDrag(subject, tab.id, onDragging ?? (() => undefined), onFloat)
  return (
    <div
      className={cn('group/tab relative flex min-w-0', !isFront && 'shrink-0', isDragged && 'opacity-50')}
      // A middle press scrolls what is under it, unless it is taken here.
      onMouseDown={(event) => event.button === 1 && event.preventDefault()}
      onAuxClick={(event) => {
        if (event.button === 1) onClose()
      }}
    >
      <button
        type="button"
        role="tab"
        data-panel-tab={tab.id}
        aria-selected={isFront}
        aria-keyshortcuts="Delete"
        tabIndex={isFront ? 0 : -1}
        title={replacedNext ? `${subject.name}\nReplaced next` : subject.name}
        onClick={onShow}
        {...(onDragging === undefined ? {} : drag)}
        className={cn(
          TAB,
          'min-w-0 transition-colors [&>span:last-child]:group-hover/tab:[mask-image:linear-gradient(to_left,transparent_16px,black_30px)]',
          isFront ? 'bg-chosen text-fg' : 'text-fg-muted group-hover/tab:bg-fill group-hover/tab:text-fg'
        )}
      >
        <TabName tab={tab} />
      </button>
      <button
        type="button"
        aria-label={`Close ${subject.name}`}
        tabIndex={-1}
        onClick={onClose}
        className="absolute top-1.5 right-1.5 grid size-[18px] place-items-center rounded-small text-fg opacity-0 transition-opacity group-hover/tab:opacity-100 hover:bg-fill focus-visible:opacity-100"
      >
        <CloseIcon width={11} height={11} />
      </button>
      {ghost}
    </div>
  )
}

/** The tabs there is room for, measured as the row and what is in it change. Null before the first time. */
function useFitting(row: RefObject<HTMLDivElement | null>, measure: RefObject<HTMLDivElement | null>, front: number, said: string): number[] | null {
  const [shown, setShown] = useState<{ said: string; tabs: number[] } | null>(null)
  useLayoutEffect(() => {
    const [rowElement, copy] = [row.current, measure.current]
    if (rowElement === null || copy === null) return undefined
    const fit = (): void => {
      // Not laid out: there is nothing to go by.
      if (rowElement.clientWidth === 0) return
      const widths = [...copy.children].map((each) => (each as HTMLElement).offsetWidth)
      const tabs = tabsThatFit(widths.slice(0, -1), front, rowElement.clientWidth, widths.at(-1)!)
      setShown((now) => (now?.said === said && now.tabs.join() === tabs.join() ? now : { said, tabs }))
    }
    fit()
    const watch = new (windowOf(rowElement).ResizeObserver)(fit)
    // The copy too: a name is as wide as its font, which may load after it.
    watch.observe(rowElement)
    watch.observe(copy)
    return () => watch.disconnect()
  }, [row, measure, front, said])
  return shown !== null && shown.said === said ? shown.tabs : null
}
