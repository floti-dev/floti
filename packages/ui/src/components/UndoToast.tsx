import type { JSX } from 'react'
import { cn } from '../lib/cn'
import { iconButtonClass } from './IconButton'
import { CloseIcon } from './icons'
import { NOTICE_BUTTON, NOTICE_PLAIN } from './NeedsYouToast'

export interface UndoToastProps {
  /** What was done, such as "Deleted triage". */
  title: string
  /** What Undo does, in a sentence. */
  detail: string | null
  /** Whether Undo is on its way: the button waits. */
  undoing: boolean
  /** Why Undo did not work, as a sentence. */
  error: string | null
  /** The button's word: Undo, Resume for a session that was ended, or Show where it leads to what was done. Null for no button. */
  action?: 'Undo' | 'Resume' | 'Show' | 'Copy' | null
  onUndo: () => void
  onClose: () => void
}

/**
 * A change that was made without asking, with Undo (the design's A14). It
 * stays until it is closed, and the next one stands under it: neither a timer
 * nor another change takes the Undo away from somebody who looked away. Drawn in the window's one stack of
 * notices at its left edge, where no browser view reaches.
 */
export function UndoToast({ title, detail, undoing, error, action = 'Undo', onUndo, onClose }: UndoToastProps): JSX.Element {
  return (
    <div
      role="status"
      data-undo-toast={title}
      className="pointer-events-auto flex w-[330px] max-w-full flex-col gap-1.5 popup px-3.5 py-3"
    >
      <div className="flex items-center gap-2 text-strong text-fg">
        <span className="min-w-0 truncate">{title}</span>
        <button type="button" aria-label="Close notification" onClick={onClose} className={cn(iconButtonClass('sm'), '-my-1 -mr-1.5 ml-auto')}>
          <CloseIcon width={12} height={12} />
        </button>
      </div>
      {detail !== null && <p className="m-0 text-secondary whitespace-pre-line text-fg-muted">{detail}</p>}
      {error !== null && <p className="m-0 text-secondary text-danger">{error}</p>}
      {action !== null && (
        <div className="mt-1 flex gap-1.5">
          <button
            type="button"
            data-toast-undo
            disabled={undoing}
            onClick={onUndo}
            className={cn(NOTICE_BUTTON, NOTICE_PLAIN)}
          >
            {undoing && action === 'Undo' ? 'Undoing…' : action}
          </button>
        </div>
      )}
    </div>
  )
}
