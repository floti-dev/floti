import { LOCAL_HOST_KEY } from '../hosts'
import type { WorkspaceTab } from '../types'
import { pluginPagesId, pluginTabId } from '../plugins/tabs'

/**
 * The panes in the window and the tabs in each, as data.
 *
 * Panes are **groups** - each an island with its own strip of tabs, one of
 * them in front - arranged by a tree of **splits**, the way VS Code arranges
 * editor groups. A split lays its children side by side (`row`) or one above
 * the other (`column`), each taking a share of its room, and a child is a group
 * or a split across the other axis. One group is **focused**: the one a new tab
 * opens into. Any kind of tab may sit in any group.
 *
 * A group is named by an `id` that stays its own for as long as it exists,
 * never by where it is. A launch that resolves after the panes were rearranged
 * still lands in the pane that asked for it, and a pane that moves is the same
 * pane. `groups` lists them in **reading order** - depth first through the
 * tree, so left to right and top to bottom within each split - which is the
 * order the keyboard walks and the panes are named in.
 *
 * Pure and browser-safe, so the renderer imports it through `@floti/core/types`
 * and every rule about where a tab lands is tested here rather than discovered
 * in a window. Every operation takes a layout and returns one, normalised: no
 * empty group survives beside a group with tabs in it, no split holds fewer
 * than two children or a child split across its own axis, a split's shares are
 * positive and sum to one, every group's `activeId` names a tab that is in it,
 * and `focused` names a group that exists.
 */

/**
 * Anything a pane can show.
 *
 * `WorkspaceTab` is what reopens on its own at the next start. A session is a
 * process `before-quit` ends, a web page is a `WebContentsView` it
 * destroys, a terminal tab is a shell that its host may keep, and the restore
 * offer is one start's question about the last.
 *
 * A web page's `page` is its number in the desktop's main process, which means
 * nothing to the next run. Without one it is what says why there is no browser.
 *
 * A terminal tab's `id` is the window's own name for it, never a pty's: the
 * shell behind it is opened once the tab has somewhere to draw it, and `pterm`
 * names it from then on.
 */
export type PaneRef =
  | WorkspaceTab
  | { kind: 'browser'; page?: number }
  | SessionRef
  | TerminalRef
  | AgentDraftRef
  | ConversationRef
  | ArtifactsRef
  | ArtifactRef
  | FilesRef
  | { kind: 'restore' }

/**
 * A conversation from History, read-only: the conversation by its id, on the
 * host by its id, absent for this PC's, named by its title, opened at a
 * message (`at`, by its id) with Find holding what was searched for (`find`).
 * Never written down: History opens it again in a keystroke.
 */
export interface ConversationRef {
  kind: 'conversation'
  sessionId: string
  title: string
  /** The folder it ran in, which Show in Explorer opens. */
  project: string
  /** The agent it was started as, which Resume composes again. */
  agent?: string
  /** The backend that recorded it, by the host's id, which names who speaks its agent turns. */
  backend?: string
  host?: string
  at?: string
  find?: string
}

/** Every artifact, on every host: the pages agents made. */
export interface ArtifactsRef {
  kind: 'artifacts'
}

/** One artifact by its id on its host, the host by its id, absent for this PC's. Which version it shows is the window's. */
export interface ArtifactRef {
  kind: 'artifact'
  artifact: string
  host?: string
}

/** A project's folder tree (`root`) on its host, the host by its id, absent for this PC's. */
export interface FilesRef {
  kind: 'files'
  root: string
  host?: string
}

/**
 * An artifact's panel, or the one of them all, as it is stored: under a kind
 * every earlier build accepts and opens nothing for. One it did not know would
 * have it refuse the whole layout. `on` is the artifact's host, as `host` is
 * refused on that kind.
 */
export type StoredArtifact =
  | { kind: 'content'; shows: 'artifacts' }
  | { kind: 'content'; shows: 'artifact'; artifact: string; on?: string }

/** A project's folder tree as it is stored, under the same kind and for the same reason: `files` is its folder. */
export interface StoredFiles {
  kind: 'content'
  files: string
  on?: string
}

/**
 * A new agent's page, not written yet: blank, or a copy of `copyOf`, on the
 * host by its id, absent for this PC's. `id` is the window's own name for it.
 * Never written down: nothing is in the folder until it is saved, when its
 * tab becomes the agent's own (`replaceTab`).
 */
export interface AgentDraftRef {
  kind: 'agent-draft'
  id: number
  copyOf: string | null
  host?: string
}

/**
 * A terminal tab: a plain shell in `path`, on the host by its id in the
 * `hosts` setting, absent for this PC's. `pterm` is the host's own id of the
 * terminal it shows, absent until it has one, and `startedAtMs` when that
 * started, absent until the host has said it. The two together name a terminal:
 * a host that starts anew uses its ids again. Written down once it has both: a
 * host that kept it running shows it in its tab again at the next start.
 */
export interface TerminalRef {
  kind: 'terminal'
  id: number
  path: string
  pterm?: number
  startedAtMs?: number
  host?: string
}

/**
 * A session's tab: its row id on its host, and the host by its id in the
 * `hosts` setting, absent for this PC's (`LOCAL_HOST_KEY`). Row ids are each
 * host's own, so a session on another host is told from this PC's by its host
 * and never by its number alone.
 */
export interface SessionRef {
  kind: 'session'
  id: number
  host?: string
}

/**
 * A tab as `AppSettings.paneLayout` writes it down: every `WorkspaceTab`,
 * every session by its host and row id, and every terminal by its host's id.
 *
 * A session is written down so that a crash can put its conversation back
 * where it was (`placeRestored`). It never reopens by itself: the next start
 * hosts no session with that id, so `reconcile` drops the tab before it is
 * drawn. The browser is not written down at all, because nothing could put
 * the pages it was showing back.
 */
export type SavedPane = WorkspaceTab | SessionRef | TerminalRef | StoredArtifact | StoredFiles

/** A tab that is written down, as the window holds it. */
export type KeptPane = Exclude<SavedPane, StoredArtifact | StoredFiles> | ArtifactsRef | ArtifactRef | FilesRef

/** A tab as it is written down. */
export const storedPane = (ref: KeptPane): SavedPane => {
  if (ref.kind === 'artifacts') return { kind: 'content', shows: 'artifacts' }
  if (ref.kind === 'files') return { kind: 'content', files: ref.root, ...(ref.host === undefined ? {} : { on: ref.host }) }
  if (ref.kind !== 'artifact') return ref
  const { artifact, host } = ref
  return { kind: 'content', shows: 'artifact', artifact, ...(host === undefined ? {} : { on: host }) }
}

/** What a stored tab opens, or nothing for a kind that opens nothing now. */
export const reopenedPanes = (pane: SavedPane): KeptPane[] => {
  if (pane.kind !== 'content') return RETIRED_TAB_KINDS.has(pane.kind) ? [] : [pane]
  const host = 'on' in pane && typeof pane.on === 'string' ? { host: pane.on } : {}
  if ('files' in pane) return [{ kind: 'files', root: pane.files, ...host }]
  if (pane.shows === 'artifacts') return [{ kind: 'artifacts' }]
  // Layouts of older builds hold this kind with neither.
  if (pane.shows !== 'artifact' || typeof pane.artifact !== 'string') return []
  return [{ kind: 'artifact', artifact: pane.artifact, ...host }]
}

/** The tab kinds that belong to one host and carry `host` when it is not this PC. */
type HostedRef = Extract<PaneRef, { host?: string }>

/** The host a tab belongs to: its `host`, or this PC's (`LOCAL_HOST_KEY`) for a tab with none. */
export function hostOf(ref: PaneRef): string {
  const host = (ref as Partial<HostedRef>).host
  return host === undefined ? LOCAL_HOST_KEY : host
}

/** A session's tab on `host`, carrying the host only when it is not this PC. */
export function sessionRef(id: number, host: string = LOCAL_HOST_KEY): SessionRef {
  return host === LOCAL_HOST_KEY ? { kind: 'session', id } : { kind: 'session', id, host }
}

/** Whether `ref` is the tab of a session on `host`. */
export function isSessionOn<T extends PaneRef>(ref: T, host: string): ref is Extract<T, { kind: 'session' }> {
  return ref.kind === 'session' && hostOf(ref) === host
}

/** Side by side (`row`) or one above the other (`column`). */
export type PaneAxis = 'row' | 'column'

/** A side of a pane - where a tab dropped at its edge opens a new one. */
export type PaneEdge = 'left' | 'right' | 'top' | 'bottom'

export interface PaneGroup {
  /** Its own for as long as it exists. See the file comment. */
  readonly id: number
  readonly tabs: readonly PaneRef[]
  /** Which tab is in front. Null only for an empty group. */
  readonly activeId: string | null
}

/** A place in the tree, holding the group with this id. */
export interface PaneLeaf {
  readonly group: number
}

export interface PaneSplit {
  readonly axis: PaneAxis
  readonly children: readonly PaneNode[]
  /** Each child's share of the split's room, in the children's order. */
  readonly sizes: readonly number[]
}

export type PaneNode = PaneLeaf | PaneSplit

export function isSplit(node: PaneNode): node is PaneSplit {
  return 'axis' in node
}

export interface PaneLayout {
  readonly root: PaneNode
  /** Every group, in reading order. */
  readonly groups: readonly PaneGroup[]
  /** The id of the group a new tab opens into, and whose front tab the keyboard means. */
  readonly focused: number
  /**
   * The id the next group opened takes. Never handed out twice in a layout's
   * life, so an id held across an `await` cannot come to mean another pane.
   */
  readonly nextId: number
}

/** One group as `AppSettings.paneLayout` stores it. See `SavedPane`. */
export interface SavedPaneGroup {
  panes: SavedPane[]
  activeId: string | null
}

export interface SavedPaneSplit {
  axis: PaneAxis
  children: SavedPaneNode[]
  sizes: number[]
}

export type SavedPaneNode = SavedPaneGroup | SavedPaneSplit

export function isSavedSplit(node: SavedPaneNode): node is SavedPaneSplit {
  return 'axis' in node
}

/**
 * The layout as `AppSettings.paneLayout` keeps it: the tree, with each group's
 * persistable tabs in its leaf, and the focused group by its place in reading
 * order. Ids are not written down - they are one run's names for its panes.
 */
export interface SavedPaneLayout {
  root: SavedPaneNode
  focused: number
}

/** The window with nothing open: one group, empty, focused. */
export const EMPTY_LAYOUT: PaneLayout = {
  root: { group: 1 },
  groups: [{ id: 1, tabs: [], activeId: null }],
  focused: 1,
  nextId: 2
}

/**
 * A tab's identity, compared and never taken apart again.
 *
 * A Windows path can contain a `#` and a `:`, so this string is an identity and
 * not a record; whatever needs the path or the number reads them off the ref.
 * `session:<id>` is the shape the drivers locate session tabs by.
 *
 * A tab of this PC's has the id it always had. A tab of another host's has
 * that id behind `host:<host id, URI-encoded>/`, so two hosts' sessions with
 * the same number, or two hosts' folders with the same path, are two tabs, and
 * nothing that reads a `session:` id as this PC's mistakes another host's for
 * it. No tab of this PC's starts with `host:`, and the encoded host holds no
 * `/`, so the two forms never meet.
 */
export function paneId(ref: PaneRef): string {
  const id = hostlessPaneId(ref)
  const host = hostOf(ref)
  return host === LOCAL_HOST_KEY ? id : `host:${encodeURIComponent(host)}/${id}`
}

/** A tab's id as this PC's own tab of the same kind would have it. */
function hostlessPaneId(ref: PaneRef): string {
  switch (ref.kind) {
    case 'project':
      return `project:${ref.path}`
    case 'session':
      return `session:${String(ref.id)}`
    case 'terminal':
      return `terminal:${String(ref.id)}`
    case 'file':
      return `file:${ref.path}`
    case 'agent':
      return `agent:${ref.name}`
    case 'agent-draft':
      return `agent-draft:${String(ref.id)}`
    case 'conversation':
      return `conversation:${ref.sessionId.toLowerCase()}`
    case 'artifact':
      return `artifact:${ref.artifact}`
    case 'files':
      return `files:${ref.root}`
    case 'plugin':
      return pluginTabId(ref.plugin, ref.tab, ref.params)
    case 'plugin-pages':
      // One per plugin, whichever pages it holds.
      return pluginPagesId(ref.plugin)
    case 'browser':
      return ref.page === undefined ? 'browser' : `browser:${String(ref.page)}`
    default:
      // settings, artifacts: one of each, so
      // the kind is the identity.
      return ref.kind
  }
}

export type FileRef = Extract<PaneRef, { kind: 'file' }>

/** Whether a tab is written down across a restart. See `SavedPane`. */
export function isPersistable(ref: PaneRef): ref is KeptPane {
  return (
    ref.kind !== 'browser' &&
    !(ref.kind === 'terminal' && (ref.pterm === undefined || ref.startedAtMs === undefined)) &&
    ref.kind !== 'restore' &&
    ref.kind !== 'agent-draft' &&
    ref.kind !== 'conversation'
  )
}

/** The tab in front of a group: its `activeId`, or the last tab if that is gone. */
export function activeRef(group: PaneGroup): PaneRef | null {
  if (group.activeId !== null) {
    const found = group.tabs.find((ref) => paneId(ref) === group.activeId)
    if (found) return found
  }
  return group.tabs.at(-1) ?? null
}

/** The group with this id, if there is one. */
export function groupById(layout: PaneLayout, id: number): PaneGroup | undefined {
  return layout.groups.find((group) => group.id === id)
}

/** The focused group - always one, because `focused` names a group that exists. */
export function focusedGroup(layout: PaneLayout): PaneGroup {
  return groupById(layout, layout.focused) ?? layout.groups[0]!
}

/** Where a tab is - its group's id and its place in the strip - or null if no group holds it. */
export function findTab(layout: PaneLayout, id: string): { group: number; index: number } | null {
  for (const group of layout.groups) {
    const index = group.tabs.findIndex((ref) => paneId(ref) === id)
    if (index >= 0) return { group: group.id, index }
  }
  return null
}

// ---------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------

function leafIds(node: PaneNode): number[] {
  return isSplit(node) ? node.children.flatMap(leafIds) : [node.group]
}

/**
 * A split's shares as they are kept: each positive and finite, summing to one.
 *
 * Rescaled only when they do not already sum to one, so normalising a
 * normalised layout changes nothing. That is not tidiness: the saved layout is
 * compared as JSON against what is stored, and a share that drifted in its
 * last bit on every pass would rewrite the setting forever.
 */
function shares(sizes: readonly number[], count: number): number[] {
  const usable = sizes.length === count && sizes.every((size) => Number.isFinite(size) && size > 0)
  const raw = usable ? [...sizes] : Array.from({ length: count }, () => 1)
  const sum = raw.reduce((total, size) => total + size, 0)
  return Math.abs(sum - 1) < 1e-9 ? raw : raw.map((size) => size / sum)
}

/**
 * The tree holding only the groups in `keep`.
 *
 * A child that goes gives its share to the sibling before it, or to the one
 * after it when it was first, so the pane beside it grows into the room - and
 * `closeGroup` hands a pane's tabs to the same side its room goes to. A split
 * left with one child is that child, and a child split across its parent's
 * own axis is folded into the parent with its shares scaled to the room it
 * had, so a row of three is one split of three and not a split of a split.
 */
function prune(node: PaneNode, keep: ReadonlySet<number>): PaneNode | null {
  if (!isSplit(node)) return keep.has(node.group) ? node : null
  const given = shares(node.sizes, node.children.length)
  const children: PaneNode[] = []
  const sizes: number[] = []
  let carried = 0
  node.children.forEach((child, index) => {
    const share = given[index]!
    const kept = prune(child, keep)
    if (kept === null) {
      if (sizes.length > 0) sizes[sizes.length - 1] = sizes[sizes.length - 1]! + share
      else carried += share
      return
    }
    const room = share + carried
    carried = 0
    if (isSplit(kept) && kept.axis === node.axis) {
      kept.children.forEach((inner, at) => {
        children.push(inner)
        sizes.push(room * kept.sizes[at]!)
      })
    } else {
      children.push(kept)
      sizes.push(room)
    }
  })
  if (children.length === 0) return null
  if (children.length === 1) return children[0]!
  return { axis: node.axis, children, sizes: shares(sizes, children.length) }
}

/** The tree with `leaf` on `edge` of group `target`, the two sharing the room the target had. */
function insertBeside(node: PaneNode, target: number, leaf: PaneLeaf, edge: PaneEdge): PaneNode {
  if (!isSplit(node)) {
    if (node.group !== target) return node
    const before = edge === 'left' || edge === 'top'
    return {
      axis: edge === 'left' || edge === 'right' ? 'row' : 'column',
      children: before ? [leaf, node] : [node, leaf],
      sizes: [0.5, 0.5]
    }
  }
  return { ...node, children: node.children.map((child) => insertBeside(child, target, leaf, edge)) }
}

/**
 * The focus once some groups have gone: where it was, or else the nearest
 * group before it in reading order that is still there, or else the first.
 */
function survivor(order: readonly number[], keep: ReadonlySet<number>, focused: number): number {
  if (keep.has(focused)) return focused
  for (let at = order.indexOf(focused) - 1; at >= 0; at -= 1) {
    if (keep.has(order[at]!)) return order[at]!
  }
  return order.find((id) => keep.has(id))!
}

/**
 * The one shape every operation returns.
 *
 * Empty groups are dropped - a group exists to hold tabs - except that the
 * window always has one, so an empty layout is one empty group rather than
 * none. A tab id that appears twice keeps its first place in reading order,
 * and the focus follows the group it was on, or `survivor` when that group
 * went. `nextId` is the least the next group opened takes.
 */
function normalize(
  root: PaneNode,
  groups: readonly PaneGroup[],
  focused: number,
  nextId: number
): PaneLayout {
  const byId = new Map(groups.map((group) => [group.id, group]))
  const placed = leafIds(root).filter((id) => byId.has(id))
  const next = Math.max(nextId, ...groups.map((group) => group.id + 1))

  // A group the tree does not place has nowhere to be drawn, and its tabs join
  // the last group that is placed rather than vanish. No operation here makes
  // one; this is the floor under a hand-edited setting.
  const stray = groups.filter((group) => !placed.includes(group.id)).flatMap((group) => group.tabs)
  if (placed.length === 0) {
    const id = groups[0]?.id ?? next
    return normalize(
      { group: id },
      [{ id, tabs: stray, activeId: groups[0]?.activeId ?? null }],
      id,
      next
    )
  }

  const seen = new Set<string>()
  const cleaned = new Map<number, PaneGroup>()
  placed.forEach((id, at) => {
    const group = byId.get(id)!
    const tabs = (at === placed.length - 1 ? [...group.tabs, ...stray] : group.tabs).filter((ref) => {
      const tab = paneId(ref)
      if (seen.has(tab)) return false
      seen.add(tab)
      return true
    })
    cleaned.set(id, { id, tabs, activeId: group.activeId })
  })

  const keep = new Set(placed.filter((id) => cleaned.get(id)!.tabs.length > 0))
  if (keep.size === 0) {
    const id = cleaned.has(focused) ? focused : placed[0]!
    return {
      root: { group: id },
      groups: [{ id, tabs: [], activeId: null }],
      focused: id,
      nextId: next
    }
  }

  const pruned = prune(root, keep)!
  return {
    root: pruned,
    groups: leafIds(pruned).map((id) => {
      const group = cleaned.get(id)!
      return { id, tabs: group.tabs, activeId: paneId(activeRef(group)!) }
    }),
    focused: survivor(placed, keep, focused),
    nextId: next
  }
}

/** The layout's groups with some of them replaced, matched by id. */
function replaced(layout: PaneLayout, ...changes: PaneGroup[]): PaneGroup[] {
  const byId = new Map(changes.map((group) => [group.id, group]))
  return layout.groups.map((group) => byId.get(group.id) ?? group)
}

// ---------------------------------------------------------------------------
// Where the panes are
// ---------------------------------------------------------------------------

/** A pane's place as a fraction of the whole arrangement. */
export interface PaneRect {
  x: number
  y: number
  width: number
  height: number
}

/**
 * Where each group sits in a unit square: shares only, no gutters. For the
 * questions about arrangement rather than pixels - which pane is beside which,
 * and whether one has the window's full width.
 */
export function paneRects(layout: PaneLayout): Map<number, PaneRect> {
  const out = new Map<number, PaneRect>()
  const place = (node: PaneNode, rect: PaneRect): void => {
    if (!isSplit(node)) {
      out.set(node.group, rect)
      return
    }
    let offset = 0
    node.children.forEach((child, index) => {
      const share = node.sizes[index]!
      place(
        child,
        node.axis === 'row'
          ? { x: rect.x + offset * rect.width, y: rect.y, width: share * rect.width, height: rect.height }
          : { x: rect.x, y: rect.y + offset * rect.height, width: rect.width, height: share * rect.height }
      )
      offset += share
    })
  }
  place(layout.root, { x: 0, y: 0, width: 1, height: 1 })
  return out
}

const EPSILON = 1e-6

function overlap(start: number, length: number, otherStart: number, otherLength: number): number {
  return Math.min(start + length, otherStart + otherLength) - Math.max(start, otherStart)
}

/**
 * The group across `edge` of group `id`: of those touching that side, the one
 * sharing the most of it, the first in reading order on a tie. Null at the
 * edge of the arrangement.
 */
export function neighbourAt(layout: PaneLayout, id: number, edge: PaneEdge): number | null {
  const rects = paneRects(layout)
  const me = rects.get(id)
  if (me === undefined) return null
  let best: number | null = null
  let most = EPSILON
  for (const group of layout.groups) {
    if (group.id === id) continue
    const other = rects.get(group.id)!
    const touching =
      edge === 'right'
        ? Math.abs(other.x - (me.x + me.width)) < EPSILON
        : edge === 'left'
          ? Math.abs(other.x + other.width - me.x) < EPSILON
          : edge === 'bottom'
            ? Math.abs(other.y - (me.y + me.height)) < EPSILON
            : Math.abs(other.y + other.height - me.y) < EPSILON
    if (!touching) continue
    const shared =
      edge === 'left' || edge === 'right'
        ? overlap(me.y, me.height, other.y, other.height)
        : overlap(me.x, me.width, other.x, other.width)
    if (shared > most + EPSILON) {
      best = group.id
      most = shared
    }
  }
  return best
}

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------

/**
 * The tab beside the one leaving, for a group whose front tab is closing.
 *
 * The one that slides into its place, which is the right-hand neighbour, and
 * the left-hand one when it was last. A fallback to the last tab - what a
 * stale `activeId` gets - would jump the strip's front to its far end every
 * time anything in the middle was closed.
 */
function neighbourOf(tabs: readonly PaneRef[], index: number): string | null {
  const next = tabs[index + 1] ?? tabs[index - 1]
  return next === undefined ? null : paneId(next)
}

/** A group with one of its tabs taken out, and its front moved on if that tab was it. */
function without(group: PaneGroup, index: number): PaneGroup {
  const id = paneId(group.tabs[index]!)
  return {
    id: group.id,
    tabs: group.tabs.filter((_, at) => at !== index),
    activeId: group.activeId === id ? neighbourOf(group.tabs, index) : group.activeId
  }
}

/**
 * Brings a tab to the front, opening it if no group has it.
 *
 * A tab already open anywhere is activated where it is rather than opened a
 * second time, which is what makes every "open this" in the app also a way
 * back to it. A new one lands in group `group`, the focused group unless told
 * otherwise, or the focused one when that group is gone.
 */
export function openTab(layout: PaneLayout, ref: PaneRef, group = layout.focused): PaneLayout {
  const id = paneId(ref)
  if (findTab(layout, id) !== null) return activateTab(layout, id)
  const target = groupById(layout, group) ?? focusedGroup(layout)
  return normalize(
    layout.root,
    replaced(layout, { id: target.id, tabs: [...target.tabs, ref], activeId: id }),
    target.id,
    layout.nextId
  )
}

/** Puts a tab in front of its group and focuses that group. */
export function activateTab(layout: PaneLayout, id: string): PaneLayout {
  const at = findTab(layout, id)
  if (at === null) return layout
  const group = groupById(layout, at.group)!
  if (group.activeId === id && layout.focused === at.group) return layout
  return normalize(layout.root, replaced(layout, { ...group, activeId: id }), at.group, layout.nextId)
}

/**
 * A plugin's tab, renamed in place: its page set a title of its own, or put
 * the manifest's back (null). A conversation's tab takes the name it was
 * given in History, and has no null to go back to. Nothing else about the
 * layout moves, so a tab naming itself is not a change of focus. Any other
 * tab is left as it is.
 */
export function retitleTab(layout: PaneLayout, id: string, title: string | null): PaneLayout {
  const at = findTab(layout, id)
  if (at === null) return layout
  const group = groupById(layout, at.group)!
  const ref = group.tabs[at.index]!
  let renamed: PaneRef
  if (ref.kind === 'plugin' && ref.title !== title) renamed = { ...ref, title }
  else if (ref.kind === 'conversation' && title !== null && ref.title !== title) renamed = { ...ref, title }
  else return layout
  const tabs = group.tabs.map((tab, index) => (index === at.index ? renamed : tab))
  return { ...layout, groups: layout.groups.map((other) => (other.id === group.id ? { ...other, tabs } : other)) }
}

/**
 * The tab `id` made into `ref` where it stands, in front if it was: a new
 * agent's page that was saved, or an agent renamed. When `ref` is a tab
 * already, the one `id` names closes instead and that one comes to the front.
 */
export function replaceTab(layout: PaneLayout, id: string, ref: PaneRef): PaneLayout {
  const at = findTab(layout, id)
  if (at === null) return layout
  const next = paneId(ref)
  if (next === id) return layout
  if (findTab(layout, next) !== null) return activateTab(closeTab(layout, id), next)
  const group = groupById(layout, at.group)!
  const tabs = group.tabs.map((tab, index) => (index === at.index ? ref : tab))
  const activeId = group.activeId === id ? next : group.activeId
  return { ...layout, groups: layout.groups.map((other) => (other.id === group.id ? { ...other, tabs, activeId } : other)) }
}

export function focusGroup(layout: PaneLayout, id: number): PaneLayout {
  if (id === layout.focused || groupById(layout, id) === undefined) return layout
  return { ...layout, focused: id }
}

export function closeTab(layout: PaneLayout, id: string): PaneLayout {
  const at = findTab(layout, id)
  if (at === null) return layout
  return normalize(
    layout.root,
    replaced(layout, without(groupById(layout, at.group)!, at.index)),
    layout.focused,
    layout.nextId
  )
}

/**
 * Moves a tab into a new group on `edge` of group `target` - a tab dropped at
 * a pane's edge. The new group takes half of the room the target had, on that
 * side, and the focus.
 *
 * A pane's only tab cannot be split off from that pane: the pane it left would
 * go, and the new one would stand exactly where it stood.
 */
export function splitWith(layout: PaneLayout, id: string, target: number, edge: PaneEdge): PaneLayout {
  const from = findTab(layout, id)
  if (from === null || groupById(layout, target) === undefined) return layout
  const source = groupById(layout, from.group)!
  if (from.group === target && source.tabs.length === 1) return layout
  const created = layout.nextId
  return normalize(
    insertBeside(layout.root, target, { group: created }, edge),
    [...replaced(layout, without(source, from.index)), { id: created, tabs: [source.tabs[from.index]!], activeId: id }],
    created,
    created + 1
  )
}

/**
 * The split at `path` - child indexes from the root - given new shares: a
 * divider let go. Left alone when the tree changed under the drag and `path`
 * no longer names a split of that many children.
 */
export function resizeSplit(layout: PaneLayout, path: readonly number[], sizes: readonly number[]): PaneLayout {
  const walk = (node: PaneNode, depth: number): PaneNode | null => {
    if (!isSplit(node)) return null
    if (depth === path.length) {
      return node.children.length === sizes.length ? { ...node, sizes: [...sizes] } : null
    }
    const at = path[depth]!
    const child = node.children[at]
    const changed = child === undefined ? null : walk(child, depth + 1)
    if (changed === null) return null
    return { ...node, children: node.children.map((current, index) => (index === at ? changed : current)) }
  }
  const root = walk(layout.root, 0)
  return root === null ? layout : normalize(root, layout.groups, layout.focused, layout.nextId)
}

/**
 * The layout as it can actually be drawn: tabs whose thing is gone are
 * dropped, and things that exist with no tab are given one.
 *
 * `keep` says whether a tab's thing still exists. `extra` is what must have a
 * tab whether or not anything placed it: those land in the focused group.
 */
export function reconcile(
  layout: PaneLayout,
  keep: (ref: PaneRef) => boolean,
  extra: readonly PaneRef[]
): PaneLayout {
  const groups = layout.groups.map((group) => ({ ...group, tabs: group.tabs.filter(keep) }))
  const present = new Set(groups.flatMap((group) => group.tabs.map(paneId)))
  const added: PaneRef[] = []
  for (const ref of extra) {
    const id = paneId(ref)
    if (present.has(id)) continue
    present.add(id)
    added.push(ref)
  }
  if (added.length > 0) {
    const into = Math.max(0, groups.findIndex((group) => group.id === layout.focused))
    const target = groups[into]!
    groups[into] = { ...target, tabs: [...target.tabs, ...added] }
  }
  return normalize(layout.root, groups, layout.focused, layout.nextId)
}

// ---------------------------------------------------------------------------
// Written down and read back
// ---------------------------------------------------------------------------

/**
 * What `AppSettings.paneLayout` keeps: the tree, with the persistable tabs in
 * their groups and which was in front. A group with nothing written down in it
 * - only the browser - is not written down either, and its room goes where it
 * would have gone had it closed. A group holding only sessions comes back
 * empty and disappears on an ordinary start, which is the honest restore of a
 * group whose every tab was a process that did not survive; after a crash,
 * `placeRestored` reads it to put them back.
 *
 * A front tab that is not written down is not written down as the front
 * either: naming it would restore nothing.
 */
export function toSaved(layout: PaneLayout): SavedPaneLayout {
  const written = new Map<number, KeptPaneGroup>(
    layout.groups.map((group) => {
      const panes = group.tabs.filter(isPersistable)
      const front = panes.find((ref) => paneId(ref) === group.activeId)
      return [group.id, { panes, activeId: front === undefined ? null : paneId(front) }]
    })
  )
  const keep = new Set([...written].flatMap(([id, group]) => (group.panes.length > 0 ? [id] : [])))
  const root = keep.size === 0 ? null : prune(layout.root, keep)
  if (root === null) return { root: { panes: [], activeId: null }, focused: 0 }

  const write = (node: PaneNode): SavedPaneNode =>
    isSplit(node)
      ? { axis: node.axis, children: node.children.map(write), sizes: [...node.sizes] }
      : storedGroup(written.get(node.group)!)
  const focus = survivor(leafIds(layout.root), keep, layout.focused)
  return {
    root: write(root),
    focused: leafIds(root).indexOf(focus),
  }
}

/** A saved group with its tabs as the window holds them. */
export interface KeptPaneGroup {
  panes: KeptPane[]
  activeId: string | null
}

const storedGroup = ({ panes, activeId }: KeptPaneGroup): SavedPaneGroup => ({ panes: panes.map(storedPane), activeId })
const readGroup = ({ panes, activeId }: SavedPaneGroup): KeptPaneGroup => ({ panes: panes.flatMap(reopenedPanes), activeId })

/** A saved layout's groups, in reading order. */
export function savedGroups(saved: SavedPaneLayout | null): KeptPaneGroup[] {
  if (saved === null) return []
  const walk = (node: SavedPaneNode): KeptPaneGroup[] =>
    isSavedSplit(node) ? node.children.flatMap(walk) : [readGroup(node)]
  return walk(saved.root)
}

/**
 * Tab kinds an older build wrote down that open nothing now. The content
 * viewer's tab went when it merged into Files, the pull request list and its
 * per-PR tabs went when pull requests became a plugin, Config's tab
 * went when its page did, the agent's own commands editing its config,
 * History's went when it became a palette (Ctrl+H), and the Sessions page
 * went when a session's Details took its place: a layout naming any of
 * them still loads, without them. `content` is also the kind an artifact's
 * panel and a project's Files are stored under (`StoredArtifact`, `StoredFiles`).
 */
export const RETIRED_TAB_KINDS: ReadonlySet<string> = new Set(['content', 'pulls', 'pr', 'config', 'history', 'sessions'])

/**
 * The saved layout as a live one, its groups numbered in reading order. A
 * saved `activeId` that names a tab no longer there falls to that group's last
 * tab, as a stale one always has, and a saved session is left for `reconcile`
 * to drop when nothing hosts it.
 */
export function fromSaved(saved: SavedPaneLayout | null): PaneLayout {
  if (saved === null) return EMPTY_LAYOUT
  const groups: PaneGroup[] = []
  const read = (node: SavedPaneNode): PaneNode => {
    if (isSavedSplit(node)) return { axis: node.axis, children: node.children.map(read), sizes: node.sizes }
    const id = groups.length + 1
    const { panes, activeId } = readGroup(node)
    groups.push({ id, tabs: panes, activeId })
    return { group: id }
  }
  const root = read(saved.root)
  return normalize(root, groups, groups[saved.focused]?.id ?? 1, groups.length + 1)
}

/**
 * `AppSettings.paneLayout` as this build reads it.
 *
 * Before panes were a tree the setting held one or two groups side by side -
 * `{ groups, focused }` - and the divider between them was its own setting,
 * `paneSplitPct`, the second pane's share as a percentage. That shape is read
 * as the row it was, with the divider where it was left, so the first start of
 * this build opens on the same panes the last start of the old one closed on.
 * A value that is neither shape is no layout at all.
 */
export function upgradeSavedLayout(value: unknown, splitPct: unknown): SavedPaneLayout | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null
  const record = value as Record<string, unknown>
  if (typeof record.root === 'object' && record.root !== null) {
    if (record.families === undefined) return value as SavedPaneLayout
    // An older build kept how each parent's tab arranged its children beside the tree.
    return { root: record.root, focused: record.focused } as SavedPaneLayout
  }
  const { groups, focused } = record
  if (!Array.isArray(groups) || groups.length === 0) return null
  const list = groups as SavedPaneGroup[]
  const second = typeof splitPct === 'number' && splitPct > 0 && splitPct < 100 ? splitPct / 100 : 0.45
  const root: SavedPaneNode =
    list.length === 1
      ? list[0]!
      : {
          axis: 'row',
          children: list,
          sizes: list.length === 2 ? [1 - second, second] : list.map(() => 1 / list.length)
        }
  return { root, focused: typeof focused === 'number' ? focused : 0 }
}
