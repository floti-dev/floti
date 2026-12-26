import type { ComponentPropsWithRef, JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'

/**
 * `main` is the one thing to do here, and there is one in view; `plain` is any
 * other; `quiet` is only its label, for a bar or a row of tools; `danger`
 * cannot be taken back.
 */
export type ButtonKind = 'plain' | 'main' | 'quiet' | 'danger'
/** `sm` is for a list, a toast and a bar. */
export type ButtonSize = 'md' | 'sm'

const SIZE: Record<ButtonSize, string> = {
  md: 'h-[30px] rounded-well px-3 text-control',
  sm: 'h-7 rounded-raised px-2.5 text-secondary font-medium'
}

const KIND: Record<ButtonKind, string> = {
  plain: 'bg-fill text-fg hover:bg-fill-strong active:bg-fill-pressed disabled:bg-fill-faint',
  main: 'bg-main text-on-main hover:bg-main-pressed active:bg-main-pressed disabled:bg-fill-faint',
  quiet: 'px-2 font-normal text-fg-muted hover:bg-fill-faint hover:text-fg active:bg-fill disabled:bg-transparent',
  danger: 'bg-fill text-danger hover:bg-fill-strong active:bg-fill-pressed active:text-fg disabled:bg-fill-faint'
}

/** The button's look, for what has to be drawn as one and is not a `<button>`. */
export function buttonClass(kind: ButtonKind = 'plain', size: ButtonSize = 'md'): string {
  return cn(
    'inline-flex shrink-0 items-center justify-center gap-1.5 whitespace-nowrap transition-colors',
    'disabled:cursor-default disabled:text-off',
    SIZE[size],
    KIND[kind]
  )
}

export interface ButtonProps extends ComponentPropsWithRef<'button'> {
  kind?: ButtonKind | undefined
  size?: ButtonSize | undefined
  /** Before the label, 16px. */
  icon?: ReactNode | undefined
}

/** A button with a label (DESIGN.md 4). It has a fill and no outline. */
export function Button({ kind = 'plain', size = 'md', icon, type = 'button', className, children, ...rest }: ButtonProps): JSX.Element {
  return (
    <button type={type} className={cn(buttonClass(kind, size), className)} {...rest}>
      {icon}
      {children}
    </button>
  )
}
