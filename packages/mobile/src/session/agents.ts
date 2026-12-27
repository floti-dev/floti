import type { BackgroundTask } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { reportedWord } from '../../../core/src/layout/reported'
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
  /** The file on its host that it writes to, or null where that is not known. */
  readonly output: string | null
  /** The session's agent, whose mark a subagent has. */
  readonly backend: string
}

/** What the host said runs in the background of `session`, by a clock `ahead` of the host's. Nothing where it could not tell. */
export function tasksOf(
  tasks: readonly BackgroundTask[] | null,
  session: Pick<HostSession, 'backend'> | undefined,
  ahead: number
): readonly Task[] {
  if (!session || !tasks) return []
  return tasks.map(({ id, kind, name, nameIsCommandLine, startedAtMs, output }) => ({
    id,
    kind,
    name,
    isCommandLine: nameIsCommandLine,
    since: startedAtMs + ahead,
    output: output ?? null,
    backend: session.backend
  }))
}

/** The running child session that `parent` started as `name`, or null: a name is given to one of its child sessions only. */
export const startedAs = (list: readonly HostSession[], parent: number, name: string): HostSession | null =>
  list.findLast((each) => each.parentId === parent && each.command === null && each.name === name) ?? null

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
