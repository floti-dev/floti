import { LOCAL_HOST_KEY } from '../hosts'
import type { LastingRef } from '../types'
import { pluginPageId, pluginPagesId, pluginTabId, type PluginPage } from '../plugins/tabs'
import { isSplit, type PaneAxis, type PaneNode } from './tree'

/**
 * What a panel or a page can show, the one string that names it, and how a
 * layout is written down.
 *
 * Pure and browser-safe, so the renderer imports it through `@floti/core/types`.
 */

/**
 * Anything a panel or a page can show.
 *
 * `LastingRef` is what reopens on its own at the next start. A session is a
 * process `before-quit` ends, a web page is a `WebContentsView` it
 * destroys, a terminal is a shell that its host may keep, and the restore
 * offer is one start's question about the last.
 *
 * A web page's `page` is its number in the desktop's main process, which means
 * nothing to the next run. Without one it is what says why there is no browser.
 *
 * A terminal's `id` is the window's own name for it, never a pty's: the
 * shell behind it is opened once its panel has somewhere to draw it, and `pterm`
 * names it from then on.
 */
export type PaneRef =
  | LastingRef
  /**
   * `address` is where the page is, as the window last knew it: what brings it
   * back once it is closed (`Trail`). `held` is there while it is held to an
   * agent's reach, which it still is when it is opened again.
   */
  | { kind: 'browser'; page?: number; address?: string; held?: true }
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
 * The one panel an earlier build kept a plugin's pages in, with the one in
 * front by its `pluginPageId`. Each opens as a panel of the plugin's.
 */
export interface StoredPluginPages {
  kind: 'plugin-pages'
  plugin: string
  pages: PluginPage[]
  active: string | null
  host?: string
}

/**
 * A new agent's page, not written yet: blank, or a copy of `copyOf`, on the
 * host by its id, absent for this PC's. `id` is the window's own name for it.
 * Never written down: nothing is in the folder until it is saved.
 */
export interface AgentDraftRef {
  kind: 'agent-draft'
  id: number
  copyOf: string | null
  host?: string
}

/**
 * A terminal: a plain shell in `path`, on the host by its id in the
 * `hosts` setting, absent for this PC's. `pterm` is the host's own id of the
 * terminal it shows, absent until it has one, and `startedAtMs` when that
 * started, absent until the host has said it. The two together name a terminal:
 * a host that starts anew uses its ids again. Written down once it has both: a
 * host that kept it running shows it in its panel again at the next start.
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
 * A session: its row id on its host, and the host by its id in the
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
 * A panel or a page as it is written down: every `LastingRef`, every session by its
 * host and row id, and every terminal by its host's id.
 *
 * A session is written down so that a crash can put its conversation back
 * where it was. It never reopens by itself: the next start hosts no session
 * with that id. The browser is not written down at all, because nothing could
 * put the pages it was showing back.
 */
export type SavedPane = LastingRef | SessionRef | TerminalRef | StoredArtifact | StoredFiles | StoredPluginPages

/** What is written down, as the window holds it. */
export type KeptPane = Exclude<SavedPane, StoredArtifact | StoredFiles | StoredPluginPages> | ArtifactsRef | ArtifactRef | FilesRef

/** A panel or a page as it is written down. */
export const storedPane = (ref: KeptPane): SavedPane => {
  if (ref.kind === 'artifacts') return { kind: 'content', shows: 'artifacts' }
  if (ref.kind === 'files') return { kind: 'content', files: ref.root, ...(ref.host === undefined ? {} : { on: ref.host }) }
  if (ref.kind !== 'artifact') return ref
  const { artifact, host } = ref
  return { kind: 'content', shows: 'artifact', artifact, ...(host === undefined ? {} : { on: host }) }
}

/** What a stored one opens, or nothing for a kind that opens nothing now. */
export const reopenedPanes = (pane: SavedPane): KeptPane[] => {
  if (pane.kind === 'plugin-pages') {
    const host = pane.host === undefined ? {} : { host: pane.host }
    return pane.pages.map((page) => ({ kind: 'plugin', plugin: pane.plugin, ...page, ...host }))
  }
  if (pane.kind !== 'content') return RETIRED_PANE_KINDS.has(pane.kind) ? [] : [pane]
  const host = 'on' in pane && typeof pane.on === 'string' ? { host: pane.on } : {}
  if ('files' in pane) return [{ kind: 'files', root: pane.files, ...host }]
  if (pane.shows === 'artifacts') return [{ kind: 'artifacts' }]
  // Layouts of older builds hold this kind with neither.
  if (pane.shows !== 'artifact' || typeof pane.artifact !== 'string') return []
  return [{ kind: 'artifact', artifact: pane.artifact, ...host }]
}

/** A plugin's pages as tabs: the one in front, the last when that is gone, and those on either side of it. */
export interface KeptPages {
  front: KeptPane
  before: KeptPane[]
  after: KeptPane[]
}

export function keptPages(stored: StoredPluginPages): KeptPages {
  const pages = reopenedPanes(stored)
  const active = stored.pages.findIndex((page) => pluginPageId(stored.plugin, page) === stored.active)
  const at = active < 0 ? pages.length - 1 : active
  return { front: pages[at]!, before: pages.slice(0, at), after: pages.slice(at + 1) }
}

/** The kinds that belong to one host and carry `host` when it is not this PC. */
type HostedRef = Extract<PaneRef, { host?: string }>

/** The host a ref belongs to: its `host`, or this PC's (`LOCAL_HOST_KEY`) for one with none. */
export function hostOf(ref: PaneRef): string {
  const host = (ref as Partial<HostedRef>).host
  return host === undefined ? LOCAL_HOST_KEY : host
}

/** A session on `host`, carrying the host only when it is not this PC. */
export function sessionRef(id: number, host: string = LOCAL_HOST_KEY): SessionRef {
  return host === LOCAL_HOST_KEY ? { kind: 'session', id } : { kind: 'session', id, host }
}

/** Whether `ref` is a session on `host`. */
export function isSessionOn<T extends PaneRef>(ref: T, host: string): ref is Extract<T, { kind: 'session' }> {
  return ref.kind === 'session' && hostOf(ref) === host
}

/**
 * A panel's identity, compared and never taken apart again.
 *
 * A Windows path can contain a `#` and a `:`, so this string is an identity and
 * not a record; whatever needs the path or the number reads them off the ref.
 * `session:<id>` is the shape the drivers locate sessions by.
 *
 * What is this PC's has the id it always had. What is another host's has
 * that id behind `host:<host id, URI-encoded>/`, so two hosts' sessions with
 * the same number, or two hosts' folders with the same path, are two, and
 * nothing that reads a `session:` id as this PC's mistakes another host's for
 * it. No id of this PC's starts with `host:`, and the encoded host holds no
 * `/`, so the two forms never meet.
 */
export function paneId(ref: PaneRef): string {
  const id = hostlessPaneId(ref)
  const host = hostOf(ref)
  return host === LOCAL_HOST_KEY ? id : `host:${encodeURIComponent(host)}/${id}`
}

/** The id this PC's own of the same kind would have. */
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
    case 'browser':
      return ref.page === undefined ? 'browser' : `browser:${String(ref.page)}`
    default:
      // settings, artifacts: one of each, so
      // the kind is the identity.
      return ref.kind
  }
}

export type FileRef = Extract<PaneRef, { kind: 'file' }>

/** Whether it is written down across a restart. See `SavedPane`. */
export function isPersistable(ref: PaneRef): ref is KeptPane {
  return (
    ref.kind !== 'browser' &&
    !(ref.kind === 'terminal' && (ref.pterm === undefined || ref.startedAtMs === undefined)) &&
    ref.kind !== 'restore' &&
    ref.kind !== 'agent-draft' &&
    ref.kind !== 'conversation'
  )
}

/**
 * One place of a saved layout. An arrangement's holds one panel. A build that
 * had tabs wrote every tab of a pane there, and which was in front.
 */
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
 * A layout as it is written down: the tree with what stands in each place, and
 * the focused place by where it comes in reading order. It is the form of an
 * arrangement's tiled panels, and the one `AppSettings.paneLayout` kept the
 * window's tabs in.
 */
export interface SavedPaneLayout {
  root: SavedPaneNode
  focused: number
}

/** A saved place with what the window would hold there. */
export interface KeptPaneGroup {
  /** Of a plugin's pages that were kept in one, the page in front. */
  panes: KeptPane[]
  activeId: string | null
  /** Those pages, for each such plugin. Absent for none. */
  pages?: KeptPages[]
}

/** A saved layout's places, in reading order. */
export function savedGroups(saved: SavedPaneLayout | null): KeptPaneGroup[] {
  if (saved === null) return []
  const walk = (node: SavedPaneNode): KeptPaneGroup[] => {
    if (isSavedSplit(node)) return node.children.flatMap(walk)
    return [
      node.panes.reduce<KeptPaneGroup>(
        (group, pane) => {
          if (pane.kind !== 'plugin-pages') return { ...group, panes: [...group.panes, ...reopenedPanes(pane)] }
          const kept = keptPages(pane)
          return {
            panes: [...group.panes, kept.front],
            activeId: node.activeId === pluginPagesId(pane.plugin) ? paneId(kept.front) : group.activeId,
            pages: [...(group.pages ?? []), kept]
          }
        },
        { panes: [], activeId: node.activeId }
      )
    ]
  }
  return walk(saved.root)
}

/** A saved layout's tree, each place named by where it comes in `savedGroups`. */
export function savedTree({ root }: SavedPaneLayout): PaneNode {
  let next = 0
  const read = (node: SavedPaneNode): PaneNode =>
    isSavedSplit(node) ? { axis: node.axis, children: node.children.map(read), sizes: node.sizes } : { place: next++ }
  return read(root)
}

/** A tree written down, with what `at` says stands in each place. */
export const writtenTree = (node: PaneNode, at: (place: number) => SavedPaneGroup): SavedPaneNode =>
  isSplit(node)
    ? { axis: node.axis, children: node.children.map((child) => writtenTree(child, at)), sizes: [...node.sizes] }
    : at(node.place)

/**
 * Kinds an older build wrote down that open nothing now. The content
 * viewer went when it merged into Files, the pull request list and its
 * page per PR went when pull requests became a plugin, Config
 * went when its page did, the agent's own commands editing its config,
 * History's went when it became a palette (Ctrl+H), and the Sessions page
 * went when a session's Details took its place: a layout naming any of
 * them still loads, without them. `content` is also the kind an artifact's
 * panel and a project's Files are stored under (`StoredArtifact`, `StoredFiles`).
 */
export const RETIRED_PANE_KINDS: ReadonlySet<string> = new Set(['content', 'pulls', 'pr', 'config', 'history', 'sessions'])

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
