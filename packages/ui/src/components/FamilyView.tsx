import { useState, type JSX, type ReactNode } from 'react'
import { FAMILY_PARENT_SHARE, type FamilyAxis } from '@floti/core/types'
import { cn } from '../lib/cn'
import { SESSION_STATE_LABEL, commandTone, type SessionState } from '../lib/sessionstate'
import { TAG } from './AgentTag'
import { buttonClass } from './Button'
import { CommandChildIcon } from './icons'
import { StateMark } from './StateMark'

/**
 * The family view: one session tab holding the parent's terminal and its
 * children's cards (DESIGN.md "Family view").
 *
 * Drawing only. Which children are cards, which are headers, how many cards the
 * pane has room for and what each button does are decided where the window
 * keeps its panes, so these components take the answers as props and own no
 * rule of their own.
 */

/**
 * A one-line header's height, in CSS pixels: a card's own, and a shrunk or
 * ended child's. The room rule counts it, so it is one number the view and the
 * rule share.
 */
export const FAMILY_HEADER_PX = 26

export interface FamilyFrameProps {
  /**
   * Where the children go: `column` beside the parent in a pane at least as
   * wide as it is tall, `row` below it in a taller one, or null for the parent
   * alone, which then fills the pane.
   */
  axis: FamilyAxis | null
  /** The parent's own terminal. It stays in the same place in the tree whatever the axis, so it never remounts. */
  parent: ReactNode
  /**
   * The tab's own report note, above the terminal, when the session in this tab
   * is itself a child that has reported. It is a slot beside the terminal, so
   * its coming and going never remounts the terminal.
   */
  note?: ReactNode
  /** The children (`FamilyKids`), drawn only while there is an axis. */
  children?: ReactNode
}

/**
 * The parent's terminal on the pane's long side at its fixed share, and the
 * children on the rest. The share is the same for any number of cards and
 * headers, which is what keeps the parent's terminal from reflowing as they
 * shrink, swap, end or close.
 */
export function FamilyFrame({ axis, parent, note, children }: FamilyFrameProps): JSX.Element {
  return (
    <div
      data-family-view={axis ?? undefined}
      className={cn('flex size-full min-h-0 min-w-0', axis === 'row' ? 'flex-col' : 'flex-row')}
    >
      <div
        data-family-parent
        className="relative min-h-0 min-w-0"
        style={{ flex: axis === null ? '1 1 0%' : `0 0 ${String(Math.round(FAMILY_PARENT_SHARE * 1000) / 10)}%` }}
      >
        <div className="absolute inset-0 flex flex-col">
          {note}
          <div className="relative min-h-0 flex-1">
            <div className="absolute inset-0">{parent}</div>
          </div>
        </div>
      </div>
      {axis !== null && children}
    </div>
  )
}

export interface FamilyKidsProps {
  axis: FamilyAxis
  /** The cards, each a `FamilyCard`. */
  cards: ReactNode
  /** How many cards there are, so a family with none says what to press. */
  cardCount: number
  /** The shrunk and ended children, each a `ChildHeader`. */
  headers: ReactNode
  /** The most height the headers take before they scroll, so the cards keep their rows. */
  headersMax: number
}

/**
 * The children's share of the tab: the cards side by side in a row, or stacked
 * in a column, and the one-line headers at the end of them.
 */
export function FamilyKids({ axis, cards, cardCount, headers, headersMax }: FamilyKidsProps): JSX.Element {
  return (
    <div
      data-family-kids
      className={cn(
        'flex min-h-0 min-w-0 flex-1 basis-0 flex-col border-border bg-surface',
        axis === 'column' ? 'border-l' : 'border-t'
      )}
    >
      {cardCount > 0 ? (
        <div
          data-family-cards
          className={cn(
            'flex min-h-0 min-w-0 flex-1 basis-0 divide-border',
            axis === 'column' ? 'flex-col divide-y' : 'flex-row divide-x'
          )}
        >
          {cards}
        </div>
      ) : (
        <div className="grid min-h-0 flex-1 basis-0 place-items-center p-3 text-center text-secondary text-fg-subtle">
          Select one above to show it here.
        </div>
      )}
      <div data-family-headers className="shrink-0 overflow-y-auto" style={{ maxHeight: headersMax }}>
        {headers}
      </div>
    </div>
  )
}

/**
 * A card: the child's terminal under its header, on the terminal's own ground,
 * and between them the child's report when it has one (`ReportNote`).
 */
export function FamilyCard({
  header,
  note,
  children,
  name,
  needsYou = false
}: {
  header: ReactNode
  /** The report note under the header, or nothing. */
  note?: ReactNode
  /** The child's terminal. */
  children: ReactNode
  name: string
  /**
   * The child is waiting on a person: the card takes a 1px warn edge all round,
   * drawn over its terminal and header, which is all a shown child gets (no toast).
   */
  needsYou?: boolean
}): JSX.Element {
  return (
    <div
      data-family-card={name}
      data-family-needs-you={needsYou ? '' : undefined}
      className="relative flex min-h-0 min-w-0 flex-1 basis-0 flex-col bg-terminal"
    >
      {header}
      {note}
      <div className="relative min-h-0 flex-1">
        <div className="absolute inset-0">{children}</div>
      </div>
      {needsYou && (
        <span aria-hidden data-family-edge className="pointer-events-none absolute inset-0 z-[2] border border-warn/55" />
      )}
    </div>
  )
}

export interface ReportNoteProps {
  /** What the report is: "Reported done", "Reported stuck" or "Note". */
  label: string
  /** All of the report, in the child's own words. */
  text: string
}

/**
 * A child's report as a note under its card's header (or above its terminal,
 * in a child's own tab): what it is and the start of what it says on one line,
 * on the fill a message has. Keyboard focus takes
 * the page's ring (2px accent, 2px outside), so the note is positioned above
 * the terminal that follows it, which would paint over the ring's lower edge,
 * and neither the card nor the cards' column clips. Pressing it shows
 * all of the report, wrapped, and pressing it again folds it back to the line.
 *
 * What the note says and whether there is one are decided where the window
 * keeps its sessions (`reportNote`); a card with no report is drawn without
 * this. A new report is a new note, so the card keys it by the report and it
 * starts folded.
 */
export function ReportNote({ label, text }: ReportNoteProps): JSX.Element {
  const [open, setOpen] = useState(false)
  return (
    <button
      type="button"
      data-family-note
      onClick={() => setOpen((was) => !was)}
      aria-expanded={open}
      // The fill is laid over an opaque ground: behind the note is the
      // terminal's own, dark in every theme, and the note's text is the theme's.
      className="relative z-[1] flex min-h-[30px] w-full shrink-0 cursor-pointer items-baseline gap-2 border-b border-border bg-surface bg-linear-to-r from-fill-faint to-fill-faint pt-[6px] pr-2.5 pb-1.5 pl-3 text-left text-secondary text-fg hover:from-fill hover:to-fill"
    >
      <span data-family-note-label className="shrink-0 font-medium text-fg-muted">
        {label}
      </span>
      <span
        data-family-note-text
        className={cn('min-w-0 overflow-hidden text-ellipsis', open ? 'whitespace-normal' : 'whitespace-nowrap')}
      >
        {text}
      </span>
    </button>
  )
}

/** How a child shows in its parent's tab. */
export type ChildHeaderShape =
  /** A running child's card: its terminal is under this header. */
  | 'card'
  /** An ended child's last screen, input off, under this header. */
  | 'screen'
  /** A running child shrunk to this header. */
  | 'header'
  /** An ended child as this header, saying how and when. */
  | 'ended'

export interface ChildHeaderProps {
  shape: ChildHeaderShape
  name: string
  /** What its dot says. */
  state: SessionState
  /** Its agent, drawn as a tag on a card; null for a child started with none. */
  agent?: string | null | undefined
  /**
   * It is a command and not an agent: the terminal glyph takes the mark's place,
   * in the tone `state` gives it, and the card's tag reads "command".
   */
  command?: boolean | undefined
  /** A command's state in words ("running", "exited 1"), which its glyph says on hover; the dot's own words are for an agent. */
  word?: string | undefined
  /** The state and for how long ("Working · 4m"), or how and when it ended ("Stopped · 14:52"). */
  status: string
  /** The header pressed: a card or last screen shrinks, a header shows as a card, an ended header opens its last screen. */
  onPress: () => void
  /** A running card's Open as tab. */
  onOpenAsTab?: (() => void) | undefined
  /** A running card's Stop, which the window asks about before it ends the child. */
  onStop?: (() => void) | undefined
  /** Close, which takes the child out of the family view: a running card's child keeps running. */
  onClose?: (() => void) | undefined
}

/** A header's buttons are only their words, 20px high in its 26. */
const SMALL_BUTTON = cn(buttonClass('quiet', 'sm'), 'h-5 rounded-small px-1.5 text-meta')

/**
 * A child's one-line header.
 *
 * On a card it carries the state dot, the name, the agent as a tag, the state
 * and for how long, then Open as tab, Stop and Close. A command child has the terminal
 * glyph where the dot would be and "command" where the agent would be. Shrunk it is the dot, the name
 * and the state; ended it says how and when. Pressing the words
 * is the header's one action, and the buttons are beside it, never inside it.
 */
export function ChildHeader({
  shape,
  name,
  state,
  agent,
  command = false,
  word,
  status,
  onPress,
  onOpenAsTab,
  onStop,
  onClose
}: ChildHeaderProps): JSX.Element {
  const open = shape === 'card' || shape === 'screen'
  return (
    <div
      data-family-header={shape}
      className={cn(
        'flex min-w-0 shrink-0 items-center gap-0.5 bg-surface pr-[3px]',
        open ? 'border-b border-border' : 'border-t border-border'
      )}
      style={{ height: FAMILY_HEADER_PX }}
    >
      <button
        type="button"
        onClick={onPress}
        aria-expanded={open}
        aria-label={`${open ? 'Shrink' : 'Show'} ${name}, ${status}`}
        className="flex h-full min-w-0 flex-1 items-center gap-1.5 whitespace-nowrap pr-1 pl-2.5 text-left text-secondary text-fg transition-colors hover:bg-fill-faint active:bg-fill focus-visible:outline-offset-[-2px]"
      >
        {command ? (
          <span
            aria-hidden
            title={word ?? (state === 'running' ? 'running' : state === 'failed' ? 'exited' : 'ended')}
            data-family-command={state}
            className={cn('grid size-3 shrink-0 place-items-center', commandTone(state))}
          >
            <CommandChildIcon />
          </span>
        ) : (
          <span
            aria-hidden
            title={SESSION_STATE_LABEL[state]}
            data-family-dot={state}
            className="grid shrink-0 place-items-center"
          >
            <StateMark state={state} />
          </span>
        )}
        <span className="shrink-0 font-medium">{name}</span>
        {open && command ? (
          <span data-family-agent className={cn(TAG, 'text-fg-subtle')}>
            command
          </span>
        ) : (
          open &&
          agent !== undefined &&
          agent !== null &&
          agent !== '' && (
            <span data-family-agent className={cn(TAG, 'text-fg-subtle')}>
              {agent}
            </span>
          )
        )}
        <span data-family-status className="ml-auto min-w-0 truncate pl-0.5 text-meta text-fg-muted">
          {status}
        </span>
      </button>
      {onOpenAsTab !== undefined && (
        <button
          type="button"
          onClick={onOpenAsTab}
          aria-label={`Open ${name} as a tab`}
          className={SMALL_BUTTON}
        >
          Open as tab
        </button>
      )}
      {onStop !== undefined && (
        <button
          type="button"
          onClick={onStop}
          aria-label={`Stop ${name}`}
          className={cn(SMALL_BUTTON, 'text-danger hover:text-danger')}
        >
          Stop
        </button>
      )}
      {onClose !== undefined && (
        <button
          type="button"
          onClick={onClose}
          aria-label={`Close ${name}`}
          className={SMALL_BUTTON}
        >
          Close
        </button>
      )}
    </div>
  )
}
