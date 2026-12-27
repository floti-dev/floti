import { useState } from 'react'
import { isPanel, paneId, type PaneRef, type PanelRef } from '@floti/core/types'

const KEPT = 50

/** The panels that were in focus since the window opened, the latest first. */
export function useRecentPanels(front: PaneRef | null): readonly PanelRef[] {
  const [recent, setRecent] = useState<readonly PanelRef[]>([])
  if (front === null || !isPanel(front)) return recent
  const id = paneId(front)
  if (recent[0] !== undefined && paneId(recent[0]) === id) return recent
  const next = [front, ...recent.filter((ref) => paneId(ref) !== id)].slice(0, KEPT)
  // Adjusted while rendering: what is in front is the latest at once.
  setRecent(next)
  return next
}
