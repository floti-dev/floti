import { drawnPanels, focusedPanel, marksOf, paneId, tabsOf, type Arrangement, type PanelRef, type SessionRef } from '@floti/core/types'
import type { PanelSubject, PanelTabRow, StripPanel } from '@floti/ui'
import type { OutPanel } from '../arrangements'
import type { PanelView } from './PanelArea'

/** Where a panel is drawn: in an arrangement, or in a window of its own. */
export interface DrawnAt {
  /** The arrangement it belongs to. */
  arrangement: Arrangement
  /** Changes that arrangement. */
  commit: (op: (arrangement: Arrangement) => Arrangement) => void
  /** The session it was opened for. */
  maker: SessionRef | null
  focused: boolean
  /** Nothing is drawn beside it. */
  alone: boolean
  /** It is in a window of its own. */
  isOut: boolean
}

export type ViewOf = (ref: PanelRef, at: DrawnAt) => PanelView | null

export interface PanelViewsFrom {
  /** The arrangement on show, or null while a page stands over it. */
  onShow: Arrangement | null
  out: readonly OutPanel[]
  /** The panel whose own window somebody is in. */
  inFront: string | null
  arrangementAt: (key: string) => Arrangement
  commit: DrawnAt['commit']
  commitAt: (key: string, op: (arrangement: Arrangement) => Arrangement) => void
  viewOf: ViewOf
  trailOf: (ref: PanelRef, at: DrawnAt) => PanelView['trail']
  /** What a tab is called, or undefined while the window cannot say. */
  subjectOf: (ref: PanelRef, maker: SessionRef | null) => PanelSubject | undefined
  /** Brings a tab in front. The keyboard follows it, unless it `stays` among the tabs. */
  onShowTab: (ref: PanelRef, at: DrawnAt, stays: boolean) => void
  onCloseTab: (id: string, at: DrawnAt) => void
}

/**
 * What every panel shows that is drawn somewhere, by its `paneId`. One that is
 * out in a window is drawn there, whatever the arrangement on show has.
 */
export function panelViews({ onShow, out, inFront, arrangementAt, commit, commitAt, viewOf, trailOf, subjectOf, onShowTab, onCloseTab }: PanelViewsFrom): ReadonlyMap<string, PanelView> {
  const views = new Map<string, PanelView>()
  const tabsIn = (front: string, at: DrawnAt): PanelView['tabs'] => {
    const refs = tabsOf(at.arrangement, front)
    if (refs.length < 2) return undefined
    const tabs = refs.flatMap((ref) => {
      const id = paneId(ref)
      const { maker, spot } = marksOf(at.arrangement, id)
      const subject = subjectOf(ref, maker)
      return subject === undefined ? [] : [{ id, subject, replacedNext: spot }]
    })
    return { tabs, front, onShow: (id, stays) => {
        const ref = refs.find((each) => paneId(each) === id)
        if (ref !== undefined) onShowTab(ref, at, stays)
      }, onClose: (id) => onCloseTab(id, at) }
  }
  const add = (ref: PanelRef, at: Omit<DrawnAt, 'maker'>): void => {
    const id = paneId(ref)
    const drawn = { ...at, maker: marksOf(at.arrangement, id).maker }
    const view = viewOf(ref, drawn)
    if (view !== null) views.set(id, { ...view, trail: trailOf(ref, drawn), tabs: tabsIn(id, drawn) })
  }
  for (const { id, ref, key } of out) {
    add(ref, { arrangement: arrangementAt(key), commit: (op) => commitAt(key, op), focused: id === inFront, alone: true, isOut: true })
  }
  if (onShow === null) return views
  const focused = focusedPanel(onShow)
  const alone = drawnPanels(onShow).length === 1
  for (const ref of drawnPanels(onShow)) {
    const id = paneId(ref)
    if (out.some((panel) => panel.id === id)) continue
    add(ref, { arrangement: onShow, commit, focused: focused !== null && paneId(focused) === id, alone, isOut: false })
  }
  return views
}

/** The minimized panels as the strip has them, the latest last. */
export function minimizedPanels(arrangement: Arrangement, commit: DrawnAt['commit'], viewOf: ViewOf): StripPanel[] {
  return arrangement.aside.toReversed().flatMap((ref) => {
    const id = paneId(ref)
    const view = viewOf(ref, { arrangement, commit, maker: marksOf(arrangement, id).maker, focused: false, alone: false, isOut: false })
    return view === null ? [] : [{ id, subject: view.subject, menu: view.menu, onRename: view.onRename }]
  })
}

/** The tab `step` on from the one in front, round past either end. */
export const tabToward = ({ tabs, front }: Pick<PanelTabRow, 'tabs' | 'front'>, step: 1 | -1): string =>
  tabs[(tabs.findIndex(({ id }) => id === front) + step + tabs.length) % tabs.length]!.id

/** The panels of an arrangement that is on show and has none to draw: each is in a window of its own. */
export const allOut = (arrangement: Arrangement): readonly PanelRef[] =>
  drawnPanels(arrangement).length > 0 ? [] : arrangement.floating.map(({ ref }) => ref)
