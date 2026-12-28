import {
  CLAUDE_CODE_BACKEND,
  commandState,
  isChild,
  isCommandChild,
  PLAIN_BACKEND,
  type RestorableSession,
  type SessionPrompt,
  type SessionRecord
} from '@floti/core/types'
import { agentCliName, type Capsule, type PanelState, type PanelSubject, type SessionState } from '@floti/ui'
import { runAge, shortAge, startedMs } from '../sessionView'
import { commandWord } from '../commandWord'

/** What the window knows of a session beside its record. */
export interface SessionNow {
  state: SessionState
  /** When it entered `state`, in milliseconds, or null where nothing says. */
  since: number | null
  /** How far its program says it is, where it does. */
  progress?: number | undefined
  /** A reported error's message, or null. */
  message: string | null
  /** The question it waits on, where its host knows what it asks. */
  prompt?: SessionPrompt | undefined
}

export interface SessionPlace {
  name: string
  /** The project it runs in, by its name. */
  project: string
  /** Its host on another computer, or null for this PC. */
  host: string | null
}

const isPlain = (record: SessionRecord): boolean => record.backend === PLAIN_BACKEND

/** The state a session's panel and capsule are marked with: a lost one is lost, whatever it was doing. */
function stateOf(record: SessionRecord, state: SessionState): PanelState {
  if (record.status === 'lost') return 'lost'
  return isCommandChild(record) ? commandState(record, state) : state
}

/** A session as its panel's header says it: its name and state, and under the pointer whose it is, or what runs in it and where. */
export function sessionSubject(record: SessionRecord, now: SessionNow, { name, project, host }: SessionPlace): PanelSubject {
  const isCommand = isCommandChild(record)
  const owner = isChild(record) ? (record.parentName ?? null) : null
  const agent = record.agent ?? null
  const program = isPlain(record) ? null : agentCliName(record.backend ?? CLAUDE_CODE_BACKEND)
  const what = isCommand ? ['Command', project] : owner === null ? [program, project, record.branch, agent] : ['Child session', project]
  const state = stateOf(record, now.state)
  return {
    name,
    icon: isCommand ? { kind: 'command' } : isPlain(record) ? { kind: 'terminal' } : { kind: 'session', backend: record.backend ?? null },
    // At rest its header says nothing of it, as the list does.
    state,
    owner,
    facts: now.message === null ? [] : [now.message],
    details: [...what, host].filter((fact): fact is string => fact !== null && fact !== undefined && fact !== '')
  }
}

/** A child as its capsule says it, but for what is asked and answered there. */
export function childCapsule(
  record: SessionRecord,
  now: SessionNow,
  name: string,
  clock: number
): Omit<Capsule, 'id' | 'below' | 'request' | 'open'> {
  const isCommand = isCommandChild(record)
  const from = isCommand && record.status === 'running' ? startedMs(record) : now.since
  const progress = now.progress === undefined ? null : `${String(now.progress)}%`
  return {
    name,
    backend: isCommand ? null : (record.backend ?? PLAIN_BACKEND),
    state: stateOf(record, now.state),
    doing: isCommand ? commandWord(record, now.state, now.progress) : (now.message ?? progress),
    age: from === null ? null : isCommand ? runAge(clock - from) : shortAge(clock - from)
  }
}

/** What a prompt asks, in a capsule: the command line it would run, or a few words. Null for one answered in its own menu alone. */
export function askedFor({ action, tool, text, edits, answers }: SessionPrompt): { text: string; isCommand: boolean } | null {
  const line = text.trim().replaceAll(/\s+/g, ' ')
  if (action === 'run') return { text: line, isCommand: true }
  if (action === 'edit') {
    const count = edits?.length ?? 0
    return { text: `Edit ${count > 1 ? `${String(count)} files` : (text.split(/[\\/]/).at(-1) ?? text)}`, isCommand: false }
  }
  return answers.length === 0 ? null : { text: `Use ${tool}`, isCommand: false }
}

/** A session a crash took, in its place until the restore offer is answered. */
export const lostSubject = ({ name }: Pick<RestorableSession, 'name'>, project: string): PanelSubject => ({
  name,
  icon: { kind: 'session', backend: null },
  state: 'lost',
  owner: null,
  facts: [],
  details: [project]
})
