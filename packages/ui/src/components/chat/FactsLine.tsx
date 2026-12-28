import type { JSX } from 'react'
import { cn } from '../../lib/cn'
import { Facts } from '../Facts'
import { BranchIcon } from '../icons'
import type { ChatFacts } from './types'

const TONES = { quiet: undefined, warn: 'text-warn', danger: 'text-danger' } as const

/** What answers and where, and how full its context is, under the message box. */
export function FactsLine({ facts: { model, project, branch, context } }: { facts: ChatFacts }): JSX.Element | null {
  if ([model, project, branch, context].every((fact) => fact === null)) return null
  return (
    <div data-chat-facts className="flex min-w-0 items-center gap-x-4 px-2 text-meta text-fg-muted">
      <Facts facts={[model, project, branch === null ? null : { says: branch, icon: <BranchIcon width={12} height={12} /> }]} className="gap-x-4" />
      {context !== null && (
        <span data-chat-context={context.tone} className={cn('ml-auto shrink-0 tabular-nums', TONES[context.tone])}>
          {context.says}
        </span>
      )}
    </div>
  )
}
