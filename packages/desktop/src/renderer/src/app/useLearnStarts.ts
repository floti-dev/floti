import { hostOf, type PaneLayout } from '@floti/core/types'
import { useEffect } from 'react'
import type { HostTerminals } from './host/terminals'
import { learnStarts } from './plainTerminals'
import { shellRuns, terminalShellKey } from './pterms'

/**
 * Tells each terminal's tab what it is saved by, once its host has listed the
 * terminal it shows. Every commit makes new layouts, so one that learns
 * nothing is not made: it would run this again for ever.
 */
export function useLearnStarts(
  held: readonly PaneLayout[],
  commitHeld: (op: (current: PaneLayout) => PaneLayout) => void,
  terminals: ReadonlyMap<string, HostTerminals>
): void {
  useEffect(() => {
    const learn = (current: PaneLayout): PaneLayout =>
      learnStarts(current, terminals, (ref) => shellRuns(terminalShellKey(ref.id), hostOf(ref)))
    if (held.some((layout) => learn(layout) !== layout)) commitHeld(learn)
  }, [commitHeld, held, terminals])
}
