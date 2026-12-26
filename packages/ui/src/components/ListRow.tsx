import type { ComponentPropsWithRef, JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'

/** A row's look: `list` is a session or a result, `line` one of many in a tree, `menu` an entry in a popup. */
export type RowSize = 'list' | 'line' | 'menu'

const SIZE: Record<RowSize, string> = {
  list: 'gap-3 rounded-field px-2.5 py-[calc(var(--floti-row-y)+2px)] text-strong',
  line: 'h-line gap-2 rounded-raised px-2 text-body',
  menu: 'min-h-8 gap-2.5 rounded-raised px-2.5 text-body'
}

/** What a row is besides resting: `held` while what it opened is up, or its menu is. */
export type RowState = 'rest' | 'held' | 'chosen'

/**
 * Only a row's fills, for one that lays itself out. `group` takes the pointer
 * from a parent named `group/row`, so that a button laid over the row does not
 * put the row's own fill out.
 */
export function rowFill(state: RowState = 'rest', pointer: 'own' | 'group' = 'own'): string {
  if (state === 'chosen') return pointer === 'own' ? 'bg-chosen hover:bg-chosen-hover' : 'bg-chosen group-hover/row:bg-chosen-hover'
  if (state === 'held') return 'bg-fill'
  return pointer === 'own' ? 'hover:bg-fill-faint active:bg-fill' : 'group-hover/row:bg-fill-faint'
}

/** A whole row's look, for a row that is not a `ListRow`. */
export function rowClass(size: RowSize = 'list', chosen = false): string {
  return cn(
    'flex w-full min-w-0 items-center text-left text-fg transition-colors',
    'disabled:cursor-default disabled:bg-transparent disabled:text-off',
    SIZE[size],
    rowFill(chosen ? 'chosen' : 'rest')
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
  /**
   * Buttons at its right, in place of `trailing` while the pointer or the
   * keyboard is on the row. They stand beside the row's own button, never in it.
   */
  actions?: ReactNode | undefined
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
  actions,
  tip,
  type = 'button',
  className,
  ...rest
}: ListRowProps): JSX.Element {
  const beside = size !== 'list'
  const row = (
    <button
      type={type}
      title={tip}
      aria-current={chosen ? 'true' : undefined}
      className={cn(rowClass(size, chosen), actions !== undefined && rowFill(chosen ? 'chosen' : 'rest', 'group'), className)}
      {...rest}
    >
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
        <span
          className={cn(
            'flex shrink-0 items-center gap-1.5 text-secondary tabular-nums',
            chosen ? 'text-fg-muted' : 'text-fg-subtle',
            actions !== undefined && 'group-focus-within/row:opacity-0 group-hover/row:opacity-0'
          )}
        >
          {trailing}
        </span>
      )}
    </button>
  )
  if (actions === undefined) return row
  return (
    <div className="group/row relative">
      {row}
      {/* Hidden by opacity, so that the keyboard reaches them. */}
      <span className="absolute inset-y-0 right-2 flex items-center gap-0.5 opacity-0 group-focus-within/row:opacity-100 group-hover/row:opacity-100">
        {actions}
      </span>
    </div>
  )
}
