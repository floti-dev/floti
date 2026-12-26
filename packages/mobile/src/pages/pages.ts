import { isLoopbackUrl } from '../../../core/src/browser/reach'
import { familyOf } from '../hosts/family'
import { explain } from '../hosts/problems'
import type { HostRuntime, HostSession, HostsRuntime } from '../runtime/types'

/** A link to a server on the computer itself. */
export interface LocalLink {
  readonly port: number
  /** Its address with the port the phone has for it. */
  at(local: number): string
}

/** What a server on every address prints, which a browser can reach only as this computer. */
const EVERY_ADDRESS = new Set(['0.0.0.0', '[::]'])

/** `url` as a link to a server on the computer itself, or null for any other. */
export function localLink(url: string): LocalLink | null {
  let link: URL
  try {
    link = new URL(url)
  } catch {
    return null
  }
  const { protocol, hostname, port, pathname, search, hash } = link
  if (protocol !== 'http:' && protocol !== 'https:') return null
  if (!isLoopbackUrl(url) && !EVERY_ADDRESS.has(hostname)) return null
  // The phone listens on 127.0.0.1 only.
  const host = hostname === '127.0.0.1' ? hostname : 'localhost'
  return {
    port: Number(port) || (protocol === 'https:' ? 443 : 80),
    at: (local) => `${protocol}//${host}:${local}${pathname}${search}${hash}`
  }
}

/** A session's port, open at the phone's loopback. */
export interface OpenPort {
  /** The session that listens on it. */
  readonly session: number
  readonly local: number
  close(): void
}

/** Why a port was not opened. */
export class NotOpened extends Error {
  constructor(readonly kind: 'notListening' | 'offline' | 'noFreePort') {
    super(kind)
    this.name = 'NotOpened'
  }
}

interface PagesPorts {
  /** Opens `port` of the first of `sessions` that listens on it. Rejects with `NotOpened`. */
  readonly open: (host: string, sessions: readonly number[], port: number) => Promise<OpenPort>
  /** Opens the phone's browser over the app, its bar in `ground`. */
  readonly show: (address: string, ground: string) => Promise<void>
}

/** The page of a session's server in the phone's browser. There is one at a time, and its port is open only while it is. */
export class Pages {
  #shown: { readonly port: OpenPort; readonly unfollow: () => void } | null = null

  constructor(
    private readonly hosts: HostsRuntime,
    private readonly ports: PagesPorts
  ) {}

  /**
   * Shows `link`, tapped in `sessionId`, or in a plain terminal of `host` for null. Answers why it could not, or
   * null, also once `signal` says that it is wanted no more.
   */
  async open(host: HostRuntime, sessionId: number | null, link: LocalLink, ground: string, signal: AbortSignal): Promise<string | null> {
    const { name } = host.host.get()
    const away = `${name} isn’t connected`
    const state = host.state.get()
    if (state.state === 'offline') return explain(state.problem, host.host.get()).title
    if (state.state !== 'online') return away
    let port: OpenPort
    try {
      port = await this.ports.open(host.id, askedOf(host.sessions.get().list, sessionId), link.port)
    } catch (error) {
      if (signal.aborted) return null
      switch (error instanceof NotOpened ? error.kind : null) {
        case 'notListening':
          return `No session serves port ${link.port}`
        case 'offline':
          return away
        default:
          return 'Couldn’t open the page'
      }
    }
    if (signal.aborted) {
      port.close()
      return null
    }
    this.#keep(host, port)
    try {
      await this.ports.show(link.at(port.local), ground)
      return null
    } catch {
      if (this.#shown?.port === port) this.close()
      return 'Couldn’t open the page'
    }
  }

  /** The user left the page: nothing listens on the phone from here on. */
  close(): void {
    this.#shown?.unfollow()
    this.#shown?.port.close()
    this.#shown = null
  }

  /** Has `port` open until its session has ended or its host was removed. */
  #keep(host: HostRuntime, port: OpenPort): void {
    this.close()
    const look = () => {
      const { list, current } = host.sessions.get()
      const ended = current === true && !list.some(({ id }) => id === port.session)
      if (ended || this.hosts.get(host.id) !== host) this.close()
    }
    const following = [host.sessions.subscribe(look), this.hosts.hosts.subscribe(look)]
    this.#shown = { port, unfollow: () => following.forEach((stop) => stop()) }
    look()
  }
}

/** The sessions to look for a server in: the one the link was in, then its family, then the rest. */
function askedOf(list: readonly HostSession[], sessionId: number | null): readonly number[] {
  const near = sessionId === null ? [] : [...list.filter(({ id }) => id === sessionId), ...familyOf(list, sessionId)]
  return [...new Set([...near, ...list].map(({ id }) => id))]
}
