import { readable } from './errors'
import type { DesktopCall, DesktopToolResult } from './host/desktopTools'

/**
 * What a session's agent did for the user with its session tools: it started
 * a session of theirs, resumed a past one or renamed one. The host did it and
 * says so here (`agent_did`, hosted/children/own.rs), and the window shows a
 * toast that leads to the session or puts its name back. No tool of that name
 * is listed to an agent, and nothing waits for the answer.
 */
type AgentDid =
  | { did: 'started' | 'resumed'; session: number }
  | { did: 'renamed'; conversation: string; name: string; before: string | null }

export interface AgentDidWindow {
  /** What the window calls a session. */
  sessionName: (host: string, id: number) => string
  show: (host: string, id: number) => void
  /** Whether a past session still has the name `name`, given by hand. It rejects when its host cannot say. */
  isNamed: (host: string, conversation: string, name: string) => Promise<boolean>
  /** Names a past session, or clears its name: null once it is, else why not. */
  rename: (host: string, conversation: string, name: string | null) => Promise<string | null>
  raise: (
    title: string,
    detail: string | null,
    act: () => Promise<string | null>,
    gone?: () => void,
    action?: 'Undo' | 'Show'
  ) => void
}

const RENAMED_SINCE = 'That session was renamed since, so its name stays as it is.'

const said = (text: string, isError = false): Promise<DesktopToolResult> =>
  Promise.resolve({ content: [{ type: 'text', text }], isError })

/** The call's own words, or null for what a later host may send. */
function read(given: unknown): AgentDid | null {
  if (typeof given !== 'object' || given === null || !('did' in given)) return null
  const told = given as Record<string, unknown>
  if ((told.did === 'started' || told.did === 'resumed') && typeof told.session === 'number')
    return { did: told.did, session: told.session }
  if (told.did === 'renamed' && typeof told.conversation === 'string' && typeof told.name === 'string')
    return {
      did: 'renamed',
      conversation: told.conversation,
      name: told.name,
      before: typeof told.before === 'string' ? told.before : null
    }
  return null
}

/** Shows the user what the agent of `call.session` did for them. */
export function showAgentDid(call: DesktopCall, window: AgentDidWindow): Promise<DesktopToolResult> {
  const did = read(call.arguments)
  if (did === null) return said('This window does not know that.', true)
  const who = window.sessionName(call.host, call.session)
  if (did.did === 'renamed') {
    window.raise(`${who} renamed a session`, `It is now "${did.name}".`, async () => {
      try {
        if (!(await window.isNamed(call.host, did.conversation, did.name))) return RENAMED_SINCE
      } catch (error) {
        return readable(error)
      }
      return window.rename(call.host, did.conversation, did.before)
    })
  } else {
    const show = (): Promise<null> => {
      window.show(call.host, did.session)
      return Promise.resolve(null)
    }
    window.raise(`${who} ${did.did} a session`, null, show, undefined, 'Show')
  }
  return said('Shown.')
}
