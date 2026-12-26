import type { ComponentPropsWithRef, JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'

/** A row's look: `list` is a session or a result, `line` one of many in a tree, `menu` an entry in a popup. */
export type RowSize = 'list' | 'line' | 'menu'

const SIZE: Record<RowSize, string> = {
  list: 'gap-3 rounded-field px-2.5 py-[calc(var(--floti-row-y)+2px)] text-strong',
  line: 'h-line gap-2 rounded-raised px-2 text-body',
  menu: 'min-h-8 gap-2.5 rounded-raised px-2.5 text-body'
}

/** For a row that is not a button, or whose hover comes from a parent. */
export function rowClass(size: RowSize = 'list', chosen = false): string {
  return cn(
    'flex w-full min-w-0 items-center text-left text-fg transition-colors',
    'disabled:cursor-default disabled:bg-transparent disabled:text-off',
    SIZE[size],
    chosen ? 'bg-chosen hover:bg-chosen-hover' : 'hover:bg-fill-faint active:bg-fill'
  )
}

export interface ListRowProps extends Omit<ComponentPropsWithRef<'button'>, 'title'> {
  size?: RowSize | undefined
  chosen?: boolean | undefined
  /** Before the words: a mark or an icon. */
  lead?: ReactNode | undefined
  /** The row's own words. */
  title: ReactNode
  /** Its second line, or in a `line` and a `menu` the quieter words after it. */
  detail?: ReactNode | undefined
  /** At its right: a time, a count, a state. */
  trailing?: ReactNode | undefined
  /** What it says under the pointer. */
  tip?: string | undefined
}

/** A row that opens or chooses something (DESIGN.md 4). The fill is all that marks a chosen one. */
export function ListRow({
  size = 'list',
  chosen = false,
  lead,
  title,
  detail,
  trailing,
  tip,
  type = 'button',
  className,
  ...rest
}: ListRowProps): JSX.Element {
  const beside = size !== 'list'
  return (
    <button type={type} title={tip} aria-current={chosen ? 'true' : undefined} className={cn(rowClass(size, chosen), className)} {...rest}>
      {lead !== undefined && <span className="grid shrink-0 place-items-center text-fg-muted">{lead}</span>}
      <span className={cn('flex min-w-0 flex-1', beside ? 'items-baseline gap-2' : 'flex-col')}>
        <span className="truncate">{title}</span>
        {detail !== undefined && (
          <span className={cn('truncate text-secondary', chosen ? 'text-fg-muted' : 'text-fg-subtle', beside && 'min-w-0 flex-1')}>
            {detail}
          </span>
        )}
      </span>
      {trailing !== undefined && (
        <span className={cn('flex shrink-0 items-center gap-1.5 text-secondary tabular-nums', chosen ? 'text-fg-muted' : 'text-fg-subtle')}>
          {trailing}
        </span>
      )}
    </button>
  )
}
