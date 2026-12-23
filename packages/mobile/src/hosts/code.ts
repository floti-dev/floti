import type { HostCode, HostId, HostsRuntime } from '../runtime/types'

/** What a text read as a code comes to: a host to add, one that is there to connect anew, or what is wrong with it. */
export type CodeRead =
  | { readonly add: HostCode }
  | { readonly renew: HostId; readonly code: HostCode }
  | { readonly says: string }

export function whatToDo(read: HostCode | 'notACode' | 'newer', hosts: Pick<HostsRuntime, 'withKey'>): CodeRead {
  if (read === 'notACode') return { says: 'This isn’t a Floti code' }
  if (read === 'newer') return { says: 'This app needs an update' }
  const there = hosts.withKey(read.flotiHostKey)
  if (!there) return { add: read }
  const { door, name } = there.host.get()
  return door ? { renew: there.id, code: read } : { says: `${name} is already added` }
}
