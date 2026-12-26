import { hostOf, type PaneLayout } from '@floti/core/types'
import { useEffect } from 'react'
import type { HostTerminals } from './host/terminals'
import { learnStarts } from './plainTerminals'
import { shellRuns, terminalShellKey } from './pterms'

/**
 * Tells each terminal's tab what it is saved by, once its host has listed the
 * terminal it shows. Every commit makes a new `open`, so one that learns
 * nothing is not made: it would run this again for ever.
 */
export function useLearnStarts(
  open: PaneLayout,
  commit: (op: (current: PaneLayout) => PaneLayout) => void,
  terminals: ReadonlyMap<string, HostTerminals>
): void {
  useEffect(() => {
    const learn = (current: PaneLayout): PaneLayout =>
      learnStarts(current, terminals, (ref) => shellRuns(terminalShellKey(ref.id), hostOf(ref)))
    if (learn(open) !== open) commit(learn)
  }, [commit, open, terminals])
}
