import type { ChangedFiles, KeptPanel, PanelSession, PluginInfo, PluginLink } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { KeptArtifact } from '../artifacts/artifacts'
import { ancestorsOf, familyOf } from '../hosts/family'
import { panelsIn } from '../hosts/groups'
import { calledOf, folderName } from '../hosts/home'
import { ownerKey } from '../runtime/panels'
import { sameTerminal } from '../runtime/terminals'
import type { HostPanels, HostSession, HostTerminal } from '../runtime/types'
import { terminalName } from '../terminals/name'
import type { Task } from './agents'

/** One page of an open session or group. The strip has a line for each, in the same order. */
export type Panel = SessionPanel | ArtifactPanel | FilePanel | TerminalPanel | LinkPanel

interface Placed {
  /** Names it among the pages, for as long as it is one. */
  readonly key: string
  /** How far under the session at the top it stands: 0 is that session. */
  readonly depth: number
  /** The page of the session at the top of those it stands among, or null for one that a group has by itself. */
  readonly top: string | null
}

export interface SessionPanel extends Placed {
  readonly kind: 'session'
  readonly id: number
  /** Null for one that was in no list the phone has seen. One that has ended is as it last was. */
  readonly session: HostSession | null
  /** The session that started it, where that one is a page too. */
  readonly parent: HostSession | null
  /** What its host keeps of one that was put here and has ended. */
  readonly was: PanelSession | null
}

export interface ArtifactPanel extends Placed {
  readonly kind: 'artifact'
  readonly artifact: KeptArtifact
  /** The session that made it. */
  readonly maker: HostSession | null
}

/** What was opened beside a session: the one it was opened by or for is its maker. */
interface Opened extends Placed {
  readonly maker: HostSession | null
}

export interface FilePanel extends Opened {
  readonly kind: 'file'
  readonly path: string
}

export interface TerminalPanel extends Opened {
  readonly kind: 'terminal'
  readonly id: number
  readonly startedAtMs: number
  /** As its host lists it. */
  readonly terminal: HostTerminal | null
}

/** A web page of the computer's own, which the phone has while it is shared. */
export interface LinkPanel extends Opened {
  readonly kind: 'link'
  readonly address: string
  readonly link: string
}

export const sessionKey = (id: number): string => `session ${id}`

/** Whether a session is put beside another, and is not one it started. */
export const isBorrowed = ({ key, top, parent }: SessionPanel): boolean => parent === null && top !== null && top !== key

/** The page to go to as `key` is done with: the next, or else the one before, but none that is there for its sake alone. */
export function pageAfter(panels: readonly Panel[], key: string): string | null {
  const at = panels.findIndex((panel) => panel.key === key)
  const stays = (panel: Panel) => panel.key !== key && panel.top !== key
  return (panels.slice(at + 1).find(stays) ?? panels.slice(0, Math.max(0, at)).findLast(stays))?.key ?? null
}

export const filePanelKey = (path: string): string => `file ${path}`

export const artifactKey = (id: string): string => `artifact ${id}`

/** The one of `list` that made an artifact, or null. One whose session goes on in another is that one's, where the host says so. */
export const makerOf = (list: readonly HostSession[], { thread, session }: Pick<KeptArtifact, 'thread' | 'session'>): HostSession | null =>
  (thread === undefined ? undefined : list.find((each) => each.thread === thread)) ?? list.find(({ id }) => id === session) ?? null

/** The deepest a line is set in. */
const DEEPEST = 2

/** What a host has that pages are made of. */
export interface Has {
  readonly list: readonly HostSession[]
  /** The last list the open session was in, which says where one that has ended belongs. */
  readonly known: readonly HostSession[]
  readonly artifacts: readonly KeptArtifact[]
  readonly kept: HostPanels
  readonly terminals: readonly HostTerminal[]
  /** Where the phone opens a page of the computer's own, or null for one that is not shared. */
  readonly linkTo: (address: string) => string | null
}

/**
 * The pages of the session at the top of `anchor`'s family: itself, its child
 * sessions, each followed by what it started, its commands, then what was
 * opened beside them, and the artifacts they all made, the oldest first.
 * `anchor` is the session that is open, which has a page whatever became of it.
 */
export function panelsOf(has: Has, anchor: number): readonly Panel[] {
  const family = withAnchor(familyOf(has.list, anchor, has.known), has, anchor)
  if (family.length > 0) return pagesOf(has, family, anchor)
  return [unknown(anchor, null), ...madeBy(has, family, anchor, sessionKey(anchor))]
}

/** The pages of a group: each of its sessions with its own, then what was opened in the group by nobody of them. */
export function groupPanels(has: Has, group: string, anchor: number | null): readonly Panel[] {
  const panels = panelsIn(has.kept, group)
  const each = panels.flatMap(({ shows, session: was }): Panel[] => {
    if (shows.kind !== 'session') return []
    const running = has.list.find(({ thread }) => thread === shows.session)
    if (running) return [...pagesOf(has, withEnded(under(has.list, running), has, anchor), running.id)]
    if (!was) return []
    const last = has.known.find(({ id }) => id === was.id)
    return last ? [...pagesOf(has, [last], last.id)] : [unknown(was.id, was)]
  })
  const isLent = (page: Panel) => page.kind === 'session' && isBorrowed(page)
  // One of the group's sessions that is also put beside another stands by itself, with its own pages.
  const own = new Set(each.filter((page) => page.kind === 'session' && !isLent(page)).map(({ key }) => key))
  const seen = new Set<string>()
  const pages = each.filter((page) => {
    if (seen.has(page.key) || (isLent(page) && own.has(page.key))) return false
    seen.add(page.key)
    return true
  })
  const byThread = threadsOf(pages.flatMap((page) => (page.kind === 'session' && page.session ? [page.session] : [])))
  const topOf = (maker: HostSession | null) => pages.find(({ key }) => maker !== null && key === sessionKey(maker.id))?.top ?? null
  const loose: Panel[] = []
  for (const page of opened(has, panels, byThread)) {
    if (page.kind === 'session' || seen.has(page.key)) continue
    seen.add(page.key)
    const top = topOf(page.maker)
    // It stands with the session it was opened by.
    if (top === null) loose.push(page)
    else pages.splice(pages.findLastIndex((each) => each.top === top) + 1, 0, { ...page, top })
  }
  return [...pages, ...loose]
}

const unknown = (id: number, was: PanelSession | null): SessionPanel => ({
  kind: 'session',
  key: sessionKey(id),
  id,
  session: null,
  parent: null,
  was,
  depth: 0,
  top: sessionKey(id)
})

/** The pages of `family`, whose first is at the top. */
function pagesOf(has: Has, family: readonly HostSession[], anchor: number): readonly Panel[] {
  const byId = new Map(family.map((session) => [session.id, session]))
  const depthOf = ({ parentId }: HostSession): number => {
    const parent = parentId === null ? undefined : byId.get(parentId)
    return parent ? depthOf(parent) + 1 : 0
  }
  const top = family[0] ? sessionKey(family[0].id) : null
  const sessions = family.map(
    (session): SessionPanel => ({
      kind: 'session',
      key: sessionKey(session.id),
      id: session.id,
      session,
      parent: (session.parentId === null ? undefined : byId.get(session.parentId)) ?? null,
      was: null,
      depth: Math.min(DEEPEST, depthOf(session)),
      top
    })
  )
  const threads = threadsOf(family)
  const keys = new Set(sessions.map(({ key }) => key))
  const beside = family
    .flatMap(({ thread }) => (thread === undefined ? [] : (has.kept.owners.get(ownerKey({ kind: 'session', session: thread })) ?? [])))
  const others = opened(has, beside, threads).flatMap((page): Panel[] => {
    if (keys.has(page.key)) return []
    keys.add(page.key)
    return [{ ...page, top }]
  })
  return [...commandsLast(sessions), ...others, ...madeBy(has, family, anchor, top)]
}

/** The artifacts of `family`, and those of `anchor` whatever the phone knows of it. */
function madeBy(has: Has, family: readonly HostSession[], anchor: number, top: string | null): readonly ArtifactPanel[] {
  return has.artifacts
    .flatMap((artifact): ArtifactPanel[] => {
      const maker = makerOf(family, artifact) ?? (artifact.session === anchor ? null : undefined)
      return maker === undefined ? [] : [{ kind: 'artifact', key: artifactKey(artifact.id), artifact, maker, depth: 1, top }]
    })
    // By when it was first made: a new version leaves its page where it is.
    .sort((a, b) => Date.parse(a.artifact.createdAt) - Date.parse(b.artifact.createdAt) || (a.key < b.key ? -1 : 1))
}

const threadsOf = (sessions: readonly HostSession[]): ReadonlyMap<string, HostSession> =>
  new Map(sessions.flatMap((session) => (session.thread === undefined ? [] : [[session.thread, session] as const])))

/** What a host keeps as opened, as pages, in its order. What this phone cannot show, or a later host adds, is left out. */
function opened(has: Has, panels: readonly KeptPanel[], threads: ReadonlyMap<string, HostSession>): readonly Exclude<Panel, ArtifactPanel>[] {
  return panels.flatMap(({ shows, maker: by, session: was }): Exclude<Panel, ArtifactPanel>[] => {
    const placed = { depth: 1, top: null, maker: (by === null ? undefined : threads.get(by)) ?? null }
    switch (shows.kind) {
      case 'file':
        return [{ kind: 'file', key: filePanelKey(shows.path), path: shows.path, ...placed }]
      case 'page': {
        const link = has.linkTo(shows.address)
        return link === null ? [] : [{ kind: 'link', key: `page ${shows.address}`, address: shows.address, link, ...placed }]
      }
      case 'terminal': {
        const { id, startedAtMs } = shows
        const terminal = has.terminals.find((each) => sameTerminal(each, shows)) ?? null
        return [{ kind: 'terminal', key: `terminal ${id} ${startedAtMs}`, id, startedAtMs, terminal, ...placed }]
      }
      case 'session': {
        const session = has.list.find(({ thread }) => thread === shows.session) ?? has.known.find(({ id }) => id === was?.id) ?? null
        const id = session?.id ?? was?.id
        return id === undefined ? [] : [{ ...unknown(id, was), session, depth: 1, top: null }]
      }
      default:
        return []
    }
  })
}

/** `sessions` with the commands of each after the child sessions it started, and those of a child still with that child. */
function commandsLast(sessions: readonly SessionPanel[]): readonly SessionPanel[] {
  const under = (parent: number | null): readonly SessionPanel[] => {
    const own = sessions.filter((panel) => (panel.parent?.id ?? null) === parent)
    return [...own.filter((panel) => !isCommand(panel)), ...own.filter(isCommand)].flatMap((panel) => [panel, ...under(panel.id)])
  }
  return under(null)
}

const isCommand = ({ session }: SessionPanel): boolean => session !== null && session.command !== null

/** `top` and all it started. A list has parents before their children. */
function under(list: readonly HostSession[], top: HostSession): readonly HostSession[] {
  const ids = new Set([top.id])
  return list.filter(({ id, parentId }) => {
    if (parentId !== null && ids.has(parentId)) ids.add(id)
    return ids.has(id)
  })
}

/** `family` with `anchor` where it stood before it ended, if it was one of them. */
function withEnded(family: readonly HostSession[], { known }: Has, anchor: number | null): readonly HostSession[] {
  const own = known.find(({ id }) => id === anchor)
  if (!own || family.some(({ id }) => id === own.id)) return family
  if (!ancestorsOf(known, own.id).some((over) => family.some(({ id }) => id === over))) return family
  const before = new Set(known.slice(0, known.indexOf(own)).map(({ id }) => id))
  const after = family.findLastIndex(({ id }) => before.has(id)) + 1
  return [...family.slice(0, after), own, ...family.slice(after)]
}

/** `family` with `anchor` in it: where it runs alone, and where it stood before it ended. */
function withAnchor(family: readonly HostSession[], has: Has, anchor: number): readonly HostSession[] {
  if (family.some(({ id }) => id === anchor)) return family
  const own = [...has.list, ...has.known].find(({ id }) => id === anchor)
  if (!own) return []
  const whole = withEnded(family, has, anchor)
  return whole.includes(own) ? whole : [own]
}

/** What a page's line and its header call it. */
export function nameOf(panel: Panel): string {
  switch (panel.kind) {
    case 'artifact':
      return panel.artifact.title
    case 'file':
      return folderName(panel.path)
    case 'terminal':
      return panel.terminal ? terminalName(panel.terminal) : 'Terminal'
    case 'link':
      return panel.address.replace(/^https?:\/\//, '').replace(/\/$/, '')
    case 'session': {
      const { session, parent, was } = panel
      // A child has the name its parent gave it.
      return session === null ? (was?.name ?? 'Session') : parent === null ? calledOf(session) : session.name
    }
  }
}

const KINDS = { artifact: 'Artifact', file: 'File', terminal: 'Terminal', link: 'Web page' } as const

/** What a page is, in a word or two. */
export const kindOf = (panel: Panel): string =>
  panel.kind !== 'session' ? KINDS[panel.kind] : isCommand(panel) ? 'Command' : panel.parent === null ? 'Session' : 'Child session'

/** What a page under a session is, for its header: whose, and what kind. */
export function placeOf(panel: Panel): readonly string[] | null {
  if (panel.kind !== 'session') return [...(panel.maker ? [calledOf(panel.maker)] : []), kindOf(panel)]
  return panel.parent === null ? null : [calledOf(panel.parent), kindOf(panel)]
}

/** A line of the unfolded strip: a page, or the finished children of a session folded into one. */
export type StripRow = (
  | { readonly kind: 'panel'; readonly panel: Panel }
  | { readonly kind: 'finished'; readonly panels: readonly SessionPanel[] }
) & {
  readonly key: string
  /** It begins another session's lines, or those of the group itself. */
  readonly divides: boolean
}

/** The lines of the strip. Two or more children of a session that are done fold into one after its others, but never the one on show. */
export function stripRows(panels: readonly Panel[], on: string, live: boolean): readonly StripRow[] {
  const tops = [...new Set(panels.map(({ top }) => top))]
  return tops.flatMap((top, index) =>
    foldedRows(
      panels.filter((panel) => panel.top === top),
      on,
      live
    ).map((row, at): StripRow => ({ ...row, divides: index > 0 && at === 0 }))
  )
}

function foldedRows(panels: readonly Panel[], on: string, live: boolean): readonly StripRow[] {
  const done = panels.filter(
    (panel): panel is SessionPanel =>
      panel.kind === 'session' && panel.parent !== null && panel.key !== on && !isCommand(panel) && panel.session?.state === 'idle'
  )
  const rows = (of: readonly Panel[]) => of.map((panel): StripRow => ({ kind: 'panel', key: panel.key, panel, divides: false }))
  if (!live || done.length < 2) return rows(panels)
  const folded = new Set<Panel>(done)
  const left = panels.filter((panel) => !folded.has(panel))
  const found = left.findIndex((panel) => panel.kind !== 'session' || (panel.depth <= 1 && isCommand(panel)))
  const after = found < 0 ? left.length : found
  return [
    ...rows(left.slice(0, after)),
    { kind: 'finished', key: `finished ${panels[0]?.top}`, panels: done, divides: false },
    ...rows(left.slice(after))
  ]
}

/** What the strip says of all the pages at once. */
export interface StripSays {
  /** Which one is on show, from 1. */
  readonly at: number
  readonly of: number
  /** The names of those that work, and of the subagents of the one on show. */
  readonly working: readonly string[]
  /** Those that need the user, the longest waiting first. The one on show asks on its own page. */
  readonly asking: readonly string[]
  readonly failed: readonly string[]
  /** How many commands the agent of the one on show runs by itself. They have no page. */
  readonly commands: number
}

/** `live`: whether what they do is known as it is now. */
export function stripSays(panels: readonly Panel[], on: string, tasks: readonly Task[], live: boolean): StripSays {
  const inState = (state: HostSession['state']) =>
    live ? panels.filter((panel): panel is SessionPanel => panel.kind === 'session' && panel.session?.state === state) : []
  const subagents = live ? tasks.filter(({ kind }) => kind === 'agent') : []
  const since = ({ session }: SessionPanel) => session?.since ?? Infinity
  return {
    at: panels.findIndex(({ key }) => key === on) + 1,
    of: panels.length,
    working: [...inState('working').map(nameOf), ...subagents.map(({ name }) => name)],
    asking: inState('waiting')
      .filter(({ key }) => key !== on)
      .sort((a, b) => since(a) - since(b) || a.id - b.id)
      .map(nameOf),
    failed: inState('error').map(nameOf),
    commands: tasks.filter(({ kind }) => kind === 'command').length
  }
}

/** A plugin's page that a session is about, which works on a phone. */
export interface LinkedPage {
  readonly link: PluginLink
  /** Its plugin's icon, or null. */
  readonly icon: string | null
}

/** Those of `links` whose page its plugin marks as working on a phone. */
export function pagesOnPhone(links: readonly PluginLink[], plugins: readonly PluginInfo[]): readonly LinkedPage[] {
  const byId = new Map(plugins.map((plugin) => [plugin.id, plugin]))
  return links.flatMap((link) => {
    const plugin = byId.get(link.plugin)
    return plugin?.enabled && plugin.tabs[link.tab]?.mobile === true ? [{ link, icon: plugin.icon }] : []
  })
}

/** Whether there is anything for the strip to say of a page, whose session `changed` those files and is about the pages `linked`. */
export const hasStrip = (panels: readonly Panel[], tasks: readonly Task[], changed?: ChangedFiles | null, linked: readonly LinkedPage[] = []): boolean =>
  panels.length > 1 || tasks.length > 0 || linked.length > 0 || hasChanged(changed)

/** Whether files were changed, or a session could not be read that may have changed some. */
export const hasChanged = (changed?: ChangedFiles | null): changed is ChangedFiles =>
  changed != null && changed.files.length + changed.unread > 0
