import { LOCAL_HOST_KEY } from '../hosts'
import { hasRunningParent, isFailedCommand, tabHolder, type FamilyMember, type FamilyPress } from './family'
import {
  PLAIN_FAMILY,
  closeChild,
  isPlainFamily,
  isPutAway,
  reopenChild,
  seeChild,
  shrinkChild,
  showChild,
  uncloseChild,
  type FamilyState
} from './familyState'
import {
  activateTab,
  familiesHere,
  findTab,
  groupById,
  isSessionOn,
  moveTab,
  openTab,
  paneId,
  sessionRef,
  sessionTabIds,
  type FamilyRoomOf,
  type PaneLayout
} from './panes'

/**
 * The family view's arrangement as operations on a layout. Each takes the
 * layout and returns one, the very same layout when nothing changed, and none
 * adds a tab or a pane: a parent's children are drawn inside its tab, and the
 * arrangement is kept in `PaneLayout.families` with the panes, per device.
 */

/** The arrangement of the parent whose tab is `tab`: a plain family when nobody arranged it. */
export function familyOf(layout: PaneLayout, tab: string): FamilyState {
  return layout.families[tab] ?? PLAIN_FAMILY
}

/**
 * The layout with `tab`'s arrangement changed by `change`. Left alone for a
 * tab the layout does not have, and an arrangement that comes to say nothing a
 * plain family does not is removed rather than kept.
 */
export function arrangeFamily(
  layout: PaneLayout,
  tab: string,
  change: (state: FamilyState) => FamilyState
): PaneLayout {
  if (findTab(layout, tab) === null) return layout
  const before = familyOf(layout, tab)
  const after = change(before)
  if (after === before) return layout
  const others = Object.entries(layout.families).filter(([key]) => key !== tab)
  const families = Object.fromEntries(isPlainFamily(after) ? others : [...others, [tab, after]])
  return { ...layout, families }
}

/** A card's header pressed: the child shrinks to a header. */
export function shrinkFamilyChild(layout: PaneLayout, tab: string, child: FamilyMember): PaneLayout {
  return arrangeFamily(layout, tab, (state) => shrinkChild(state, child))
}

/**
 * Close pressed on a running child's card or on an ended child: it leaves the
 * family view, and its row in the Sessions tree stays. A running one keeps
 * running and is shown by its chip in the parent's crumb (`crumbChildren`).
 */
export function closeFamilyChild(layout: PaneLayout, tab: string, id: number): PaneLayout {
  return arrangeFamily(layout, tab, (state) => closeChild(state, id))
}

/**
 * The peek's Open on a running child out of parent tab `tab`'s family view: it
 * is in the view, where it was if it had been there (`reopenChild`), and the
 * parent's tab comes to the front with it.
 */
export function showClosedFamilyChild(layout: PaneLayout, tab: string, child: FamilyMember): PaneLayout {
  if (findTab(layout, tab) === null) return layout
  return activateTab(arrangeFamily(layout, tab, (state) => reopenChild(state, child)), tab)
}

/**
 * The peek of session `id` on `host` closed: when it is a failed command, the
 * user has seen how it ended, and its chip goes from the crumb that holds it.
 * Any other session leaves the layout as it is.
 */
export function closeFamilyPeek<T extends FamilyMember>(
  layout: PaneLayout,
  sessions: readonly T[],
  host: string,
  id: number
): PaneLayout {
  const byId = new Map(sessions.map((session) => [session.id, session]))
  const child = byId.get(id)
  if (child === undefined || !isFailedCommand(child)) return layout
  const holder = tabHolder(byId, id, sessionTabIds(layout, host))
  return holder === null
    ? layout
    : arrangeFamily(layout, paneId(sessionRef(holder, host)), (state) => seeChild(state, id))
}

/**
 * The `paneId` of the parent tab whose family view running child `id` on
 * `host` is put out of and can be opened into, or null: it has no tab of its
 * own here, the tab that holds it (`tabHolder`) has it put away (`isPutAway`),
 * and that tab draws a family view for it to be in.
 */
export function closedChildTab<T extends FamilyMember>(
  layout: PaneLayout,
  sessions: readonly T[],
  host: string,
  id: number,
  scope: Omit<FamilyPressScope, 'capacityOf'>
): string | null {
  const tabbed = sessionTabIds(layout, host)
  if (tabbed.has(id)) return null
  const byId = new Map(sessions.map((session) => [session.id, session]))
  const child = byId.get(id)
  if (child === undefined) return null
  const holder = tabHolder(byId, id, tabbed)
  if (holder === null) return null
  const tab = paneId(sessionRef(holder, host))
  return drawsFamily(scope, tab) && isPutAway(child, familyOf(layout, tab), scope.commandCards) ? tab : null
}

/**
 * The layout with session `id` on `host` closed out of no family view here:
 * Close tab, keep running on a child's own tab puts it back in its parent's
 * family view, whether or not it had been closed out of it before. A command
 * goes back to its card only where it had one, and to its chip otherwise.
 */
export function reopenFamilyChild(layout: PaneLayout, host: string, id: number): PaneLayout {
  let next = layout
  for (const [tab, state] of Object.entries(layout.families)) {
    if (!state.closed.includes(id)) continue
    const at = findTab(layout, tab)
    const ref = at === null ? undefined : groupById(layout, at.group)?.tabs[at.index]
    if (ref === undefined || !isSessionOn(ref, host)) continue
    next = arrangeFamily(next, tab, (each) => uncloseChild(each, id))
  }
  return next
}

/**
 * A header pressed: the child shows as a card, and the last card shrinks in
 * its place when every card place is taken (`showChild`).
 */
export function showFamilyChild<T extends FamilyMember>(
  layout: PaneLayout,
  tab: string,
  children: readonly T[],
  capacity: number | null,
  id: number,
  commandCards: boolean
): PaneLayout {
  return arrangeFamily(layout, tab, (state) => showChild(state, children, capacity, id, commandCards))
}

/**
 * Open as tab on a card: the child gets a tab in the pane strip its parent's
 * tab is in, in front, and that pane takes the focus. It leaves the family view
 * on this device by having a tab (`familiesHere` holds no child that has one),
 * and Close tab, keep running puts it back.
 *
 * The tab goes after the parent's and after any tab of the parent's other
 * children that already follows it (`siblings`), so the children of a parent
 * stay together behind it in the order they were opened. The layout is
 * returned unchanged when the parent's tab is not here, and the child's own
 * tab, if it already has one, is only brought forward.
 */
export function openFamilyChildAsTab(
  layout: PaneLayout,
  tab: string,
  child: { id: number; host?: string },
  siblings: ReadonlySet<number> = new Set()
): PaneLayout {
  const host = child.host ?? LOCAL_HOST_KEY
  const ref = sessionRef(child.id, host)
  const childTab = paneId(ref)
  if (findTab(layout, childTab) !== null) return activateTab(layout, childTab)
  const at = findTab(layout, tab)
  if (at === null) return layout

  const group = groupById(layout, at.group)!
  let index = at.index + 1
  while (index < group.tabs.length) {
    const next = group.tabs[index]!
    if (!isSessionOn(next, host) || !siblings.has(next.id)) break
    index += 1
  }
  const opened = openTab(layout, ref, group.id)
  return activateTab(moveTab(opened, childTab, group.id, index), childTab)
}

/** What a press on a session's row needs to know of this device's family view. */
export interface FamilyPressScope {
  /** Whether this device shows children in their parent's tab. */
  enabled: boolean
  /** How many cards the parent tab `tab` has room for, or null when it has not been measured. */
  capacityOf: (tab: string) => number | null
  /**
   * Whether the pane of parent tab `tab` has room for its family view; true
   * for a pane that has not been measured. Left out, every pane has room.
   */
  roomOf?: FamilyRoomOf
  /** Whether commands have cards without being opened (`AppSettings.showCommandsInParentTab`). */
  commandCards: boolean
}

/** Whether the parent tab `tab` draws the family view: this device shows one and its pane has room. */
export function drawsFamily(scope: Pick<FamilyPressScope, 'enabled' | 'roomOf'>, tab: string): boolean {
  return scope.enabled && (scope.roomOf?.(tab) ?? true)
}

/**
 * A press on a session's row in the Sessions tree: where it goes, and the
 * layout that goes with it.
 *
 * A session with a tab here is brought forward, the layout unchanged. A child
 * with no tab whose parent's tab is here comes with that tab to the front,
 * and while the family view is on and its pane has room for it, it shows as a
 * card in it, the last card shrinking in its place when it was a header; no
 * tab is added.
 *
 * A child of a running parent that is on screen nowhere here is `peek`, the
 * layout unchanged, whether it is running or ended: its parent's tab is not open
 * here, or that tab's pane has no room for the family view, or this device does
 * not show children in their parent's tab. So is a running child out of the
 * family view, closed or a command never opened: its peek's Open puts it there
 * (`showClosedFamilyChild`). Anything else is `open`, which is the one press that gives a session a tab, and the
 * caller opens it as any running session not open here is.
 */
export function pressSessionRow<T extends FamilyMember>(
  layout: PaneLayout,
  sessions: readonly T[],
  id: number,
  host: string,
  scope: FamilyPressScope
): { layout: PaneLayout; press: FamilyPress } {
  const tabbed = sessionTabIds(layout, host)
  if (tabbed.has(id)) return { layout, press: { to: 'own-tab', id } }
  const byId = new Map(sessions.map((session) => [session.id, session]))
  const holder = tabHolder(byId, id, tabbed)
  if (holder === null) {
    return { layout, press: { to: hasRunningParent(byId, id) ? 'peek' : 'open', id } }
  }

  const tab = paneId(sessionRef(holder, host))
  const press: FamilyPress = { to: 'parent-tab', id: holder }
  const child = byId.get(id)
  if (
    !drawsFamily(scope, tab) ||
    (child !== undefined && isPutAway(child, familyOf(layout, tab), scope.commandCards))
  ) {
    return { layout, press: { to: 'peek', id } }
  }
  const family = familiesHere(layout, sessions, host).get(holder) ?? []
  const shown = showFamilyChild(layout, tab, family, scope.capacityOf(tab), id, scope.commandCards)
  return { layout: activateTab(shown, tab), press }
}
