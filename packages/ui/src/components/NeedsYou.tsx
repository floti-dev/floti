import type { JSX } from 'react'
import { cn } from '../lib/cn'
import { StateMark } from './StateMark'

/** "Needs you", or of several: "1 needs you", "3 need you". */
export const needsYouWords = (count?: number): string =>
  count === undefined ? 'Needs you' : `${String(count)} ${count === 1 ? 'needs' : 'need'} you`

export interface NeedsYouProps {
  /** How many do, where it is said of several. */
  count?: number | undefined
  /** Whether the mark is drawn with the word: not where a row has its state's mark at its start. */
  mark?: boolean | undefined
  /** For the word alone, which gives way where only the mark has room. */
  wordClass?: string | undefined
}

/** What waits for the user, said the same wherever it is said (DESIGN.md 5, "The session's state"). */
export function NeedsYou({ count, mark = true, wordClass }: NeedsYouProps): JSX.Element {
  return (
    <span data-needs-you className="flex min-w-0 items-center gap-1.5 font-medium text-fg">
      {mark && <StateMark state="waiting" />}
      <span className={cn('truncate', wordClass)}>{needsYouWords(count)}</span>
    </span>
  )
}
