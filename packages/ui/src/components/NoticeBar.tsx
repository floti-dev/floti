import type { ComponentPropsWithRef, JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { IconButton } from './IconButton'
import { CloseIcon } from './icons'

export interface NoticeBarProps extends ComponentPropsWithRef<'div'> {
  /** Before the words, in the tone of what they say. */
  mark?: ReactNode | undefined
  /** What it says, on one line; the words that do not fit are cut. */
  children: ReactNode
  /** What to do about it: `Button size="xs"`. */
  action?: ReactNode | undefined
  onClose?: (() => void) | undefined
  closeLabel?: string | undefined
  /** What the close button says under the pointer, where its name is not enough. */
  closeTitle?: string | undefined
}

/**
 * One fact about what is under it, across its top (DESIGN.md 4): a line below
 * and no ground of its own.
 */
export function NoticeBar({ mark, children, action, onClose, closeLabel = 'Close', closeTitle, className, ...rest }: NoticeBarProps): JSX.Element {
  return (
    <div className={cn('flex h-9 shrink-0 items-center gap-2.5 border-b border-border px-3 text-secondary text-fg-muted', className)} {...rest}>
      {mark !== undefined && <span className="grid shrink-0 place-items-center">{mark}</span>}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {action}
      {onClose !== undefined && (
        <IconButton label={closeLabel} title={closeTitle} size="row" onClick={onClose} className="-mr-1">
          <CloseIcon width={12} height={12} />
        </IconButton>
      )}
    </div>
  )
}
