import type { JSX, KeyboardEvent, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { SEGMENT_OFF, SEGMENT_ON } from '../lib/segmented'

export interface SegmentedOption<T extends string> {
  id: T
  name: string
  /** Drawn in place of the name, which stays its label. */
  icon?: ReactNode | undefined
  disabled?: boolean | undefined
}

export interface SegmentedProps<T extends string> {
  /** What is being chosen. */
  label: string
  options: readonly SegmentedOption<T>[]
  /** Null while nothing is, or it is not known. */
  chosen: T | null
  onChoose: (id: T) => void
  disabled?: boolean | undefined
  /** The `data-` attribute each segment carries its id under, for a driver. */
  mark?: `data-${string}` | undefined
  /** A hint for the whole set, such as why an answer is not offered. */
  title?: string | undefined
  className?: string | undefined
}

/**
 * A choice of one from two to four, side by side (DESIGN.md 4). Only the
 * chosen one has a fill; nothing goes round the set. One stop for Tab, and the
 * arrows choose.
 */
export function Segmented<T extends string>({
  label,
  options,
  chosen,
  onChoose,
  disabled = false,
  mark,
  title,
  className
}: SegmentedProps<T>): JSX.Element {
  const open = options.filter((option) => !disabled && option.disabled !== true)
  const stop = open.find((option) => option.id === chosen) ?? open[0]

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key]
    if (step === undefined || stop === undefined) return
    event.preventDefault()
    const next = open[(open.indexOf(stop) + step + open.length) % open.length]
    if (next === undefined || next === stop) return
    event.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')[options.indexOf(next)]?.focus()
    onChoose(next.id)
  }

  return (
    <div role="radiogroup" aria-label={label} title={title} onKeyDown={onKeyDown} className={cn('flex h-8 min-w-0 items-center gap-0.5', className)}>
      {options.map((option) => {
        const { id, name, icon } = option
        return (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={id === chosen}
            aria-label={icon === undefined ? undefined : name}
            title={icon === undefined ? undefined : name}
            tabIndex={option === stop ? 0 : -1}
            disabled={disabled || option.disabled === true}
            onClick={() => {
              if (id !== chosen) onChoose(id)
            }}
            {...(mark === undefined ? {} : { [mark]: id })}
            className={cn(
              'flex h-7 min-w-0 items-center justify-center rounded-well text-control transition-colors',
              'disabled:cursor-default disabled:bg-transparent disabled:text-off',
              icon === undefined ? 'px-2.5' : 'w-8',
              id === chosen ? SEGMENT_ON : SEGMENT_OFF
            )}
          >
            {icon ?? <span className="truncate">{name}</span>}
          </button>
        )
      })}
    </div>
  )
}
