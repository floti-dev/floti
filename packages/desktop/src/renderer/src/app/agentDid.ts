import { NOTIFY_LEVEL_LABELS, NOTIFY_LEVELS, type NotifyLevel, type Profile, type ProfileDraft } from '@floti/core/types'
import type { HostConnection } from '../../../shared/host/client'
import type * as P from '../../../shared/host/protocol'
import { profileFromHost } from '../../../shared/host/records'
import type { DesktopBridge } from '../../../shared/ipc'
import { readable } from './errors'
import type { DesktopCall, DesktopToolResult } from './host/desktopTools'

/**
 * What a session's agent did for the user, to a session, a profile, a plugin,
 * a workspace, an artifact, Pi's configuration, the local models or Floti itself. The host did it and says so here (`agent_did`,
 * hosted/children/own.rs), at once or when the next window opens, and the
 * window shows a toast that leads to it or undoes it. No tool of that name is
 * listed to an agent.
 */
type AgentDid =
  | { did: 'started' | 'resumed'; session: number }
  | { did: 'renamed'; conversation: string; name: string; before: string | null }
  | { did: 'renamedRunning'; session: number; name: string; before: string | null }
  | { did: 'ended'; session: number; name: string; conversation: string | null; agent: string | undefined }
  | { did: 'turnStopped'; session: number; name: string }
  | { did: 'backgroundEnded'; name: string }
  | { did: 'notifySet'; session: number; name: string; level: NotifyLevel | null; before: NotifyLevel | null }
  | { did: 'pluginAdded'; path: string; name: string }
  | { did: 'pluginRemoved'; plugin: P.PluginInfo; tools: boolean }
  | { did: 'profileSaved'; profile: Profile; before: Profile | null }
  | { did: 'profileDeleted'; profile: Profile }
  | { did: 'workspaceMade'; path: string }
  | { did: 'artifactDeleted'; artifact: string; title: string }
  | { did: 'piChanged'; what: string; undo: number | null }
  | { did: 'localModelsChanged'; what: string; undo: LocalModelsUndo | null }
  | { did: 'restarted' }

/** What undoes a change of a host's local models (`LocalModelsUndo`, hosted/children/own.rs). */
export type LocalModelsUndo =
  | { do: 'options'; id: string; options: P.LocalModelOptions | null }
  | { do: 'addFolder' | 'removeFolder'; path: string }
  | { do: 'addServer' | 'removeServer'; address: string }
  | { do: 'stopDownload' }

export interface AgentDidWindow {
  /** What the window calls a session. */
  sessionName: (host: string, id: number) => string
  show: (host: string, id: number) => void
  /** Whether a past session still has the name `name`, given by hand. It rejects when its host cannot say. */
  isNamed: (host: string, conversation: string, name: string) => Promise<boolean>
  /** Names a past session, or clears its name: null once it is, else why not. */
  rename: (host: string, conversation: string, name: string | null) => Promise<string | null>
  /** What the user chose for a running session, as its host has it now. It rejects when the host cannot say. */
  choices: (host: string, id: number) => Promise<{ label: string | null; notify: NotifyLevel | null } | null>
  /** Names a running session, or clears its name. */
  renameRunning: (host: string, id: number, name: string | null) => Promise<string | null>
  /** Chooses what phones are told of a session: null for the host's default. */
  setNotify: (host: string, id: number, level: NotifyLevel | null) => Promise<string | null>
  /** Resumes ended session `id` in a panel, as it was launched where it can be: null once it is there, else why not. */
  resume: (host: string, id: number, conversation: string, agent: string | undefined) => Promise<string | null>
  /** Removes a plugin's folder from Floti, leaving its secrets. */
  removePlugin: (host: string, path: string) => Promise<string | null>
  /** Adds a removed plugin again, with the settings and switches it had. */
  restorePlugin: (host: string, plugin: P.PluginInfo, tools: boolean) => Promise<string | null>
  /** The profiles of a host, as it has them now. It rejects when the host cannot say. */
  profiles: (host: string) => Promise<readonly Profile[]>
  /** Saves over a profile as the profile editor does: null once it is, else why not. */
  saveProfile: (host: string, id: number, draft: ProfileDraft) => Promise<string | null>
  /** Puts a deleted profile back under its own id: null once it is, else why not. */
  restoreProfile: (host: string, profile: Profile) => Promise<string | null>
  deleteProfile: (host: string, id: number) => Promise<string | null>
  restoreArtifact: (host: string, artifact: string) => Promise<string | null>
  /** Undoes a change of Pi's configuration by its number: null once it is, else why not. */
  undoPi: (host: string, undo: number) => Promise<string | null>
  /** Undoes a change of a host's local models: null once it is, else why not. */
  undoLocalModels: (host: string, undo: LocalModelsUndo) => Promise<string | null>
  /** Opens a project's page. */
  openProject: (host: string, path: string) => void
  raise: (
    title: string,
    detail: string | null,
    act: (() => Promise<string | null>) | null,
    gone?: () => void,
    action?: 'Undo' | 'Resume' | 'Show'
  ) => void
}

const RENAMED_SINCE = 'That session was renamed since, so its name stays as it is.'

const NOTIFY_CHANGED_SINCE = 'Its notifications were changed since, so they stay as they are.'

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

/** Undoes a choice made for a running session, unless the user has made another since. */
async function undoChoice(
  window: AgentDidWindow,
  host: string,
  id: number,
  stands: (now: { label: string | null; notify: NotifyLevel | null }) => boolean,
  since: string,
  back: () => Promise<string | null>
): Promise<string | null> {
  try {
    const now = await window.choices(host, id)
    return now !== null && stands(now) ? await back() : since
  } catch (error) {
    return readable(error)
  }
}

const said = (text: string, isError = false): Promise<DesktopToolResult> =>
  Promise.resolve({ content: [{ type: 'text', text }], isError })

/** What a toast's Show does: it leads there, and the toast goes. */
const leadTo = (go: () => void): Promise<null> => {
  go()
  return Promise.resolve(null)
}

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null

const textOrNull = (value: unknown): string | null => (typeof value === 'string' ? value : null)

const levelOf = (value: unknown): NotifyLevel | null => NOTIFY_LEVELS.find((level) => level === value) ?? null

function localModelsUndo(given: unknown): LocalModelsUndo | null {
  if (!isRecord(given)) return null
  if (given.do === 'options' && typeof given.id === 'string')
    return { do: 'options', id: given.id, options: isRecord(given.options) ? (given.options as unknown as P.LocalModelOptions) : null }
  if ((given.do === 'addFolder' || given.do === 'removeFolder') && typeof given.path === 'string')
    return { do: given.do, path: given.path }
  if ((given.do === 'addServer' || given.do === 'removeServer') && typeof given.address === 'string')
    return { do: given.do, address: given.address }
  return given.do === 'stopDownload' ? { do: 'stopDownload' } : null
}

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
  const { did, session, name, path } = told
  if (did === 'restarted') return { did }
  if (typeof name === 'string') {
    if (typeof session === 'number') {
      if (did === 'renamedRunning') return { did, session, name, before: textOrNull(told.before) }
      if (did === 'ended')
        return { did, session, name, conversation: textOrNull(told.conversation), agent: textOrNull(told.agent) ?? undefined }
      if (did === 'turnStopped') return { did, session, name }
      if (did === 'notifySet') return { did, session, name, level: levelOf(told.level), before: levelOf(told.before) }
    }
    if (did === 'backgroundEnded') return { did, name }
    if (did === 'pluginAdded' && typeof path === 'string') return { did, path, name }
  }
  if (did === 'pluginRemoved' && isRecord(told.plugin))
    return { did, plugin: told.plugin as unknown as P.PluginInfo, tools: told.tools !== false }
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
  if (told.did === 'piChanged' && typeof told.what === 'string')
    return { did: 'piChanged', what: told.what, undo: typeof told.undo === 'number' ? told.undo : null }
  if (told.did === 'localModelsChanged' && typeof told.what === 'string')
    return { did: 'localModelsChanged', what: told.what, undo: localModelsUndo(told.undo) }
  return null
}

/**
 * Adds `plugin` again on the host behind `bridge`, with the settings it had and
 * its tools on or off as `tools` says: null once it is, else why not. It comes
 * back switched off, and is switched on last where it was on, so nothing of it
 * runs before it stands as it did.
 */
export async function restorePlugin(bridge: DesktopBridge, plugin: P.PluginInfo, tools: boolean): Promise<string | null> {
  const { path, id, enabled, settings, settingValues } = plugin
  try {
    const added = await bridge.invoke('plugins:add', { path, enabled: false, toolsEnabled: tools })
    if (added.error !== null) return added.error
    if (id !== null) {
      for (const spec of settings) {
        const value = settingValues[spec.key] ?? null
        const byDefault = 'default' in spec ? (spec.default ?? null) : null
        if (value !== null && value !== byDefault) await bridge.invoke('plugins:setSetting', { plugin: id, key: spec.key, value })
      }
    }
    if (enabled) await bridge.invoke('plugins:setEnabled', { path, enabled })
    return null
  } catch (error) {
    return readable(error)
  }
}

/** Undoes a change of the local models of `connection`'s host: null once it is, else why not. */
export async function undoLocalModels(connection: Promise<HostConnection>, undo: LocalModelsUndo): Promise<string | null> {
  try {
    const host = await connection
    if (undo.do === 'options') await host.request('localModels:setOptions', { id: undo.id, options: undo.options })
    else if (undo.do === 'stopDownload') await host.request('localModels:stopDownload', null)
    else if (undo.do === 'addServer' || undo.do === 'removeServer') {
      const { localModelServers = [] } = await host.request('settings:read', null)
      const others = localModelServers.filter((server) => server !== undo.address)
      await host.request('settings:write', { localModelServers: undo.do === 'addServer' ? [...others, undo.address] : others })
    } else {
      // The list as it is now, so that what was changed since stays.
      const { localModelFolders = [] } = await host.request('settings:read', null)
      const others = localModelFolders.filter((folder) => folder !== undo.path)
      await host.request('settings:write', { localModelFolders: undo.do === 'addFolder' ? [...others, undo.path] : others })
    }
    return null
  } catch (error) {
    return readable(error)
  }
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
    case 'renamedRunning':
      window.raise(`${who} renamed a session`, `It is now "${did.name}".`, () =>
        undoChoice(window, call.host, did.session, ({ label }) => label === did.name, RENAMED_SINCE, () =>
          window.renameRunning(call.host, did.session, did.before)
        )
      )
      break
    case 'ended': {
      const { conversation } = did
      if (conversation === null) window.raise(`${who} ended a session`, did.name, null)
      else
        window.raise(
          `${who} ended a session`,
          did.name,
          () => window.resume(call.host, did.session, conversation, did.agent),
          undefined,
          'Resume'
        )
      break
    }
    case 'turnStopped':
      window.raise(`${who} stopped a session’s turn`, did.name, () => leadTo(() => window.show(call.host, did.session)), undefined, 'Show')
      break
    case 'backgroundEnded':
      window.raise(`${who} ended a background session`, did.name, null)
      break
    case 'notifySet':
      window.raise(
        `${who} set notifications`,
        `${did.name}: ${did.level === null ? 'the default' : NOTIFY_LEVEL_LABELS[did.level]}`,
        () =>
          undoChoice(window, call.host, did.session, ({ notify }) => notify === did.level, NOTIFY_CHANGED_SINCE, () =>
            window.setNotify(call.host, did.session, did.before)
          )
      )
      break
    case 'pluginAdded':
      window.raise(`${who} added a plugin`, did.name, () => window.removePlugin(call.host, did.path))
      break
    case 'pluginRemoved':
      window.raise(`${who} removed a plugin`, did.plugin.name, () => window.restorePlugin(call.host, did.plugin, did.tools))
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
    case 'piChanged': {
      const { undo } = did
      window.raise(`${who} changed Pi`, did.what, undo === null ? null : () => window.undoPi(call.host, undo))
      break
    }
    case 'localModelsChanged': {
      const { undo } = did
      window.raise(`${who} changed local models`, did.what, undo === null ? null : () => window.undoLocalModels(call.host, undo))
      break
    }
    case 'restarted':
      window.raise(`${who} restarted Floti`, null, null)
      break
    case 'workspaceMade':
      window.raise(`${who} made a workspace`, did.path, () => leadTo(() => window.openProject(call.host, did.path)), undefined, 'Show')
      break
    default:
      window.raise(`${who} ${did.did} a session`, null, () => leadTo(() => window.show(call.host, did.session)), undefined, 'Show')
  }
  return said('Shown.')
}
