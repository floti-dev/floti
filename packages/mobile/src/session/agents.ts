import { reportedWord } from '../../../core/src/layout/reported'
import { ancestorsOf, familyOf } from '../hosts/family'
import { ago } from '../hosts/home'
import type { HostSession } from '../runtime/types'

/** Those that run beside a session: who started it, who it started, and their commands. */
export interface Agents {
  /** Those that need the user, the one that has waited longest first. */
  readonly asking: readonly HostSession[]
  /** The rest, each a line of its own: those over the session first, then in the host's order. */
  readonly others: readonly HostSession[]
  /** Those that are done, where there are enough of them to fold into one line. */
  readonly idle: readonly HostSession[]
}

/** Everyone in `sessionId`'s family but itself, or null where there is nobody. `known` is as `familyOf` takes it. */
export function agentsOf(
  list: readonly HostSession[],
  sessionId: number,
  known: readonly HostSession[] = list
): Agents | null {
  const family = familyOf(list, sessionId, known).filter(({ id }) => id !== sessionId)
  if (family.length === 0) return null
  const over = new Set(ancestorsOf(known, sessionId))
  const asking = family
    .filter(({ state }) => state === 'waiting')
    .sort((a, b) => (a.since ?? Infinity) - (b.since ?? Infinity) || a.id - b.id)
  const rest = family.filter(({ state }) => state !== 'waiting')
  // Who started it is gone back to, and is in sight whatever it does.
  const done = rest.filter((each) => each.state === 'idle' && !over.has(each.id))
  const idle = done.length > 1 ? done : []
  const lines = rest.filter((each) => !idle.includes(each))
  return {
    asking,
    others: [...lines.filter(({ id }) => over.has(id)), ...lines.filter(({ id }) => !over.has(id))],
    idle
  }
}

/** What the line says while it is folded: the one that matters most by its name, or how many there are. */
export interface Matters {
  /** The one it is about, or null for all of them. */
  readonly one: HostSession | null
  readonly name: string
  readonly says: string
}

/** `live`: whether what they do is known as it is now. */
export function mattersOf(agents: Agents, live: boolean): Matters {
  const { asking, others } = agents
  const all = [...asking, ...others, ...agents.idle]
  const [first] = asking
  if (live && first) {
    const more = asking.length - 1
    return { one: first, name: first.name, says: more === 0 ? 'needs you' : `and ${more} more need you` }
  }
  const failed = others.find(({ state }) => state === 'error')
  if (live && failed) return { one: failed, name: failed.name, says: 'has an error' }
  const [only] = all
  if (all.length === 1 && only) return { one: only, name: only.name, says: live ? doingOf(only) : '' }
  return countOf(agents, live)
}

/** How many there are, and how many of them say they work. */
export function countOf({ asking, others, idle }: Agents, live: boolean): Matters {
  const all = [...asking, ...others, ...idle]
  const agents = all.filter(({ command }) => command === null)
  const working = all.filter(({ state }) => state === 'working').length
  const name = [counted(agents.length, 'agent'), counted(all.length - agents.length, 'command')].filter(Boolean).join(', ')
  return { one: null, name, says: live && working > 0 ? `${working} working` : '' }
}

const counted = (count: number, what: string) => (count === 0 ? '' : `${count} ${what}${count === 1 ? '' : 's'}`)

/** A session's state within a line, with how far it says it is. */
export function doingOf({ state, progress }: Pick<HostSession, 'state' | 'progress'>): string {
  switch (state) {
    case 'working':
      return reportedWord('busy', progress)
    case 'waiting':
      return reportedWord('waiting')
    case 'pending':
      return 'waiting'
    case 'unknown':
      return 'running'
    default:
      return state
  }
}

/**
 * What is at the right of a session's row: the time in a state, or the state
 * where the time says nothing. A command's is always its state.
 */
export function rowSays(session: Pick<HostSession, 'state' | 'since' | 'progress' | 'command'>, now: number): string {
  const { state, since, command } = session
  const word = doingOf(session)
  if (command !== null) return word
  const time = since === null ? null : ago(since, now)
  if (state === 'unknown' || state === 'error' || time === null) return word
  if (state === 'idle' || state === 'pending') return time === 'now' ? word : `${word} ${time}`
  return time
}
