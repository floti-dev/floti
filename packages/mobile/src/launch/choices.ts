import type {
  AgentSummary,
  AgentsListing,
  BackendDescriptor,
  CachedProject,
  DetectedShell,
  Profile,
  Project,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { programName } from '../../../core/src/terminals/title'
import { folderName } from '../hosts/home'
import type { HostRuntime } from '../runtime/types'

/** A folder a session can start in. */
export interface Folder {
  readonly path: string
  readonly name: string
  /** False for one the user typed, which the host has not found as a project. */
  readonly isProject: boolean
}

export interface Role {
  readonly name: string
  readonly detail: string
  /** The role as its host reads it, or null for one that cannot be started, whose `detail` says why. */
  readonly runs: AgentSummary | null
}

export type Shell = Pick<DetectedShell, 'path' | 'label'>

/** What a host offers a new session or terminal. */
export interface Choices {
  /** Those worked in last come first. */
  readonly folders: readonly Folder[]
  readonly roles: readonly Role[]
  readonly profiles: readonly Profile[]
  /** The programs it has, in its order. */
  readonly programs: readonly BackendDescriptor[]
  /** The one a start that names none runs on, or null where the host does not say. */
  readonly startsOn: string | null
  /** The shells a plain terminal can run there. */
  readonly shells: readonly Shell[]
  /** The one it runs where none is named, or null where the host did not say. */
  readonly shell: string | null
  /** The user's home folder there, or null where it could not be read. */
  readonly home: string | null
}

type Asked = Pick<HostRuntime, 'request'>

/** Asks a host for what it offers. Rejects with `RequestFailed`. */
export async function readChoices(host: Asked, welcome: Welcome): Promise<Choices> {
  const [listing, profiles, projects, worked, shells, home] = await Promise.all([
    host.request('agents:list', null),
    host.request('profile:list', null),
    host.request('discovery:cached', null),
    readWorked(host),
    readShells(host),
    // Without it paths are shown whole.
    host.request('app:info', null).then(
      (info) => info.home,
      () => null
    )
  ])
  return {
    folders: foldersOf(projects, worked),
    roles: rolesOf(listing),
    profiles: inOrder(profiles),
    programs: programsOf(listing, welcome),
    startsOn: listing.startsOn ?? null,
    ...shells,
    home
  }
}

/**
 * Reads what a host offers, and again whenever it says `agents:changed`: a
 * program or its models read after it answered, or an agent file. Only the
 * newest read is told. Returns what stops it.
 */
export function followChoices(
  host: Pick<HostRuntime, 'request' | 'subscribe'>,
  welcome: Welcome,
  told: (choices: Choices) => void,
  failed: (error: unknown) => void
): () => void {
  let newest = 0
  const read = () => {
    const mine = ++newest
    readChoices(host, welcome).then(
      (choices) => {
        if (mine === newest) told(choices)
      },
      (error: unknown) => {
        if (mine === newest) failed(error)
      }
    )
  }
  const following = host.subscribe('agents:changed', null, { event: read })
  read()
  return () => {
    newest += 1
    following.unsubscribe()
  }
}

/** The shells a host found, with the one its settings choose, which it may not have looked for. A session starts without them. */
async function readShells(host: Asked): Promise<Pick<Choices, 'shells' | 'shell'>> {
  const [found, chosen] = await Promise.all([
    host.request('pterm:shells', null).catch(() => []),
    host.request('settings:read', null).then(
      ({ terminalShell }) => terminalShell,
      () => null
    )
  ])
  if (chosen === null) return { shells: found, shell: found[0]?.path ?? null }
  const listed = found.find(({ path }) => sameCase(path) === sameCase(chosen))
  if (listed) return { shells: found, shell: listed.path }
  return { shells: [{ path: chosen, label: programName(chosen) }, ...found], shell: chosen }
}

/** Has a host look for its projects again: what it answers at first is from its last look. */
export async function lookForFolders(host: Asked): Promise<readonly Folder[]> {
  const [{ projects }, worked] = await Promise.all([
    host.request('discovery:scan', { includeGit: false }),
    readWorked(host)
  ])
  return foldersOf(projects, worked)
}

/** When each folder was last worked in. It only orders them, so a host that cannot say is gone without. */
function readWorked(host: Asked): Promise<ReadonlyMap<string, number>> {
  return host.request('history:projects', null).then(
    (projects) => new Map(projects.map(({ project, lastAt }) => [sameCase(project), lastAt])),
    () => new Map()
  )
}

function foldersOf(
  projects: readonly (Project | CachedProject)[],
  worked: ReadonlyMap<string, number>
): readonly Folder[] {
  const at = ({ path }: Folder) => worked.get(sameCase(path)) ?? 0
  return projects
    .map(({ path, name }) => ({ path, name, isProject: true }))
    .sort((a, b) => at(b) - at(a) || byName(a, b))
}

/** The default the host makes itself, with no file, is what a session with no role gets. */
function rolesOf({ agents, bad }: AgentsListing): readonly Role[] {
  return [
    ...agents
      .filter(({ name, file }) => file !== null || name !== 'default')
      .map((agent): Role => {
        const runs = agent.backends.length > 0
        return {
          name: agent.name,
          detail: runs ? agent.description : (agent.cannotRun ?? 'No program here can run it.'),
          runs: runs ? agent : null
        }
      }),
    ...bad.map(
      ({ name, problems }): Role => ({ name, detail: problems.map(({ message }) => message).join(' '), runs: null })
    )
  ]
}

function programsOf({ installed, found }: AgentsListing, { backends }: Welcome): readonly BackendDescriptor[] {
  return (installed ?? backends)
    .filter(({ features }) => features.some((feature) => feature !== 'run'))
    .filter(({ id }) => found?.includes(id) ?? true)
}

/** The pinned ones first, as the desktop lists them. */
function inOrder(profiles: readonly Profile[]): readonly Profile[] {
  const pinned = ({ pinnedOrder }: Profile) => pinnedOrder ?? Number.MAX_SAFE_INTEGER
  return [...profiles].sort((a, b) => pinned(a) - pinned(b) || byName(a, b))
}

/** The folders `typed` finds: by name first, then by path. A whole path is offered as it is. */
export function searchFolders({ folders, home }: Choices, typed: string): readonly Folder[] {
  const query = typed.trim().toLowerCase()
  if (query === '') return folders
  const path = slashed(query)
  const rank = (folder: Folder) => {
    const at = folder.name.toLowerCase().indexOf(query)
    if (at >= 0) return at === 0 ? 0 : 1
    const shown = [folder.path, shortPath(folder.path, home)]
    return shown.some((each) => slashed(each.toLowerCase()).includes(path)) ? 2 : 3
  }
  const found = [0, 1, 2].flatMap((tier) => folders.filter((folder) => rank(folder) === tier))
  const whole = wholePath(typed.trim(), home)
  if (whole === null || folders.some((folder) => sameCase(folder.path) === sameCase(whole))) return found
  return [...found, { path: whole, name: folderName(whole), isProject: false }]
}

/** `typed` as a path from the root, or null when it is not one. */
function wholePath(typed: string, home: string | null): string | null {
  if (/^~([\\/]|$)/.test(typed)) return home === null ? null : home + typed.slice(1)
  return /^(\/|\\\\|[a-z]:[\\/])/i.test(typed) ? typed : null
}

/** A path from `~` where it is in the home folder. For showing only. */
export function shortPath(path: string, home: string | null): string {
  if (!home) return path
  const root = home.replace(/[\\/]+$/, '')
  if (sameCase(path) === sameCase(root)) return '~'
  const inside = sameCase(path).startsWith(sameCase(root)) && /[\\/]/.test(path.charAt(root.length))
  return inside ? `~${path.slice(root.length)}` : path
}

/** Where a folder is, for a line that says its name after: the folder over it, or its whole path where that does not end in its name. */
export function placeOf({ path, name }: Pick<Folder, 'path' | 'name'>, home: string | null): string {
  const short = shortPath(path, home)
  const parts = /^(.*)[\\/]([^\\/]+)[\\/]*$/.exec(short)
  if (!parts || sameCase(parts[2] ?? '') !== sameCase(name)) return short
  return parts[1] || short.slice(0, 1)
}

/** Two spellings of a path are one folder, whatever their case, as the desktop has it. */
export function sameCase(path: string): string {
  return path.toLowerCase()
}

const slashed = (path: string) => path.replace(/\\/g, '/')

const byName = (a: { name: string }, b: { name: string }) =>
  a.name.toLowerCase().localeCompare(b.name.toLowerCase())
