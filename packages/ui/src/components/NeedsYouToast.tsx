import type { JSX } from 'react'
import { cn } from '../lib/cn'
import { buttonClass } from './Button'
import { iconButtonClass } from './IconButton'
import { CloseIcon } from './icons'
import { StateMark } from './StateMark'

/** The button every notice draws: `NOTICE_BUTTON` and one of the three looks. */
export const NOTICE_BUTTON = 'shrink-0'
export const NOTICE_PLAIN = buttonClass('plain', 'sm')
export const NOTICE_PRIMARY = buttonClass('main', 'sm')
export const NOTICE_QUIET = buttonClass('quiet', 'sm')

export interface NeedsYouToastProps {
  /** The child, as every surface names it. */
  name: string
  /** What it waits on and who started it, in a sentence. */
  detail: string
  /** The one thing besides Open as tab: Show swaps a header into the family view, Peek opens the peek. */
  action: { label: 'Show' | 'Preview'; onPress: () => void }
  onOpen: () => void
  onClose: () => void
}

/**
 * A child that needs a person, for one that is not on screen as a card or a
 * tab: its name, what it waits on and who started it, with Show (a child in a
 * shrunk header) or Peek (a child with nowhere on screen), Open as tab, and a
 * close button that closes it in this window.
 *
 * Not an overlay: the window draws the stack of notices where no browser view
 * reaches, so a toast does not stand the page down.
 */
export function NeedsYouToast({ name, detail, action, onOpen, onClose }: NeedsYouToastProps): JSX.Element {
  return (
    <div
      role="status"
      data-needs-you-toast={name}
      className="pointer-events-auto flex w-[330px] max-w-full flex-col gap-1.5 popup px-3.5 py-3"
    >
      <div className="flex items-center gap-2 text-strong text-fg">
        <StateMark state="waiting" />
        <span className="min-w-0 truncate">{name} needs you</span>
        <button type="button" aria-label="Close notification" onClick={onClose} className={cn(iconButtonClass('sm'), '-my-1 -mr-1.5 ml-auto')}>
          <CloseIcon width={12} height={12} />
        </button>
      </div>
      <p className="m-0 text-secondary text-fg-muted">{detail}</p>
      <div className="mt-1 flex gap-1.5">
        <button
          type="button"
          data-toast-action={action.label}
          onClick={action.onPress}
          className={cn(NOTICE_BUTTON, NOTICE_PLAIN)}
        >
          {action.label}
        </button>
        <button type="button" data-toast-open onClick={onOpen} className={cn(NOTICE_BUTTON, NOTICE_PRIMARY)}>
          Open as tab
        </button>
      </div>
    </div>
  )
}
