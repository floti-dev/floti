import { describe, expect, it } from 'vitest'
import { Cell } from '../runtime/store'
import { HOST } from '../runtime/testkit'
import { RequestFailed } from '../runtime/types'
import { type FileStore, KEPT_MAX, type Kept, PageFiles } from './files'

const bytes = (text: string) => new TextEncoder().encode(text)
const text = (body: Uint8Array) => new TextDecoder().decode(body)
/** Stands for a file's SHA-256: another for other contents. */
const shaOf = (contents: string) => [...bytes(contents)].map((b) => b.toString(16).padStart(2, '0')).join('').padEnd(64, '0').slice(0, 64)

class Store implements FileStore {
  readonly blobs = new Map<string, Uint8Array>()
  kept: Kept | null = null
  load = async () => this.kept
  read = async (_host: string, _plugin: string, sha: string) => this.blobs.get(sha) ?? null
  write = async (_host: string, _plugin: string, sha: string, body: Uint8Array) => void this.blobs.set(sha, body)
  keep = async (_host: string, _plugin: string, kept: Kept) => {
    this.kept = kept
    const named = new Set(Object.values(kept.files).map(({ sha256 }) => sha256))
    for (const sha of this.blobs.keys()) if (!named.has(sha)) this.blobs.delete(sha)
  }
  remove = async () => {}
}

/** A host serving `listed`, and `unlisted` from outside the pages' folders, in pieces of `piece` bytes. */
function host(listed: Record<string, string>, unlisted: Record<string, string> = {}, piece = 4) {
  const it = { hash: 'one', listed, asked: [] as string[], online: true, sizes: null as number | null }
  const request = async (channel: string, payload: { path?: string; offset?: number }) => {
    if (!it.online) throw new RequestFailed('offline', null, 'the host is not connected')
    if (channel === 'plugins:files') {
      const files = Object.entries(it.listed).map(([path, contents]) => ({
        path,
        bytes: it.sizes ?? bytes(contents).length,
        sha256: shaOf(contents)
      }))
      return { contentHash: it.hash, files }
    }
    const { path = '', offset = 0 } = payload
    it.asked.push(`${path}@${offset}`)
    const contents = it.listed[path] ?? unlisted[path]
    if (contents === undefined) return { status: 404, contentType: 'text/plain', totalBytes: 2, body: bytes('no') }
    const whole = bytes(contents)
    return { status: 200, contentType: 'text/x', totalBytes: whole.length, body: whole.slice(offset, offset + piece) }
  }
  return Object.assign(it, { id: HOST.id, host: new Cell(HOST), request: request as never })
}

describe("a plugin's page files", () => {
  it('come whole from the host, however many pieces they are', async () => {
    const from = host({ 'a.js': '0123456789' })
    const file = await new PageFiles(from, 'tasks', new Store()).read('a.js', 'one')
    expect(text(file.body)).toBe('0123456789')
    expect(from.asked).toEqual(['a.js@0', 'a.js@4', 'a.js@8'])
  })

  it('open from the phone once kept, with the host there or away', async () => {
    const from = host({ 'a.html': 'page', 'b.js': 'code' }, { 'lib.js': 'other' })
    const store = new Store()
    const files = new PageFiles(from, 'tasks', store)
    await files.fetchAhead('one')
    from.asked.length = 0
    expect(text((await files.read('a.html', 'one')).body)).toBe('page')
    expect(from.asked).toEqual([])
    from.online = false
    expect(text((await new PageFiles(from, 'tasks', store).read('b.js', null)).body)).toBe('code')
  })

  it('that the host does not name are never kept, and are missing with it away', async () => {
    const from = host({ 'a.html': 'page' }, { 'lib.js': 'other' })
    const store = new Store()
    const files = new PageFiles(from, 'tasks', store)
    await files.fetchAhead('one')
    expect(text((await files.read('lib.js', 'one')).body)).toBe('other')
    from.online = false
    expect(await files.read('lib.js', null)).toMatchObject({ status: 503 })
    expect(Object.keys(store.kept?.files ?? {})).toEqual(['a.html'])
    expect(store.blobs.size).toBe(1)
  })

  it('are never the last ones once the host has others', async () => {
    const from = host({ 'a.html': 'page', 'b.js': 'code' })
    const store = new Store()
    const files = new PageFiles(from, 'tasks', store)
    await files.fetchAhead('one')
    Object.assign(from, { hash: 'two', listed: { 'a.html': 'new', 'b.js': 'code' } })
    expect(text((await files.read('a.html', 'two')).body)).toBe('new')
    from.asked.length = 0
    await files.fetchAhead('two')
    // What did not change is not asked for again.
    expect(from.asked).toEqual(['a.html@0'])
    expect(store.kept?.contentHash).toBe('two')
    expect([...store.blobs.values()].map(text).sort()).toEqual(['code', 'new'])
  })

  it('are not kept when they changed while they were read, or are too many', async () => {
    const store = new Store()
    const moving = host({ 'a.html': 'page' })
    const ask = moving.request as (channel: string, payload: object) => Promise<unknown>
    moving.request = (async (channel: string, payload: object) => {
      const answer = await ask(channel, payload)
      if (channel === 'plugins:file') moving.hash = 'two'
      return answer
    }) as never
    await new PageFiles(moving, 'tasks', store).fetchAhead('one')
    expect(store.kept).toBeNull()
    const large = host({ 'a.html': 'page' })
    large.sizes = KEPT_MAX + 1
    await new PageFiles(large, 'tasks', store).fetchAhead('one')
    expect(large.asked).toEqual([])
    expect(store.kept).toBeNull()
  })

  it('are not kept under a name that is no hash', async () => {
    const from = host({ 'a.html': 'page' })
    const store = new Store()
    from.request = (async () => ({ contentHash: 'one', files: [{ path: 'a.html', bytes: 4, sha256: '../../host' }] })) as never
    await new PageFiles(from, 'tasks', store).fetchAhead('one')
    expect(store.blobs.size).toBe(0)
  })
})
