import type { JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { Button } from './Button'

/** The one button an empty state offers: what fills the surface, or Try again where it could not look. */
export interface EmptyStateAction {
  label: string
  onClick: () => void
  /** The shortcut that does the same, drawn after the label in mono ("Ctrl+N"). */
  keys?: string | undefined
  /** An icon before the label, 12px: Try again's refresh. */
  icon?: ReactNode | undefined
  /** An ordinary button rather than the main one: Try again, which fills nothing. */
  secondary?: boolean | undefined
}

export interface EmptyStateProps {
  /** The destination's own icon, 18px. */
  icon: ReactNode
  /** What is empty, in a few words: "No sessions running". */
  title: string
  /** One sentence, only when it says what to do or why it could not look. */
  children?: ReactNode | undefined
  /** The way on: the one button that fills the surface. */
  action?: EmptyStateAction | undefined
  /** Anything else the way on needs, after `action`: a command to copy, a second link. */
  actions?: ReactNode | undefined
  /**
   * `page` fills a detail region and centres in it; `list` sits at the top of a
   * list column, where the eye already is.
   */
  size?: 'page' | 'list' | undefined
  /** Names it for a test or a driver. */
  name?: string | undefined
}

/**
 * What a page or a list says when it has nothing to show (DESIGN.md 5, "Empty
 * states"): the destination's icon, a title saying what is
 * empty, a sentence only when it says what to do, and the way on as a button
 * where there is one.
 */
export function EmptyState({ icon, title, children, action, actions, size = 'page', name }: EmptyStateProps): JSX.Element {
  return (
    <div
      data-empty-state={name ?? ''}
      className={cn('flex justify-center text-center', size === 'page' ? 'h-full items-center p-8' : 'px-4 py-8')}
    >
      <div className="flex max-w-[360px] flex-col items-center">
        <span aria-hidden className="grid place-items-center text-fg-subtle">
          {icon}
        </span>
        <p className="mt-2.5 text-strong text-fg">{title}</p>
        {children !== undefined && (
          <p className="mt-1 text-secondary text-fg-muted">{children}</p>
        )}
        {(action !== undefined || actions !== undefined) && (
          <div className="mt-4 flex flex-wrap justify-center gap-2">
            {action !== undefined && (
              <Button
                data-empty-action
                kind={action.secondary === true ? 'plain' : 'main'}
                icon={action.icon}
                onClick={action.onClick}
              >
                {action.label}
                {action.keys !== undefined && (
                  <span aria-hidden className="font-mono text-[11px] opacity-60">
                    {action.keys}
                  </span>
                )}
              </Button>
            )}
            {actions}
          </div>
        )}
      </div>
    </div>
  )
}
