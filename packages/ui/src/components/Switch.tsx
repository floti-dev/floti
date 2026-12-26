import type { JSX } from 'react'
import { cn } from '../lib/cn'

export interface SwitchProps {
  /** The accessible name: the text of the row it is in. */
  label: string
  on: boolean
  onChange: (on: boolean) => void
  disabled?: boolean | undefined
  /** The `data-` attribute a driver finds it by. */
  mark?: `data-${string}` | undefined
}

/** Something that is on or off and takes effect at once (DESIGN.md 4). */
export function Switch({ label, on, onChange, disabled = false, mark }: SwitchProps): JSX.Element {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!on)}
      {...(mark === undefined ? {} : { [mark]: '' })}
      className={cn(
        'flex h-5 w-[34px] shrink-0 items-center rounded-full p-0.5 transition-colors',
        'disabled:cursor-default disabled:opacity-40',
        on ? 'bg-accent' : 'bg-fill-strong hover:bg-fill-pressed'
      )}
    >
      <span
        aria-hidden
        className={cn('size-4 rounded-full transition-transform', on ? 'translate-x-3.5 bg-accent-fg' : 'bg-fg-muted')}
      />
    </button>
  )
}
