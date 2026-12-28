import { Fragment, type JSX, type ReactNode } from 'react'
import { cn } from '../lib/cn'

/** One thing said of something, by its words alone or after an icon. */
export type Fact = string | { readonly says: string; readonly icon: ReactNode }

export interface FactsProps {
  /** One that is not known is null, and left out. */
  facts: readonly (Fact | null | undefined)[]
  /** What a pointer over them says: all of them, unless something else is given. */
  title?: string | undefined
  className?: string | undefined
}

const wordsOf = (fact: Fact): string => (typeof fact === 'string' ? fact : fact.says)

/**
 * Facts on one line, apart by the space between them and by nothing else
 * (DESIGN.md §4). Where there is no room the longest is cut first.
 */
export function Facts({ facts, title, className }: FactsProps): JSX.Element | null {
  const known = facts.filter((fact): fact is Fact => fact !== null && fact !== undefined && wordsOf(fact) !== '')
  if (known.length === 0) return null
  return (
    <span title={title ?? known.map(wordsOf).join(', ')} className={cn('flex min-w-0 items-center gap-x-3', className)}>
      {known.map((fact, index) => {
        const words = wordsOf(fact)
        return (
          <Fragment key={index}>
            {/* Not drawn between the parts of a row, and there for whoever reads or copies the line. */}
            {index > 0 && ' '}
            <span data-fact className="flex min-w-0 items-center gap-1" style={{ flexShrink: words.length }}>
              {typeof fact !== 'string' && <span className="shrink-0">{fact.icon}</span>}
              <span className="min-w-0 truncate">{words}</span>
            </span>
          </Fragment>
        )
      })}
    </span>
  )
}
