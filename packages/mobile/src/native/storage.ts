import { File, Directory, Paths } from 'expo-file-system'
import * as SecureStore from 'expo-secure-store'
import { isArtifactId } from '../artifacts/address'
import type { KeptArtifact } from '../artifacts/artifacts'
import type { KeptPages, PageStore } from '../artifacts/files'
import type { LastStart } from '../launch/draft'
import { isHostId } from '../plugins/address'
import type { FileStore, Kept } from '../plugins/files'
import { folderNames, isUnder } from '../plugins/folder'
import type { KeptList } from '../plugins/plugins'
import type { HostBook, SavedHost, SessionsCache } from '../runtime/ports'
import type { HostId, HostSessions } from '../runtime/types'
import { THIS_PHONE_ONLY } from './keys'

/** The ids of the hosts there are, in the order they were added. */
const HOSTS = 'hosts'

const itemOf = (id: HostId) => `host.${id}`

async function ids(): Promise<HostId[]> {
  const saved = await SecureStore.getItemAsync(HOSTS)
  return saved ? (JSON.parse(saved) as HostId[]) : []
}

const write = (key: string, value: unknown) => SecureStore.setItemAsync(key, JSON.stringify(value), THIS_PHONE_ONLY)

/** Hosts and what they are pinned to, one item of the OS's secure storage each. */
export const hostBook: HostBook = {
  async load() {
    const items = await Promise.all((await ids()).map((id) => SecureStore.getItemAsync(itemOf(id))))
    return items.filter((item) => item !== null).map((item) => JSON.parse(item) as SavedHost)
  },
  async save(saved) {
    const { id } = saved.host
    await write(itemOf(id), saved)
    const listed = await ids()
    if (!listed.includes(id)) await write(HOSTS, [...listed, id])
  },
  async remove(id) {
    await write(
      HOSTS,
      (await ids()).filter((each) => each !== id)
    )
    await SecureStore.deleteItemAsync(itemOf(id))
  }
}

/** One file for each host in a folder that only the app can read. */
function filesIn<T>(name: string) {
  const folder = new Directory(Paths.document, name)
  const fileOf = (id: HostId) => new File(folder, `${id}.json`)
  return {
    async load(id: HostId): Promise<T | null> {
      const file = fileOf(id)
      return file.exists ? (JSON.parse(await file.text()) as T) : null
    },
    /** These two hold up everything else, for a few bytes that a frame waits on. */
    loadNow(id: HostId): T | null {
      const file = fileOf(id)
      return file.exists ? (JSON.parse(file.textSync()) as T) : null
    },
    saveNow(id: HostId, value: T): void {
      folder.create({ intermediates: true, idempotent: true })
      fileOf(id).writeSync(JSON.stringify(value))
    },
    async save(id: HostId, value: T): Promise<void> {
      folder.create({ intermediates: true, idempotent: true })
      await fileOf(id).write(JSON.stringify(value))
    },
    async remove(id: HostId): Promise<void> {
      const file = fileOf(id)
      if (file.exists) file.delete()
    }
  }
}

/** Each host's last session list. */
export const sessionsCache: SessionsCache = filesIn<HostSessions>('sessions')

const settings = filesIn<boolean>('settings')
const FIT_TO_PHONE = 'fit-to-phone'

/** Whether the user has terminals laid out for the phone. They are not until they say so. */
export const fitToPhone = {
  load: async () => (await settings.load(FIT_TO_PHONE)) ?? false,
  save: (on: boolean) => settings.save(FIT_TO_PHONE, on)
}

const sizes = filesIn<number>('settings')
const TERMINAL_TEXT = 'terminal-text'

/** The size terminals' text is read at, in dp, or null until the user chose one. */
export const terminalTextSize = {
  load: () => sizes.load(TERMINAL_TEXT),
  save: (size: number) => sizes.save(TERMINAL_TEXT, size)
}

const lists = filesIn<readonly string[]>('settings')
const TERMINAL_KEYS = 'terminal-keys'
const TERMINAL_AUTOCORRECT = 'terminal-autocorrect'

/** The keys over the keyboard in a terminal, or null until the user arranged them. */
export const terminalKeys = {
  load: () => lists.load(TERMINAL_KEYS),
  save: (keys: readonly string[]) => lists.save(TERMINAL_KEYS, keys)
}

/** Whether the keyboard corrects what is typed in a terminal. It does not until the user says so. */
export const terminalAutocorrect = {
  load: async () => (await settings.load(TERMINAL_AUTOCORRECT)) ?? false,
  save: (on: boolean) => settings.save(TERMINAL_AUTOCORRECT, on)
}

const looks = filesIn<unknown>('settings')
const APPEARANCE = 'appearance'

/** What the app is drawn in, as it was kept, or null until the user chose. */
export const appearanceKept = {
  load: () => looks.loadNow(APPEARANCE),
  save: (choice: unknown) => looks.saveNow(APPEARANCE, choice)
}

/** What the user started last on each host. */
export const lastStarts = filesIn<LastStart>('starts')

/** Each host's last plugin list. */
export const pluginLists = filesIn<KeptList>('plugin-lists')

const KEPT = 'kept.json'

/** The folder of `plugin`, or of all that is kept of `host`'s. It throws for one that is not strictly under its parent. */
function pluginFolder(host: HostId, plugin?: string): Directory {
  const names = folderNames(host, plugin)
  const all = new Directory(Paths.document, 'plugins')
  const folder = new Directory(all, ...names)
  const parent = plugin === undefined ? all : new Directory(all, host)
  if (!isUnder(folder.uri, parent.uri)) throw new Error('This is no folder of a plugin')
  return folder
}

/** Page files under the hash of what is in them, in one folder for each plugin of each host. */
export const pluginFiles: FileStore = {
  async load(host, plugin) {
    const file = new File(pluginFolder(host, plugin), KEPT)
    return file.exists ? (JSON.parse(await file.text()) as Kept) : null
  },
  async read(host, plugin, sha256) {
    const file = new File(pluginFolder(host, plugin), sha256)
    return file.exists ? await file.bytes() : null
  },
  async write(host, plugin, sha256, bytes) {
    const folder = pluginFolder(host, plugin)
    folder.create({ intermediates: true, idempotent: true })
    await new File(folder, sha256).write(bytes)
  },
  async keep(host, plugin, kept) {
    const folder = pluginFolder(host, plugin)
    folder.create({ intermediates: true, idempotent: true })
    await new File(folder, KEPT).write(JSON.stringify(kept))
    const named = new Set([KEPT, ...Object.values(kept.files).map(({ sha256 }) => sha256)])
    for (const file of folder.list()) if (!named.has(file.name)) file.delete()
  },
  async remove(host, plugin) {
    const folder = pluginFolder(host, plugin)
    if (folder.exists) folder.delete()
  }
}

/** Each host's last list of artifacts. */
export const artifactLists = filesIn<readonly KeptArtifact[]>('artifact-lists')

/** The folder of `artifact`, or of all that is kept of `host`'s. It is deleted whole, so nothing else is let near a path. */
function artifactFolder(host: HostId, artifact?: string): Directory {
  if (!isHostId(host) || (artifact !== undefined && !isArtifactId(artifact))) throw new Error('This is no folder of an artifact')
  return new Directory(Paths.document, 'artifacts', host, ...(artifact === undefined ? [] : [artifact]))
}

/** Files under the hash of what is in them, in one folder for each artifact of each host. */
export const artifactPages: PageStore = {
  async list(host) {
    const folder = artifactFolder(host)
    return folder.exists ? folder.list().map(({ name }) => name).filter(isArtifactId) : []
  },
  async load(host, artifact) {
    const file = new File(artifactFolder(host, artifact), KEPT)
    return file.exists ? (JSON.parse(await file.text()) as KeptPages) : null
  },
  async save(host, artifact, kept) {
    const folder = artifactFolder(host, artifact)
    folder.create({ intermediates: true, idempotent: true })
    await new File(folder, KEPT).write(JSON.stringify(kept))
  },
  async read(host, artifact, sha256) {
    const file = new File(artifactFolder(host, artifact), sha256)
    return file.exists ? await file.bytes() : null
  },
  async write(host, artifact, sha256, bytes) {
    const folder = artifactFolder(host, artifact)
    folder.create({ intermediates: true, idempotent: true })
    await new File(folder, sha256).write(bytes)
  },
  async remove(host, artifact) {
    const folder = artifactFolder(host, artifact)
    if (folder.exists) folder.delete()
  }
}
