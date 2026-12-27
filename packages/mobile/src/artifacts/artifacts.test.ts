import { describe, expect, it, vi } from 'vitest'
import { Cell } from '../runtime/store'
import { FakeClock, HOST, settle } from '../runtime/testkit'
import type { HostRuntime } from '../runtime/types'
import { addressOf, artifactOrigin } from './address'
import { Artifacts, type KeptArtifact } from './artifacts'
import type { PageStore } from './files'
import { frameFor } from './frame'
import { changeOf, draftWith, listOf } from './list'

const artifact = (id: string, more: Partial<KeptArtifact> = {}): KeptArtifact => ({
  id,
  title: id,
  summary: '',
  kind: 'html',
  version: 1,
  session: 4,
  sessionTitle: null,
  backend: 'codex',
  createdAt: '2026-12-26T10:00:00Z',
  updatedAt: '2026-12-26T10:00:00Z',
  picture: false,
  ...more
})

function app(kept: readonly KeptArtifact[] | null) {
  type Heard = { snapshot(list: unknown): void; event(list: unknown): void; refused(why: string): void }
  let heard: Heard | null = null
  const shares: Heard[] = []
  const state = new Cell({ state: 'online' })
  const runtime = {
    id: HOST.id,
    host: new Cell(HOST),
    state,
    request: async () => null,
    subscribe: (channel: string, _payload: unknown, listener: Heard) => {
      if (channel === 'shares:state') {
        shares.push(listener)
        return { unsubscribe: () => {} }
      }
      heard = listener
      return { unsubscribe: () => (heard = null) }
    }
  } as unknown as HostRuntime
  const hosts = new Cell<readonly HostRuntime[]>([runtime])
  const lists = { load: async () => kept, save: vi.fn(async () => {}), remove: vi.fn(async () => {}) }
  const pages = { list: async () => ['a', 'b'], remove: vi.fn(async () => {}) }
  const artifacts = new Artifacts(hosts, { clock: new FakeClock(), lists, pages: pages as unknown as PageStore })
  return { artifacts, hosts, state, lists, pages, heard: () => heard, shares, list: () => artifacts.lists.get()[0] }
}

describe("a host's artifacts", () => {
  it('are those last known until it says, and what it deleted goes from the phone', async () => {
    const { list, heard, pages, lists } = app([artifact('a'), artifact('b')])
    expect(list()).toEqual({ artifacts: null, current: false, tooOld: false })
    await settle()
    expect(list()).toMatchObject({ current: false, artifacts: [{ id: 'a' }, { id: 'b' }] })
    heard()?.snapshot({ artifacts: [artifact('a')] })
    await settle()
    expect(list()).toMatchObject({ current: true, artifacts: [{ id: 'a' }] })
    expect(lists.save).toHaveBeenCalledWith(HOST.id, [artifact('a')])
    expect(pages.remove.mock.calls).toEqual([[HOST.id, 'b']])
  })

  it('are not none where the host is too old to say, and it is asked again on its next connection', async () => {
    const { list, heard, state } = app(null)
    await settle()
    heard()?.refused('unknown channel')
    expect(list()).toEqual({ artifacts: null, current: false, tooOld: true })
    state.set({ state: 'connecting' })
    expect(list()?.tooOld).toBe(false)
    heard()?.snapshot({ artifacts: [] })
    expect(list()).toEqual({ artifacts: [], current: true, tooOld: false })
  })

  it('come with what the host shares, which is asked for again on its next connection where it says nothing', async () => {
    const { artifacts, shares, state } = app([])
    await settle()
    const shared = () => artifacts.get(HOST.id)?.shares.get()
    expect(shared()).toBeNull()
    shares[0]?.refused('unknown channel')
    state.set({ state: 'connecting' })
    expect(shares).toHaveLength(2)
    const said = { on: true, problem: null, shares: [] }
    shares[1]?.snapshot(said)
    expect(shared()).toEqual(said)
    state.set({ state: 'offline' })
    expect(shares).toHaveLength(2)
  })

  it('go from the phone with the host', async () => {
    const { hosts, lists, pages, heard } = app([])
    await settle()
    hosts.set([])
    await settle()
    expect(heard()).toBeNull()
    expect(lists.remove).toHaveBeenCalledWith(HOST.id)
    expect(pages.remove).toHaveBeenCalledWith(HOST.id)
  })
})

describe('the list', () => {
  const all = [
    artifact('Release checklist', { updatedAt: '2026-12-26T09:00:00Z', summary: 'Before a store build' }),
    artifact('Build times', { updatedAt: '2026-12-26T11:00:00Z', sessionTitle: 'CI cache' }),
    artifact('atlas', { updatedAt: '2026-12-25T11:00:00Z' })
  ]
  const ids = (typed: string, by: Parameters<typeof listOf>[2]) => listOf(all, typed, by).map(({ id }) => id)

  it('is in the order chosen', () => {
    expect(ids('', 'newest')).toEqual(['Build times', 'Release checklist', 'atlas'])
    expect(ids('', 'oldest')).toEqual(['atlas', 'Release checklist', 'Build times'])
    expect(ids('', 'title')).toEqual(['atlas', 'Build times', 'Release checklist'])
  })

  it('is searched by every word, in the title, the summary and the session', () => {
    expect(ids('build', 'newest')).toEqual(['Build times', 'Release checklist'])
    expect(ids(' CACHE  times ', 'newest')).toEqual(['Build times'])
    expect(ids('cache checklist', 'newest')).toEqual([])
  })
})

describe('asking for changes', () => {
  const change = changeOf(artifact('0a1b', { title: 'Build times' }))

  it('names the artifact, after what is in the message box and once', () => {
    expect(change).toBe('Change the artifact “Build times” (0a1b): ')
    expect(draftWith('', change)).toBe(change)
    expect(draftWith('And this. ', change)).toBe(`And this.\n\n${change}`)
    const begun = `${change}larger bars`
    expect(draftWith(begun, change)).toBe(begun)
  })
})

describe("an artifact's origin", () => {
  it('is its own on each host, and never made of another name', () => {
    expect(artifactOrigin('android', 'h1', '0a1b')).toBe('https://0a1b.h1.floti-artifact.invalid')
    expect(artifactOrigin('ios', 'h1', '0a1b')).toBe('floti-plugin://0a1b.h1.artifact')
    for (const id of ['', 'a.b', 'A', '../x', 'a/b']) expect(() => artifactOrigin('android', 'h1', id)).toThrow()
  })

  it('is framed with no origin of its own, whatever its files are called', () => {
    const address = addressOf('https://a.h.floti-artifact.invalid', 'sub/</script>.html')
    expect(address).toBe('https://a.h.floti-artifact.invalid/sub/%3C/script%3E.html')
    const { wrapper } = frameFor('android', address)
    expect(wrapper).toContain("setAttribute('sandbox', 'allow-scripts')")
    expect(wrapper.match(/<\/script>/g)).toHaveLength(1)
  })

  it('stands on white where it has no ground of its own, and a dark one keeps its own', () => {
    for (const os of ['android', 'ios'] as const) {
      const { wrapper, script } = frameFor(os, 'https://a.h.floti-artifact.invalid/index.html')
      expect(wrapper).toMatch(/iframe\{[^}]*background:#fff/)
      // With one named here, a page of that colour scheme would have no ground.
      expect(wrapper + script).not.toContain('color-scheme')
    }
  })
})
