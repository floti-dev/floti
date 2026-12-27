import { hostLabel } from '../../shared/plugins/origin'
import type { HostLink } from './link'
import type * as P from './protocol'

/**
 * The files of a host's artifacts, for the frames that show them
 * (`main/artifacts/protocol.ts`), read over main's own link to that host. The
 * window reads the list, the versions and the pictures over its connection.
 */

export interface ArtifactPageFile {
  status: number
  contentType: string
  body: Uint8Array
  /** What the host sends every file of the version with, its policy among them. */
  headers: Record<string, string>
}

export interface ArtifactPages {
  /** One file of a version, whole. Rejects when the host has no such version or cannot be reached. */
  file(artifact: string, version: number, path: string): Promise<ArtifactPageFile>
}

/** How many versions' headers are kept: a page asks for them with every file it loads. */
const HEADERS_KEPT = 32

export function createArtifactPages(link: Pick<HostLink, 'connection' | 'onConnected'>): ArtifactPages {
  /** A version never changes, so its headers are asked for once, until a host that may have been updated answers. */
  const headers = new Map<string, Promise<Record<string, string>>>()
  link.onConnected(() => headers.clear())

  const headersOf = (artifact: string, version: number): Promise<Record<string, string>> => {
    const key = `${artifact}/${String(version)}`
    const known = headers.get(key)
    if (known !== undefined) return known
    const asked = link
      .connection()
      .then((connection) => connection.request('artifacts:files', { artifact, version }))
      .then((files) =>
        Object.fromEntries(Object.entries(files.headers).filter((entry): entry is [string, string] => entry[1] !== undefined))
      )
    headers.set(key, asked)
    asked.catch(() => {
      if (headers.get(key) === asked) headers.delete(key)
    })
    for (const oldest of headers.keys()) {
      if (headers.size <= HEADERS_KEPT) break
      headers.delete(oldest)
    }
    return asked
  }

  return {
    async file(artifact, version, path) {
      const sent = await headersOf(artifact, version)
      const connection = await link.connection()
      const piece = (offset: number): Promise<P.ArtifactFile> =>
        connection.request('artifacts:file', { artifact, version, path, offset })
      const first = await piece(0)
      const pieces = [first.body]
      let received = first.body.length
      while (first.status === 200 && received < first.totalBytes) {
        const next = await piece(received)
        if (next.status !== 200 || next.body.length === 0) throw new Error(`${path} could not be read whole.`)
        pieces.push(next.body)
        received += next.body.length
      }
      return { status: first.status, contentType: first.contentType, body: Buffer.concat(pieces), headers: sent }
    }
  }
}

/** Each remote host's artifact pages, on that host's own link. */
export interface RemoteArtifactPages {
  attach(id: string, link: HostLink): { stop(): void }
  /** The pages of the host whose origin label is `label`, or null when no attached host has it. */
  byLabel(label: string): ArtifactPages | null
}

export function createRemoteArtifactPages(): RemoteArtifactPages {
  const hosts = new Map<string, ArtifactPages>()
  return {
    attach(id, link) {
      const pages = createArtifactPages(link)
      hosts.set(id, pages)
      return {
        stop() {
          if (hosts.get(id) === pages) hosts.delete(id)
        }
      }
    },
    byLabel(label) {
      for (const [id, pages] of hosts) if (hostLabel(id) === label) return pages
      return null
    }
  }
}
