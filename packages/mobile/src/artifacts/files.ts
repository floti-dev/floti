/**
 * The pages of one host's artifacts, as the phone keeps them. A version never
 * changes, so a file that was fetched once is not asked for again, by this
 * version or by another with the same one.
 */
import type { ArtifactFiles as VersionFiles } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { fileOf, refusal, type Served } from '../plugins/serve'
import type { Clock } from '../runtime/ports'
import { type HostId, type HostRuntime, RequestFailed } from '../runtime/types'
import { isArtifactId } from './address'

/** The most kept of one host. What was opened longest ago goes first. */
export const KEPT_MAX = 256 * 1024 * 1024

export interface KeptFile {
  /** What it is kept under: the SHA-256 of what is in it, as its host said. */
  readonly sha256: string
  readonly bytes: number
  /** As its host served it, or null until it was fetched. */
  contentType: string | null
}

/** One version: which of its files is the page, and what goes with each. */
export interface KeptVersion {
  readonly entry: string
  readonly headers: Readonly<Record<string, string>>
  readonly files: Readonly<Record<string, KeptFile>>
}

/** What is kept of one artifact. */
export interface KeptPages {
  /** When it was last opened, epoch ms. */
  openedAt: number
  readonly versions: Record<number, KeptVersion>
}

/** Where they are kept, by host and artifact. */
export interface PageStore {
  /** The artifacts something is kept of. */
  list(host: HostId): Promise<readonly string[]>
  load(host: HostId, artifact: string): Promise<KeptPages | null>
  save(host: HostId, artifact: string, kept: KeptPages): Promise<void>
  read(host: HostId, artifact: string, sha256: string): Promise<Uint8Array | null>
  write(host: HostId, artifact: string, sha256: string, bytes: Uint8Array): Promise<void>
  /** Deletes what is kept of an artifact, or of a whole host. */
  remove(host: HostId, artifact?: string): Promise<void>
}

type Asks = Pick<HostRuntime, 'id' | 'request' | 'host'>

export class ArtifactPages {
  readonly #kept = new Map<string, Promise<KeptPages>>()
  readonly #fetching = new Map<string, Promise<Served>>()
  /** Each write to the store after the one before. */
  #storing: Promise<void> = Promise.resolve()
  #over = false

  constructor(
    private readonly host: Asks,
    private readonly store: PageStore,
    private readonly clock: Clock
  ) {}

  /** What a version is made of, from the phone where it was opened before. Rejects with the host's `RequestFailed`. */
  async open(artifact: string, version: number): Promise<KeptVersion> {
    if (!isArtifactId(artifact)) throw new RequestFailed('bad', null, 'This is not the id of an artifact')
    const kept = await this.#keptOf(artifact)
    const known = kept.versions[version]
    const files = known ?? keptVersion(await this.host.request('artifacts:files', { artifact, version }))
    kept.versions[version] ??= files
    kept.openedAt = this.clock.now()
    void this.#save(artifact).then(() => this.#trim(artifact))
    return files
  }

  /** What a page asked its origin for: `asked` is the address's path, and only a file its version lists is there. */
  async read(artifact: string, version: number, asked: string): Promise<Served> {
    const path = fileOf(asked)
    const files = (await this.#keptOf(artifact)).versions[version]?.files
    const file = path !== null && files && Object.hasOwn(files, path) ? files[path] : undefined
    if (path === null || !file) return refusal(404, 'Not found')
    if (file.contentType !== null) {
      const body = await this.#stored(artifact, file)
      if (body) return { status: 200, contentType: file.contentType, body }
    }
    const key = `${artifact} ${version} ${path}`
    let fetching = this.#fetching.get(key)
    if (!fetching) {
      fetching = this.#fetch(artifact, version, path, file).finally(() => this.#fetching.delete(key))
      this.#fetching.set(key, fetching)
    }
    return fetching
  }

  async #fetch(artifact: string, version: number, path: string, file: KeptFile): Promise<Served> {
    const { id } = this.host
    // Another version may have fetched it.
    const same = await this.#sameAs(artifact, file)
    if (same) {
      file.contentType = same.contentType
      void this.#save(artifact)
      return same
    }
    let served: Served
    try {
      served = await this.#ask({ artifact, version, path }, file.bytes)
    } catch (error) {
      if (error instanceof RequestFailed && error.kind === 'offline') {
        return refusal(503, `Not connected to ${this.host.host.get().name}`)
      }
      return refusal(500, error instanceof Error ? error.message : String(error))
    }
    if (served.status !== 200 || !this.#kept.has(artifact)) return served
    this.#storing = this.#storing.then(async () => {
      if (this.#over || !this.#kept.has(artifact)) return
      await this.store.write(id, artifact, file.sha256, served.body)
      file.contentType = served.contentType
      // One that could not be kept is asked for again.
    }).catch(() => {})
    void this.#save(artifact)
    return served
  }

  /** What is kept of a file, or null for one that was cut short as it was written. */
  async #stored(artifact: string, { sha256, bytes }: KeptFile): Promise<Uint8Array | null> {
    const body = await this.store.read(this.host.id, artifact, sha256).catch(() => null)
    return body?.length === bytes ? body : null
  }

  /** The same file as another version of the artifact had it. */
  async #sameAs(artifact: string, { sha256 }: KeptFile): Promise<Served | null> {
    const { versions } = await this.#keptOf(artifact)
    const same = Object.values(versions)
      .flatMap(({ files }) => Object.values(files))
      .find((each) => each.sha256 === sha256 && each.contentType !== null)
    const body = same && (await this.#stored(artifact, same))
    return same?.contentType != null && body ? { status: 200, contentType: same.contentType, body } : null
  }

  /** The whole file, which comes in pieces, and is as long as its version says. */
  async #ask(file: { artifact: string; version: number; path: string }, bytes: number): Promise<Served> {
    let whole = new Uint8Array(0)
    for (;;) {
      const { status, contentType, totalBytes, body } = await this.host.request('artifacts:file', { ...file, offset: whole.length })
      if (status !== 200) return { status, contentType, body }
      const length = whole.length + body.length
      if (totalBytes !== bytes || length > bytes || (body.length === 0 && length < bytes)) throw new Error('This file came incomplete')
      if (length === body.length && length === bytes) return { status, contentType, body }
      if (whole.length === 0) whole = new Uint8Array(new ArrayBuffer(bytes), 0, 0)
      const read = new Uint8Array(whole.buffer, 0, length)
      read.set(body, whole.length)
      whole = read
      if (length === bytes) return { status, contentType, body: whole }
    }
  }

  /** Lets go of what is kept of every artifact but `there`: the rest were deleted on the host. */
  async only(there: readonly string[]): Promise<void> {
    const kept = await this.store.list(this.host.id).catch(() => [])
    const gone = new Set([...kept, ...this.#kept.keys()].filter((id) => !there.includes(id)))
    for (const artifact of gone) await this.#forget(artifact)
  }

  /** Keeps nothing more, and deletes all there is: the user removed the host. */
  async remove(): Promise<void> {
    this.#over = true
    await this.#storing
    await this.store.remove(this.host.id)
  }

  #keptOf(artifact: string): Promise<KeptPages> {
    let kept = this.#kept.get(artifact)
    if (!kept) {
      kept = this.store.load(this.host.id, artifact).then(
        (pages) => pages ?? { openedAt: 0, versions: {} },
        () => ({ openedAt: 0, versions: {} })
      )
      this.#kept.set(artifact, kept)
    }
    return kept
  }

  #save(artifact: string): Promise<void> {
    return (this.#storing = this.#storing
      .then(async () => {
        const kept = this.#kept.get(artifact)
        if (kept && !this.#over) await this.store.save(this.host.id, artifact, await kept)
      })
      .catch(() => {}))
  }

  #forget(artifact: string): Promise<void> {
    this.#kept.delete(artifact)
    return (this.#storing = this.#storing.then(() => this.store.remove(this.host.id, artifact)).catch(() => {}))
  }

  /** Makes room, for all but the one that was just opened. */
  async #trim(opened: string): Promise<void> {
    const ids = await this.store.list(this.host.id).catch(() => [])
    const all = await Promise.all(ids.map(async (artifact) => ({ artifact, kept: await this.#keptOf(artifact) })))
    all.sort((a, b) => b.kept.openedAt - a.kept.openedAt)
    let bytes = 0
    for (const { artifact, kept } of all) {
      bytes += sizeOf(kept)
      if (bytes > KEPT_MAX && artifact !== opened) await this.#forget(artifact)
    }
  }
}

function keptVersion({ entry, headers, files }: VersionFiles): KeptVersion {
  return {
    entry,
    headers: Object.fromEntries(Object.entries(headers).flatMap(([name, value]) => (value === undefined ? [] : [[name, value]]))),
    files: Object.fromEntries(
      // It names a file on the phone.
      files.flatMap(({ path, sha256, bytes }) => (/^[0-9a-f]{64}$/.test(sha256) ? [[path, { sha256, bytes, contentType: null }]] : []))
    )
  }
}

function sizeOf({ versions }: KeptPages): number {
  const files = Object.values(versions).flatMap((version) => Object.values(version.files))
  const fetched = new Map(files.flatMap(({ sha256, bytes, contentType }) => (contentType === null ? [] : [[sha256, bytes]])))
  return [...fetched.values()].reduce((sum, bytes) => sum + bytes, 0)
}
