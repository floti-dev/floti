import type { ComponentPropsWithRef, JSX } from 'react'
import { cn } from '../lib/cn'

/**
 * 32px; 28px in a strip or the sidebar's header; 24px in a row or a bar; 20px
 * in a tree's row or a file's footer; 18px to close a tab.
 */
export type IconButtonSize = 'md' | 'sm' | 'row' | 'xs' | 'tab'

const SIZE: Record<IconButtonSize, string> = {
  md: 'size-8 rounded-well',
  sm: 'size-7 rounded-raised',
  row: 'size-6 rounded-small',
  xs: 'size-5 rounded-small',
  tab: 'size-[18px] rounded-mark'
}

export function iconButtonClass(size: IconButtonSize = 'md'): string {
  return cn(
    'grid shrink-0 place-items-center text-fg-muted transition-colors',
    'hover:bg-fill-faint hover:text-fg active:bg-fill',
    'aria-pressed:bg-chosen aria-pressed:text-fg aria-pressed:hover:bg-chosen-hover',
    'aria-expanded:bg-fill aria-expanded:text-fg',
    'disabled:cursor-default disabled:bg-transparent disabled:text-off',
    SIZE[size]
  )
}

export interface IconButtonProps extends Omit<ComponentPropsWithRef<'button'>, 'aria-label' | 'title'> {
  /** What it does: its name, and what it says under the pointer unless `title` says more. */
  label: string
  size?: IconButtonSize | undefined
  /** Whether what it opens is open: the fill while it is, and `aria-expanded`. */
  open?: boolean | undefined
  /** What it says under the pointer in place of its name; null says nothing. */
  title?: string | null | undefined
}

/**
 * A button that is only its icon (DESIGN.md 4), 16px in the two largest sizes,
 * 14px in 24 and 12px below. `aria-pressed` draws it chosen.
 */
export function IconButton({ label, size = 'md', type = 'button', title = label, open, className, children, ...rest }: IconButtonProps): JSX.Element {
  return (
    <button type={type} aria-label={label} aria-expanded={open} title={title ?? undefined} className={cn(iconButtonClass(size), className)} {...rest}>
      {children}
    </button>
  )
}
