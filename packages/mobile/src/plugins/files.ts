/**
 * A plugin's page files, from its host and as the phone keeps them. What is
 * kept is only what `plugins:files` names, under the hash that covers it: never
 * a file served from elsewhere in the plugin's folder, and never what a page's
 * calls returned.
 */
import type { PluginFiles } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type HostId, type HostRuntime, RequestFailed } from '../runtime/types'
import { refusal, type Served } from './serve'

/** The most kept of one plugin. One with more is read from its host each time. */
export const KEPT_MAX = 64 * 1024 * 1024

export interface KeptFile {
  /** What it is kept under: the SHA-256 of what is in it, as its host said. */
  readonly sha256: string
  readonly contentType: string
}

/** Everything kept of one plugin, all of it of one `contentHash`. */
export interface Kept {
  readonly contentHash: string
  readonly files: Readonly<Record<string, KeptFile>>
}

/** Where files are kept, by host and plugin. */
export interface FileStore {
  load(host: HostId, plugin: string): Promise<Kept | null>
  read(host: HostId, plugin: string, sha256: string): Promise<Uint8Array | null>
  write(host: HostId, plugin: string, sha256: string, bytes: Uint8Array): Promise<void>
  /** Makes `kept` what there is, and deletes every file it does not name. */
  keep(host: HostId, plugin: string, kept: Kept): Promise<void>
  /** Deletes what is kept of a plugin, or of a whole host. */
  remove(host: HostId, plugin?: string): Promise<void>
}

type Asks = Pick<HostRuntime, 'id' | 'request' | 'host'>

export class PageFiles {
  #kept: Promise<Kept | null> | null = null
  #fetching: Promise<void> | null = null
  #over = false

  constructor(
    private readonly host: Asks,
    private readonly plugin: string,
    private readonly store: FileStore
  ) {}

  kept(): Promise<Kept | null> {
    return (this.#kept ??= this.store.load(this.host.id, this.plugin).catch(() => null))
  }

  /**
   * One file of the pages, at `contentHash`: null when the host has not said
   * what it is now, as when it is away, and what is kept is all there is.
   */
  async read(path: string, contentHash: string | null | undefined): Promise<Served> {
    const kept = await this.kept()
    if (kept && (contentHash === null || contentHash === kept.contentHash)) {
      const file = Object.hasOwn(kept.files, path) ? kept.files[path] : undefined
      const body = file && (await this.store.read(this.host.id, this.plugin, file.sha256).catch(() => null))
      if (file && body) return { status: 200, contentType: file.contentType, body }
    }
    try {
      return await this.#ask(path)
    } catch (error) {
      if (error instanceof RequestFailed && error.kind === 'offline') {
        return refusal(503, `Not connected to ${this.host.host.get().name}`)
      }
      return refusal(500, error instanceof Error ? error.message : String(error))
    }
  }

  /** Keeps nothing more: the plugin is gone, and what was kept of it with it. */
  end(): void {
    this.#over = true
  }

  /** Keeps every file of the pages at `contentHash`, for when the host is away. Asked again while it does so, it does it once. */
  fetchAhead(contentHash: string): Promise<void> {
    return (this.#fetching ??= this.#fetch(contentHash).finally(() => (this.#fetching = null)))
  }

  async #fetch(contentHash: string): Promise<void> {
    const { id } = this.host
    const before = await this.kept()
    if (before?.contentHash === contentHash) return
    const listed = await this.host.request('plugins:files', { plugin: this.plugin })
    // It moved since the host listed the plugin: the list that says so is on its way.
    if (listed.contentHash !== contentHash || sizeOf(listed) > KEPT_MAX) return
    const had = new Map(Object.values(before?.files ?? {}).map((file) => [file.sha256, file]))
    const files: Record<string, KeptFile> = Object.create(null) as Record<string, KeptFile>
    for (const { path, sha256, bytes } of listed.files) {
      // It names a file on the phone.
      if (!/^[0-9a-f]{64}$/.test(sha256)) return
      const same = had.get(sha256)
      if (same) {
        files[path] = same
        continue
      }
      const file = await this.#ask(path)
      if (this.#over || file.status !== 200 || file.body.length !== bytes) return
      await this.store.write(id, this.plugin, sha256, file.body)
      had.set(sha256, (files[path] = { sha256, contentType: file.contentType }))
    }
    // What was read is of this hash only if the pages did not change meanwhile.
    if ((await this.host.request('plugins:files', { plugin: this.plugin })).contentHash !== contentHash) return
    if (this.#over) return
    const kept = { contentHash, files }
    await this.store.keep(id, this.plugin, kept)
    this.#kept = Promise.resolve(kept)
  }

  /** The whole file, which comes in pieces. */
  async #ask(path: string): Promise<Served> {
    const pieces: Uint8Array[] = []
    for (;;) {
      const offset = pieces.reduce((length, piece) => length + piece.length, 0)
      const piece = await this.host.request('plugins:file', { plugin: this.plugin, path, offset })
      const { status, contentType, totalBytes, body } = piece
      if (status !== 200) return { status, contentType, body }
      pieces.push(body)
      if (offset + body.length >= totalBytes || body.length === 0) return { status, contentType, body: joined(pieces) }
    }
  }
}

const sizeOf = ({ files }: PluginFiles) => files.reduce((sum, { bytes }) => sum + bytes, 0)

function joined(pieces: readonly Uint8Array[]): Uint8Array {
  const [only] = pieces
  if (only && pieces.length === 1) return only
  const all = new Uint8Array(pieces.reduce((length, piece) => length + piece.length, 0))
  let at = 0
  for (const piece of pieces) {
    all.set(piece, at)
    at += piece.length
  }
  return all
}
