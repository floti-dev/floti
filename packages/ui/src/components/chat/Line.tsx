import { useId, type JSX, type ReactNode } from 'react'
import { cn } from '../../lib/cn'
import { CaretIcon } from '../icons'
import { useOpened } from './context'

interface LineProps {
  /** Names it among the chat's lines. */
  id: string
  /** What it says to a screen reader. */
  label: string
  /** What it says: words on one line. */
  children: ReactNode
  /** What it opens onto, made while it is open. */
  under: () => ReactNode
}

/** One thing the agent did, on a line that opens onto what is under it. */
export function Line({ id, label, children, under }: LineProps): JSX.Element {
  const [open, setOpen] = useOpened(id)
  const body = useId()
  return (
    <div>
      <button
        type="button"
        aria-label={label}
        aria-expanded={open}
        aria-controls={open ? body : undefined}
        onClick={({ currentTarget }) => setOpen(!open, currentTarget)}
        className="-mx-1.5 flex min-h-[29px] w-[calc(100%+12px)] min-w-0 items-center gap-1.5 rounded-raised px-1.5 text-left text-secondary text-fg-muted transition-colors hover:bg-fill-faint hover:text-fg active:bg-fill"
      >
        <CaretIcon width={11} height={11} className={cn('mx-px shrink-0 transition-transform motion-reduce:transition-none', open && 'rotate-90')} />
        {children}
      </button>
      {open && (
        <div id={body} className="pb-2 pl-5">
          {under()}
        </div>
      )}
    </div>
  )
}
