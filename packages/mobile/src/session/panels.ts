import type { KeptArtifact } from '../artifacts/artifacts'
import { ancestorsOf, familyOf } from '../hosts/family'
import { calledOf } from '../hosts/home'
import type { HostSession } from '../runtime/types'
import type { Task } from './agents'

/** One page of an open session. The strip has a line for each, in the same order. */
export type Panel = SessionPanel | ArtifactPanel

interface Placed {
  /** Names it among the pages, for as long as it is one. */
  readonly key: string
  /** How far under the session at the top it stands: 0 is that session. */
  readonly depth: number
}

export interface SessionPanel extends Placed {
  readonly kind: 'session'
  readonly id: number
  /** Null for one that was in no list the phone has seen. One that has ended is as it last was. */
  readonly session: HostSession | null
  /** The session that started it, where that one is a page too. */
  readonly parent: HostSession | null
}

export interface ArtifactPanel extends Placed {
  readonly kind: 'artifact'
  readonly artifact: KeptArtifact
  /** The session that made it. */
  readonly maker: HostSession | null
}

export const sessionKey = (id: number): string => `session ${id}`
export const artifactKey = (id: string): string => `artifact ${id}`

/** The deepest a line is set in. */
const DEEPEST = 2

export interface PanelsOf {
  readonly list: readonly HostSession[]
  /** The last list `anchor` was in, which says where one that has ended belongs. */
  readonly known: readonly HostSession[]
  readonly artifacts: readonly KeptArtifact[]
  /** The session that is open, or a child of it. It has a page whatever became of it. */
  readonly anchor: number
}

/**
 * The pages of the session at the top of `anchor`'s family: itself, its child
 * sessions, each followed by what it started, its commands, then the artifacts
 * they all made, the oldest first.
 */
export function panelsOf({ list, known, artifacts, anchor }: PanelsOf): readonly Panel[] {
  const family = withAnchor(familyOf(list, anchor, known), list, known, anchor)
  const byId = new Map(family.map((session) => [session.id, session]))
  const depthOf = ({ parentId }: HostSession): number => {
    const parent = parentId === null ? undefined : byId.get(parentId)
    return parent ? depthOf(parent) + 1 : 0
  }
  const sessions = family.map(
    (session): SessionPanel => ({
      kind: 'session',
      key: sessionKey(session.id),
      id: session.id,
      session,
      parent: (session.parentId === null ? undefined : byId.get(session.parentId)) ?? null,
      depth: Math.min(DEEPEST, depthOf(session))
    })
  )
  if (!byId.has(anchor)) {
    sessions.push({ kind: 'session', key: sessionKey(anchor), id: anchor, session: null, parent: null, depth: 0 })
  }
  // One whose session goes on in another is that one's, where the host says so.
  const threads = new Map(family.flatMap((session) => (session.thread === undefined ? [] : [[session.thread, session] as const])))
  const makerOf = ({ thread, session }: KeptArtifact) =>
    (thread === undefined ? undefined : threads.get(thread)) ?? (session === null ? undefined : byId.get(session))
  const made = artifacts
    .flatMap((artifact): ArtifactPanel[] => {
      const maker = makeOr(makerOf(artifact), artifact.session === anchor)
      return maker === undefined ? [] : [{ kind: 'artifact', key: artifactKey(artifact.id), artifact, maker, depth: 1 }]
    })
    // By when it was first made: a new version leaves its page where it is.
    .sort((a, b) => Date.parse(a.artifact.createdAt) - Date.parse(b.artifact.createdAt) || (a.key < b.key ? -1 : 1))
  return [...commandsLast(sessions), ...made]
}

/** `sessions` with the commands of each after the child sessions it started, and those of a child still with that child. */
function commandsLast(sessions: readonly SessionPanel[]): readonly SessionPanel[] {
  const under = (parent: number | null): readonly SessionPanel[] => {
    const own = sessions.filter((panel) => (panel.parent?.id ?? null) === parent)
    return [...own.filter((panel) => !isCommand(panel)), ...own.filter(isCommand)].flatMap((panel) => [panel, ...under(panel.id)])
  }
  return under(null)
}

/** The artifact of a session the phone knows nothing else of has a page without its maker. */
const makeOr = (maker: HostSession | undefined, isAnchors: boolean): HostSession | null | undefined =>
  maker ?? (isAnchors ? null : undefined)

const isCommand = ({ session }: SessionPanel): boolean => session !== null && session.command !== null

/** `family` with `anchor` in it: where it runs alone, and where it stood before it ended. */
function withAnchor(
  family: readonly HostSession[],
  list: readonly HostSession[],
  known: readonly HostSession[],
  anchor: number
): readonly HostSession[] {
  if (family.some(({ id }) => id === anchor)) return family
  const at = (all: readonly HostSession[]) => all.findIndex(({ id }) => id === anchor)
  const own = list[at(list)] ?? known[at(known)]
  if (!own) return []
  if (!ancestorsOf(known, anchor).some((over) => family.some(({ id }) => id === over))) return [own]
  const before = new Set(known.slice(0, at(known)).map(({ id }) => id))
  const after = family.findLastIndex(({ id }) => before.has(id)) + 1
  return [...family.slice(0, after), own, ...family.slice(after)]
}

/** What a page's line and its header call it. */
export function nameOf(panel: Panel): string {
  if (panel.kind === 'artifact') return panel.artifact.title
  const { session, depth } = panel
  // A child has the name its parent gave it.
  return session === null ? 'Session' : depth === 0 ? calledOf(session) : session.name
}

/** What a page under a session is, for its header: whose, and what kind. */
export function placeOf(panel: Panel): string | null {
  if (panel.kind === 'artifact') return [panel.maker && calledOf(panel.maker), 'Artifact'].filter(Boolean).join(' · ')
  if (panel.parent === null) return null
  return `${calledOf(panel.parent)} · ${isCommand(panel) ? 'Command' : 'Child session'}`
}

/** A line of the unfolded strip: a page, or the finished children folded into one. */
export type StripRow =
  | { readonly kind: 'panel'; readonly panel: Panel }
  | { readonly kind: 'finished'; readonly panels: readonly SessionPanel[] }

/** The lines of the strip. Two or more children that are done fold into one after the rest, but never the one on show. */
export function stripRows(panels: readonly Panel[], on: string, live: boolean): readonly StripRow[] {
  const done = panels.filter(
    (panel): panel is SessionPanel =>
      panel.kind === 'session' && panel.depth > 0 && panel.key !== on && !isCommand(panel) && panel.session?.state === 'idle'
  )
  const rows = (of: readonly Panel[]) => of.map((panel): StripRow => ({ kind: 'panel', panel }))
  if (!live || done.length < 2) return rows(panels)
  const folded = new Set<Panel>(done)
  const left = panels.filter((panel) => !folded.has(panel))
  const found = left.findIndex((panel) => panel.kind === 'artifact' || (panel.depth <= 1 && isCommand(panel)))
  const after = found < 0 ? left.length : found
  return [...rows(left.slice(0, after)), { kind: 'finished', panels: done }, ...rows(left.slice(after))]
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

/** Whether there is anything for the strip to say of a page. */
export const hasStrip = (panels: readonly Panel[], tasks: readonly Task[]): boolean => panels.length > 1 || tasks.length > 0
