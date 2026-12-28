import type { Profile, ProfileDraft } from '@floti/core/types'
import type * as P from '../../../shared/host/protocol'
import { profileFromHost } from '../../../shared/host/records'
import { readable } from './errors'
import type { DesktopCall, DesktopToolResult } from './host/desktopTools'

/**
 * What a session's agent did for the user: it started, resumed or renamed a
 * session of theirs, saved or deleted a profile, made a workspace or deleted
 * an artifact. The host did it and says so here (`agent_did`,
 * hosted/children/own.rs), and the window shows a toast that leads to it or
 * undoes it. No tool of that name is listed to an agent. A profile's change
 * and a deletion wait for the answer: with no toast the host takes them back.
 */
type AgentDid =
  | { did: 'started' | 'resumed'; session: number }
  | { did: 'renamed'; conversation: string; name: string; before: string | null }
  | { did: 'profileSaved'; profile: Profile; before: Profile | null }
  | { did: 'profileDeleted'; profile: Profile }
  | { did: 'workspaceMade'; path: string }
  | { did: 'artifactDeleted'; artifact: string; title: string }

export interface AgentDidWindow {
  /** What the window calls a session. */
  sessionName: (host: string, id: number) => string
  show: (host: string, id: number) => void
  /** Whether a past session still has the name `name`, given by hand. It rejects when its host cannot say. */
  isNamed: (host: string, conversation: string, name: string) => Promise<boolean>
  /** Names a past session, or clears its name: null once it is, else why not. */
  rename: (host: string, conversation: string, name: string | null) => Promise<string | null>
  /** The profiles of a host, as it has them now. It rejects when the host cannot say. */
  profiles: (host: string) => Promise<readonly Profile[]>
  /** Saves over a profile as the profile editor does: null once it is, else why not. */
  saveProfile: (host: string, id: number, draft: ProfileDraft) => Promise<string | null>
  /** Puts a deleted profile back under its own id: null once it is, else why not. */
  restoreProfile: (host: string, profile: Profile) => Promise<string | null>
  deleteProfile: (host: string, id: number) => Promise<string | null>
  restoreArtifact: (host: string, artifact: string) => Promise<string | null>
  /** Opens a project's page. */
  openProject: (host: string, path: string) => void
  raise: (
    title: string,
    detail: string | null,
    act: () => Promise<string | null>,
    gone?: () => void,
    action?: 'Undo' | 'Show'
  ) => void
}

const RENAMED_SINCE = 'That session was renamed since, so its name stays as it is.'

const PROFILE_CHANGED_SINCE = 'That profile was changed since, so it stays as it is.'

/** A profile's choices, as they are saved. */
function draftOf({ id: _id, createdAt: _created, updatedAt: _updated, ...draft }: Profile): ProfileDraft {
  return draft
}

/**
 * Undoes a profile that was saved: as it was `before`, or gone. One changed
 * since stays, and so does its pin, which is only the user's.
 */
async function undoSave(window: AgentDidWindow, host: string, saved: Profile, before: Profile | null): Promise<string | null> {
  let now: Profile | undefined
  try {
    now = (await window.profiles(host)).find(({ id }) => id === saved.id)
  } catch (error) {
    return readable(error)
  }
  if (now?.updatedAt !== saved.updatedAt) return PROFILE_CHANGED_SINCE
  if (before === null) return window.deleteProfile(host, saved.id)
  return window.saveProfile(host, saved.id, { ...draftOf(before), pinnedOrder: now.pinnedOrder })
}

const said = (text: string, isError = false): Promise<DesktopToolResult> =>
  Promise.resolve({ content: [{ type: 'text', text }], isError })

/** What a toast's Show does: it leads there, and the toast goes. */
const leadTo = (go: () => void): Promise<null> => {
  go()
  return Promise.resolve(null)
}

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null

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
  if (told.did === 'profileSaved' && isRecord(told.profile))
    return {
      did: 'profileSaved',
      profile: profileFromHost(told.profile as unknown as P.Profile),
      before: isRecord(told.before) ? profileFromHost(told.before as unknown as P.Profile) : null
    }
  if (told.did === 'profileDeleted' && isRecord(told.profile))
    return { did: 'profileDeleted', profile: profileFromHost(told.profile as unknown as P.Profile) }
  if (told.did === 'workspaceMade' && typeof told.path === 'string') return { did: 'workspaceMade', path: told.path }
  if (told.did === 'artifactDeleted' && typeof told.artifact === 'string' && typeof told.title === 'string')
    return { did: 'artifactDeleted', artifact: told.artifact, title: told.title }
  return null
}

/** Shows the user what the agent of `call.session` did for them. */
export function showAgentDid(call: DesktopCall, window: AgentDidWindow): Promise<DesktopToolResult> {
  const did = read(call.arguments)
  if (did === null) return said('This window does not know that.', true)
  const who = window.sessionName(call.host, call.session)
  switch (did.did) {
    case 'renamed':
      window.raise(`${who} renamed a session`, `It is now "${did.name}".`, async () => {
        try {
          if (!(await window.isNamed(call.host, did.conversation, did.name))) return RENAMED_SINCE
        } catch (error) {
          return readable(error)
        }
        return window.rename(call.host, did.conversation, did.before)
      })
      break
    case 'profileSaved':
      window.raise(`${who} ${did.before === null ? 'made' : 'changed'} a profile`, did.profile.name, () =>
        undoSave(window, call.host, did.profile, did.before)
      )
      break
    case 'profileDeleted':
      window.raise(`${who} deleted a profile`, did.profile.name, () => window.restoreProfile(call.host, did.profile))
      break
    case 'artifactDeleted':
      window.raise(`${who} deleted an artifact`, did.title, () => window.restoreArtifact(call.host, did.artifact))
      break
    case 'workspaceMade':
      window.raise(`${who} made a workspace`, did.path, () => leadTo(() => window.openProject(call.host, did.path)), undefined, 'Show')
      break
    default:
      window.raise(`${who} ${did.did} a session`, null, () => leadTo(() => window.show(call.host, did.session)), undefined, 'Show')
  }
  return said('Shown.')
}
