import { paneId, paneRects, type Arrangement } from '@floti/core/types'
import type { MappedPanel } from '@floti/ui'

/** What the title bar names, from what holds it to what is on show. */
export interface OnShow {
  /** The group on show, by its name, or null. */
  group: string | null
  /** The session whose arrangement is on show, where that is no group's. */
  session: { name: string; project: string } | null
  /** The panel that fills the arrangement, by its name, or null. */
  zoomed: string | null
}

/** The parts of the path in the title bar. One called as the part after it is left out. */
export function titleParts({ group, session, zoomed }: OnShow): string[] {
  const parts = [...(group !== null ? [group] : session === null ? [] : [session.project, session.name]), ...(zoomed === null ? [] : [zoomed])]
  return parts.filter((part, at) => part !== '' && part.toLowerCase() !== parts[at + 1]?.toLowerCase())
}

/** Where each panel of an arrangement stands, for the small map of it. */
export function layoutMap({ tiled, floating, zoomed }: Arrangement): MappedPanel[] {
  const rects = paneRects(tiled)
  return [
    ...tiled.groups.flatMap(({ id, tabs: [ref] }) => {
      const at = rects.get(id)
      return ref === undefined || at === undefined ? [] : [{ at, zoomed: paneId(ref) === zoomed, floats: false }]
    }),
    ...floating.map(({ ref, at }) => ({ at, zoomed: paneId(ref) === zoomed, floats: true }))
  ]
}
