import { useState, type ReactNode } from 'react'
import type { PanelRef } from '@floti/core/types'
import type { PanelSubject } from '@floti/ui'
import type { OutPanel } from '../arrangements'
import type { PanelView } from './PanelArea'

/**
 * What every panel shows, with what stands in for one that is out in a window
 * while Floti cannot say what it shows, as when its computer is away: what it
 * was last called, and `bodyOf` it.
 */
export function useStandIns(
  views: ReadonlyMap<string, PanelView>,
  out: readonly OutPanel[],
  bodyOf: (ref: PanelRef) => ReactNode
): ReadonlyMap<string, PanelView> {
  /** By its words: what a panel is called is made anew with every render. */
  const [said, setSaid] = useState('{}')
  const last = JSON.parse(said) as Record<string, PanelSubject | undefined>
  const now = JSON.stringify(Object.fromEntries(out.map(({ id }) => [id, views.get(id)?.subject ?? last[id]])))
  if (now !== said) setSaid(now)

  const all = new Map(views)
  for (const { id, ref } of out) {
    const subject = last[id]
    if (!all.has(id) && subject !== undefined) all.set(id, { subject, body: bodyOf(ref) })
  }
  return all
}
