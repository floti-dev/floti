import { useEffect, useRef } from 'react'
import { hostOf, paneId, type PanelRef } from '@floti/core/types'
import type { PageRef } from './arrangements'
import { disposeShell } from './pterms'

/**
 * Ends the shell on a project's page once its last panel goes, closed or with
 * something else opened in its spot, unless the page is over the arrangement.
 */
export function useProjectShells(held: readonly PanelRef[], page: PageRef | null): void {
  const before = useRef<readonly PanelRef[]>([])
  useEffect(() => {
    const now = held.filter((ref) => ref.kind === 'project')
    const kept = new Set([...now, ...(page === null ? [] : [page])].map(paneId))
    for (const ref of before.current) {
      if (ref.kind === 'project' && !kept.has(paneId(ref))) void disposeShell(ref.path, hostOf(ref))
    }
    before.current = now
  }, [held, page])
}
