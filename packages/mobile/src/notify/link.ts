import { isHostId } from '../plugins/address'
import type { HostId } from '../runtime/types'

/** The session a notification opens (`Shown.kt` writes the link), or null. Any app may send a link, so it names a page and nothing more. */
export function readSessionLink(link: string): { hostId: HostId; sessionId: number } | null {
  const [, hostId, session] = /^floti:\/\/session\/([^/?#]+)\/([1-9]\d{0,14})$/.exec(link) ?? []
  return isHostId(hostId) ? { hostId, sessionId: Number(session) } : null
}
