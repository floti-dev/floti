import { isHostId } from '../plugins/address'
import type { HostId } from '../runtime/types'

export interface SessionPage {
  readonly hostId: HostId
  readonly sessionId: number
  /** The view it opens at, where the link names one. */
  readonly view?: 'terminal'
}

/** The session a notification opens (`Shown.kt` and `Note.swift` write the link), or null. Any app may send a link, so it names a page and nothing more. */
export function readSessionLink(link: string): SessionPage | null {
  const [, hostId, session, terminal] = /^floti:\/\/session\/([^/?#]+)\/([1-9]\d{0,14})(\/terminal)?$/.exec(link) ?? []
  if (!isHostId(hostId)) return null
  return { hostId, sessionId: Number(session), ...(terminal && { view: 'terminal' as const }) }
}
