import { useEffect, useMemo } from 'react'
import { isPluginPageId, openPluginPageIds, paneId, type PaneLayout } from '@floti/core/types'
import { disposeArtifactFrames } from '@floti/ui'
import { disposePluginFrames, pluginTabKey } from './pluginFrames'

/**
 * Ends the frame of a plugin tab, a page of a plugin's strip or an artifact,
 * once no arrangement holds it: closed, closed with its tab, or replaced as
 * the preview. Read off the arrangements rather than said at each of those, so
 * no way of leaving can leave a page running with nowhere to be. One that is
 * only not on show keeps its page, parked (`pluginFrames.ts`,
 * `artifactFrames.ts`).
 */
export function useHeldFrames(held: readonly PaneLayout[]): void {
  const keys = useMemo(
    () =>
      new Set(
        held.flatMap((layout) => [
          ...openPluginPageIds(layout),
          ...layout.groups.flatMap((group) => group.tabs.flatMap((ref) => (ref.kind === 'plugin' ? [pluginTabKey(ref)] : ref.kind === 'artifact' ? [paneId(ref)] : [])))
        ])
      ),
    [held]
  )
  useEffect(() => {
    disposePluginFrames((spec) => (spec.surface === 'tab' || isPluginPageId(spec.key)) && !keys.has(spec.key))
    disposeArtifactFrames((key) => !keys.has(key))
  }, [keys])
}
