import type { JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { buttonClass } from './Button'
import { FIELD, FIELD_LABEL } from './Field'
import { IconButton } from './IconButton'
import { CloseIcon, WarnIcon } from './icons'

/**
 * The pieces a form dialog is drawn with (DESIGN.md 3 and 4): a header with
 * the dialog's glyph, title and close; fields; a footer whose last button is
 * the main one. The sheet, scrim and Escape are `Overlay`'s.
 */

/** The looks of `TextInput`, `Field` and `Button`, for a dialog that draws its own elements. */
export const dialogInput = FIELD
export const dialogLabel = FIELD_LABEL
export const secondaryButton = buttonClass('plain')
export const dangerButton = buttonClass('danger')

/** `ready` is false while the button is there to be read but cannot act yet, whether or not it is `disabled`. */
export function primaryButton(ready: boolean): string {
  return ready
    ? buttonClass('main')
    : cn(buttonClass('main'), 'cursor-default bg-fill-faint text-off hover:bg-fill-faint active:bg-fill-faint')
}

export function DialogHeader({
  icon,
  title,
  onClose
}: {
  icon: ReactNode
  title: string
  onClose: () => void
}): JSX.Element {
  return (
    <header className="flex shrink-0 items-center gap-[9px] px-[22px] pt-[18px]">
      <span className="shrink-0 text-fg-muted">{icon}</span>
      <h2 className="min-w-0 truncate text-title text-fg">{title}</h2>
      <span className="flex-1" />
      <IconButton label="Close" size="sm" onClick={onClose} className="-mr-1.5">
        <CloseIcon width={14} height={14} />
      </IconButton>
    </header>
  )
}

export function DialogFooter({ children }: { children: ReactNode }): JSX.Element {
  return (
    <footer className="flex shrink-0 items-center justify-end gap-2 px-[22px] pt-2 pb-[18px]">
      {children}
    </footer>
  )
}

/** What main refused, or what is wrong with the form, said where the eye is. */
export function DialogProblem({ children }: { children: ReactNode }): JSX.Element {
  return (
    <p
      role="alert"
      data-dialog-problem
      className="mt-3 flex items-start gap-2 rounded-field bg-notice-danger px-3 py-2 text-meta leading-[1.5] text-danger"
    >
      <WarnIcon width={12} height={12} className="mt-[3px] shrink-0" />
      <span className="min-w-0 flex-1">{children}</span>
    </p>
  )
}
