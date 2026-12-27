import { useEffect, useMemo } from 'react'
import { isPluginPageId, paneId, pluginPageId, type PanelRef } from '@floti/core/types'
import { disposeArtifactFrames } from '@floti/ui'
import { disposePluginFrames, pluginTabKey } from './pluginFrames'

/** The keys of the frames a panel shows. */
function frameKeys(ref: PanelRef): string[] {
  if (ref.kind === 'plugin') return [pluginTabKey(ref)]
  if (ref.kind === 'plugin-pages') return ref.pages.map((page) => pluginPageId(ref.plugin, page))
  return ref.kind === 'artifact' ? [paneId(ref)] : []
}

/**
 * Ends the frame of a plugin's panel, a page of its strip or an artifact, once
 * no arrangement holds it: closed, or replaced in the reused spot. Read off
 * the panels rather than said at each of those, so no way of leaving can leave
 * a page running with nowhere to be. One that is only not on show keeps its
 * page, parked (`pluginFrames.ts`, `artifactFrames.ts`).
 */
export function useHeldFrames(held: readonly PanelRef[]): void {
  const keys = useMemo(() => new Set(held.flatMap(frameKeys)), [held])
  useEffect(() => {
    disposePluginFrames((spec) => (spec.surface === 'tab' || isPluginPageId(spec.key)) && !keys.has(spec.key))
    disposeArtifactFrames((key) => !keys.has(key))
  }, [keys])
}
