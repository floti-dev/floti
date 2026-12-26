import type { ComponentPropsWithRef, JSX } from 'react'
import { cn } from '../lib/cn'

/** 32px in a panel's header, 26px in a bar or a list, 20px inside a row. */
export type IconButtonSize = 'md' | 'sm' | 'xs'

const SIZE: Record<IconButtonSize, string> = {
  md: 'size-8 rounded-well',
  sm: 'size-[26px] rounded-raised',
  xs: 'size-5 rounded-small'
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
  /** What it says under the pointer in place of its name; null says nothing. */
  title?: string | null | undefined
}

/**
 * A button that is only its icon (DESIGN.md 4), 16px in the two larger sizes
 * and 12px in the smallest. `aria-pressed` draws it chosen, `aria-expanded`
 * held.
 */
export function IconButton({ label, size = 'md', type = 'button', title = label, className, children, ...rest }: IconButtonProps): JSX.Element {
  return (
    <button type={type} aria-label={label} title={title ?? undefined} className={cn(iconButtonClass(size), className)} {...rest}>
      {children}
    </button>
  )
}
