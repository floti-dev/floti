import { describe, expect, it } from 'vitest'
import { Cell } from '../runtime/store'
import { FakeClock, HOST, settle } from '../runtime/testkit'
import { RequestFailed } from '../runtime/types'
import { ArtifactPages, KEPT_MAX, type KeptPages, type PageStore } from './files'

const bytes = (text: string) => new TextEncoder().encode(text)
const text = (body: Uint8Array) => new TextDecoder().decode(body)
/** Stands for a file's SHA-256: another for other contents. */
const shaOf = (contents: string) => [...bytes(contents)].map((b) => b.toString(16).padStart(2, '0')).join('').padEnd(64, '0').slice(0, 64)
const HEADERS = { 'Content-Security-Policy': 'sandbox allow-scripts' }

/** What a phone keeps, as text, so that nothing in memory is taken for it. */
class Store implements PageStore {
  readonly kept = new Map<string, string>()
  readonly blobs = new Map<string, Uint8Array>()
  list = async () => [...this.kept.keys()]
  load = async (_host: string, id: string) => (this.kept.has(id) ? (JSON.parse(this.kept.get(id) ?? '') as KeptPages) : null)
  save = async (_host: string, id: string, pages: KeptPages) => void this.kept.set(id, JSON.stringify(pages))
  read = async (_host: string, id: string, sha: string) => this.blobs.get(`${id}/${sha}`) ?? null
  write = async (_host: string, id: string, sha: string, body: Uint8Array) => void this.blobs.set(`${id}/${sha}`, body)
  remove = async (_host: string, id?: string) => {
    for (const each of [...this.kept.keys()]) if (id === undefined || each === id) this.kept.delete(each)
    for (const each of [...this.blobs.keys()]) if (id === undefined || each.startsWith(`${id}/`)) this.blobs.delete(each)
  }
}

/** A host with `versions` of every artifact, whose files come in pieces of 4 bytes. */
function host(versions: Record<number, Record<string, string>>) {
  const it = { asked: [] as string[], online: true, listed: null as number | null }
  const request = async (channel: string, { version, path = '', offset = 0 }: { version: number; path?: string; offset?: number }) => {
    if (!it.online) throw new RequestFailed('offline', null, 'the host is not connected')
    const files = versions[version] ?? {}
    if (channel === 'artifacts:files') {
      it.asked.push(`files of ${version}`)
      const listed = Object.entries(files).map(([name, said]) => ({ path: name, bytes: it.listed ?? bytes(said).length, sha256: shaOf(said) }))
      return { entry: 'index.html', headers: HEADERS, files: listed }
    }
    it.asked.push(`${path}@${offset}`)
    const whole = bytes(files[path] ?? '')
    return { status: 200, contentType: 'text/x', totalBytes: whole.length, body: whole.slice(offset, offset + 4) }
  }
  return Object.assign(it, { id: HOST.id, host: new Cell(HOST), request: request as never })
}

describe("an artifact's page", () => {
  it('seen once opens again from the phone, with its host away', async () => {
    const from = host({ 1: { 'index.html': 'the page', 'a b.js': 'code' } })
    const store = new Store()
    const pages = new ArtifactPages(from, store, new FakeClock())
    expect((await pages.open('art', 1)).headers).toEqual(HEADERS)
    expect(text((await pages.read('art', 1, '/index.html')).body)).toBe('the page')
    expect(text((await pages.read('art', 1, '/a%20b.js')).body)).toBe('code')
    expect(from.asked).toEqual(['files of 1', 'index.html@0', 'index.html@4', 'a b.js@0'])
    await settle()

    from.online = false
    from.asked.length = 0
    const later = new ArtifactPages(from, store, new FakeClock())
    expect(await later.open('art', 1)).toMatchObject({ entry: 'index.html', headers: HEADERS })
    expect(await later.read('art', 1, '/index.html')).toMatchObject({ status: 200, contentType: 'text/x', body: bytes('the page') })
    expect(from.asked).toEqual([])
  })

  it('takes from the version before what did not change', async () => {
    const from = host({ 1: { 'index.html': 'one', 'data.js': 'same' }, 2: { 'index.html': 'two', 'data.js': 'same' } })
    const pages = new ArtifactPages(from, new Store(), new FakeClock())
    await pages.open('art', 1)
    await pages.read('art', 1, '/data.js')
    await settle()
    await pages.open('art', 2)
    from.asked.length = 0
    expect(text((await pages.read('art', 2, '/data.js')).body)).toBe('same')
    expect(text((await pages.read('art', 2, '/index.html')).body)).toBe('two')
    expect(from.asked).toEqual(['index.html@0'])
  })

  it('asks again for a file that was kept cut short', async () => {
    const from = host({ 1: { 'index.html': 'page' } })
    const store = new Store()
    const pages = new ArtifactPages(from, store, new FakeClock())
    await pages.open('art', 1)
    await pages.read('art', 1, '/index.html')
    await settle()
    const key = `art/${shaOf('page')}`
    store.blobs.set(key, bytes('pa'))
    expect(text((await pages.read('art', 1, '/index.html')).body)).toBe('page')
    await settle()
    expect(store.blobs.get(key)).toEqual(bytes('page'))
  })

  it('has only the files its version lists, and none that came incomplete is kept', async () => {
    const from = host({ 1: { 'index.html': 'page' } })
    const store = new Store()
    const pages = new ArtifactPages(from, store, new FakeClock())
    from.listed = 9
    await pages.open('art', 1)
    from.asked.length = 0
    for (const path of ['/other.html', '/', '/../x', '/constructor']) expect((await pages.read('art', 1, path)).status).toBe(404)
    expect(from.asked).toEqual([])
    expect((await pages.read('art', 1, '/index.html')).status).toBe(500)
    from.online = false
    expect((await pages.read('art', 1, '/index.html')).status).toBe(503)
    await settle()
    expect(store.blobs.size).toBe(0)
  })

  it('goes from the phone with its artifact, and what was opened longest ago goes for room', async () => {
    const from = host({ 1: { 'index.html': 'page' } })
    const store = new Store()
    const clock = new FakeClock()
    const pages = new ArtifactPages(from, store, clock)
    const seen = async (id: string) => {
      await pages.open(id, 1)
      await pages.read(id, 1, '/index.html')
      await settle()
    }
    await seen('gone')
    await seen('there')
    await pages.only(['there'])
    expect(await store.list()).toEqual(['there'])
    expect([...store.blobs.keys()].every((key) => key.startsWith('there/'))).toBe(true)

    // As large as all there is room for.
    const large = (openedAt: number): KeptPages => ({
      openedAt,
      versions: { 1: { entry: 'a', headers: {}, files: { a: { sha256: shaOf('a'), bytes: KEPT_MAX, contentType: 'x' } } } }
    })
    await store.save(HOST.id, 'old', large(1))
    await new ArtifactPages(from, store, clock).open('there', 1)
    await settle()
    expect(await store.list()).toEqual(['there'])
  })
})
