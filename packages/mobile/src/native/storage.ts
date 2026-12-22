import { File, Directory, Paths } from 'expo-file-system'
import * as SecureStore from 'expo-secure-store'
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

const FOLDER = new Directory(Paths.document, 'sessions')

const fileOf = (id: HostId) => new File(FOLDER, `${id}.json`)

/** Each host's last session list, in a file of its own that only the app can read. */
export const sessionsCache: SessionsCache = {
  async load(id) {
    const file = fileOf(id)
    return file.exists ? (JSON.parse(await file.text()) as HostSessions) : null
  },
  async save(id, sessions) {
    FOLDER.create({ intermediates: true, idempotent: true })
    await fileOf(id).write(JSON.stringify(sessions))
  },
  async remove(id) {
    const file = fileOf(id)
    if (file.exists) file.delete()
  }
}
