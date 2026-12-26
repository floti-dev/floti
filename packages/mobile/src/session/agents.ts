import type { BackgroundTask } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { reportedWord } from '../../../core/src/layout/reported'
import { ancestorsOf, familyOf } from '../hosts/family'
import { ago } from '../hosts/home'
import type { HostSession } from '../runtime/types'

/** What a session's agent runs in the background by its own means. It has no page and no state but that it runs. */
export interface Task {
  readonly id: string
  readonly kind: BackgroundTask['kind']
  readonly name: string
  /** The name is the command line itself, as the agent called it nothing. */
  readonly isCommandLine: boolean
  /** When it was started, epoch ms by the phone's clock. */
  readonly since: number
  /** The session's agent, whose mark a subagent has. */
  readonly backend: string
}

/** Those that run beside a session: who started it, who it started, and their commands. */
export interface Agents {
  /** Those that need the user, the one that has waited longest first. */
  readonly asking: readonly HostSession[]
  /** The rest, each a line of its own: those over the session first, then in the host's order. */
  readonly others: readonly HostSession[]
  /** Those that are done, where there are enough of them to fold into one line. */
  readonly idle: readonly HostSession[]
  /** What the session's own agent runs in the background, oldest first. */
  readonly tasks: readonly Task[]
}

/** What the host said runs in the background of `session`, by a clock `ahead` of the host's. Nothing where it could not tell. */
export function tasksOf(
  tasks: readonly BackgroundTask[] | null,
  session: Pick<HostSession, 'backend'> | undefined,
  ahead: number
): readonly Task[] {
  if (!session || !tasks) return []
  return tasks.map(({ id, kind, name, nameIsCommandLine, startedAtMs }) => ({
    id,
    kind,
    name,
    isCommandLine: nameIsCommandLine,
    since: startedAtMs + ahead,
    backend: session.backend
  }))
}

/**
 * Everyone in `sessionId`'s family but itself, and its own `tasks`, or null
 * where there is nobody. `known` is as `familyOf` takes it.
 */
export function agentsOf(
  list: readonly HostSession[],
  sessionId: number,
  known: readonly HostSession[] = list,
  tasks: readonly Task[] = []
): Agents | null {
  const family = familyOf(list, sessionId, known).filter(({ id }) => id !== sessionId)
  if (family.length === 0 && tasks.length === 0) return null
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
    idle,
    tasks
  }
}

/** What the line says while it is folded: the one that matters most by its name, or how many there are. */
export interface Matters {
  /** The session it is about, or null for a task or all of them. */
  readonly one: HostSession | null
  /** The task it is about. */
  readonly task?: Task
  readonly name: string
  readonly says: string
}

/** `live`: whether what they do is known as it is now. */
export function mattersOf(agents: Agents, live: boolean): Matters {
  const { asking, others, tasks } = agents
  const all = [...asking, ...others, ...agents.idle]
  const [first] = asking
  if (live && first) {
    const more = asking.length - 1
    return { one: first, name: first.name, says: more === 0 ? 'needs you' : `and ${more} more need you` }
  }
  const failed = others.find(({ state }) => state === 'error')
  if (live && failed) return { one: failed, name: failed.name, says: 'has an error' }
  const [only] = all
  const [task] = tasks
  if (all.length === 0 && tasks.length === 1 && task) {
    return { one: null, task, name: task.name, says: live ? taskDoes(task) : '' }
  }
  if (all.length === 1 && tasks.length === 0 && only) return { one: only, name: only.name, says: live ? doingOf(only) : '' }
  return countOf(agents, live)
}

/** How many there are, and how many of them say they work. */
export function countOf({ asking, others, idle, tasks }: Agents, live: boolean): Matters {
  const all = [...asking, ...others, ...idle]
  const subagents = tasks.filter(({ kind }) => kind === 'agent').length
  const agents = all.filter(({ command }) => command === null).length + subagents
  const working = all.filter(({ state }) => state === 'working').length + subagents
  const name = [counted(agents, 'agent'), counted(all.length + tasks.length - agents, 'command')].filter(Boolean).join(', ')
  return { one: null, name, says: live && working > 0 ? `${working} working` : '' }
}

const counted = (count: number, what: string) => (count === 0 ? '' : `${count} ${what}${count === 1 ? '' : 's'}`)

/** What a task does, in the words of an agent and a command that say nothing of themselves. */
export const taskDoes = ({ kind }: Pick<Task, 'kind'>): string => doingOf({ state: kind === 'agent' ? 'working' : 'unknown' })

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
  if (state === 'unknown' || state === 'error' || state === 'crashed' || time === null) return word
  if (state === 'idle' || state === 'pending') return time === 'now' ? word : `${word} ${time}`
  return time
}
