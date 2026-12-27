import { useState, type JSX } from 'react'
import { cn } from '../lib/cn'

export interface ReportNoteProps {
  /** What the report is: "Reported done", "Reported stuck" or "Note". */
  label: string
  /** All of the report, in the child's own words. */
  text: string
}

/**
 * A child's report as a note above its terminal: what it is and the start of
 * what it says on one line, on the fill a message has. The keyboard's focus
 * ring is 2px outside it, so the note stands above the terminal that follows,
 * which would paint over the ring's lower edge. Pressing it shows all of the
 * report, wrapped, and pressing it again folds it back to the line.
 *
 * What the note says and whether there is one are decided where the window
 * keeps its sessions (`reportNote`). A new report is a new note, so the panel
 * keys it by the report and it starts folded.
 */
export function ReportNote({ label, text }: ReportNoteProps): JSX.Element {
  const [open, setOpen] = useState(false)
  return (
    <button
      type="button"
      data-report-note
      onClick={() => setOpen((was) => !was)}
      aria-expanded={open}
      // The fill is laid over an opaque ground: behind the note is the
      // terminal's own, dark in every theme, and the note's text is the theme's.
      className="relative z-[1] flex min-h-[30px] w-full shrink-0 cursor-pointer items-baseline gap-2 border-b border-border bg-surface bg-linear-to-r from-fill-faint to-fill-faint pt-[6px] pr-2.5 pb-1.5 pl-3 text-left text-secondary text-fg hover:from-fill hover:to-fill"
    >
      <span data-report-note-label className="shrink-0 font-medium text-fg-muted">
        {label}
      </span>
      <span
        data-report-note-text
        className={cn('min-w-0 overflow-hidden text-ellipsis', open ? 'whitespace-normal' : 'whitespace-nowrap')}
      >
        {text}
      </span>
    </button>
  )
}
