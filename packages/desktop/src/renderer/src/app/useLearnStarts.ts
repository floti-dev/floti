import { hostOf, refreshPanels, type Arrangement, type PanelRef } from '@floti/core/types'
import { useEffect } from 'react'
import type { HostTerminals } from './host/terminals'
import { learnStart, terminalPanels } from './plainTerminals'
import { shellRuns, terminalShellKey } from './pterms'

/**
 * Tells each terminal's panel what it is saved by, once its host has listed
 * the terminal it shows. Nothing is changed when none learns anything: a
 * change makes `held` anew, which would run this again for ever.
 */
export function useLearnStarts(
  held: readonly PanelRef[],
  commitHeld: (op: (current: Arrangement) => Arrangement) => void,
  terminals: ReadonlyMap<string, HostTerminals>
): void {
  useEffect(() => {
    const learn = (ref: PanelRef): PanelRef =>
      ref.kind === 'terminal' ? learnStart(ref, terminals, (each) => shellRuns(terminalShellKey(each.id), hostOf(each))) : ref
    if (terminalPanels(held).some((ref) => learn(ref) !== ref)) commitHeld((current) => refreshPanels(current, learn))
  }, [commitHeld, held, terminals])
}
