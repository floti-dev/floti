import { describe, expect, it, vi } from 'vitest'
import type { PluginInfo, PluginUiRequest } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../runtime/store'
import { FakeClock, HOST, settle } from '../runtime/testkit'
import type { HostRuntime } from '../runtime/types'
import type { PageCalls } from './calls'
import type { FileStore } from './files'
import { type KeptList, mobilePagesOf, Plugins } from './plugins'

const plugin = (id: string, more: Partial<PluginInfo> = {}): PluginInfo =>
  ({
    id,
    path: `/plugins/${id}`,
    name: id,
    enabled: true,
    error: null,
    panels: { main: { title: 'Main', mobile: true }, wide: { title: 'Wide', mobile: false } },
    tabs: { item: { title: 'Item', mobile: true } },
    ...more
  }) as never

/** A host whose events the test sends. */
function host() {
  const hearing = new Map<string, { snapshot?: (value: unknown) => void; event: (value: unknown) => void }>()
  const asked: [string, unknown][] = []
  const state = new Cell({ state: 'online' })
  const runtime = {
    id: HOST.id,
    host: new Cell(HOST),
    state,
    request: async (channel: string, payload: unknown) => {
      asked.push([channel, payload])
      return channel === 'plugins:session' ? { id: 7 } : null
    },
    subscribe: (channel: string, _payload: unknown, listener: never) => {
      hearing.set(channel, listener)
      return { unsubscribe: () => hearing.delete(channel) }
    }
  } as unknown as HostRuntime
  return {
    runtime,
    asked,
    hearing,
    list: (plugins: PluginInfo[]) => hearing.get('plugins:changed')?.event(plugins),
    ask: (request: Partial<PluginUiRequest>) => hearing.get('plugins:ui')?.event(request),
    away: () => state.set({ state: 'connecting' })
  }
}

function app(on = host(), kept: KeptList | null = null) {
  const hosts = new Cell<readonly HostRuntime[]>([on.runtime])
  const gone: string[] = []
  const files = { remove: async (_host: string, id?: string) => void gone.push(`files ${id ?? 'all'}`) }
  const save = vi.fn(async () => {})
  const plugins = new Plugins(hosts, {
    clock: new FakeClock(),
    lists: { load: async () => kept, save, remove: async () => void gone.push('list') },
    files: files as unknown as FileStore,
    forget: async (_host, id) => void gone.push(`stored ${id}`),
    shortcuts: {
      pinned: async () => [`floti://plugin/${HOST.id}/tasks/panel/main`, `floti://plugin/${HOST.id}/tasks-too/panel/main`],
      disable: async (links) => void gone.push(...links)
    },
    log: () => {}
  })
  const mine = plugins.get(HOST.id)
  if (!mine) throw new Error('the host is not followed')
  const open = (id: string, waits: string[] = []) => {
    const calls = { waitsFor: (method: string) => waits.includes(method), end: vi.fn() }
    const event = vi.fn()
    return { calls, event, close: mine.open({ plugin: id, calls: calls as unknown as PageCalls, event }) }
  }
  return { on, hosts, gone, plugins, mine, open, save }
}

const SECRET: PluginUiRequest = { kind: 'secret', requestId: 'r1', plugin: 'tasks', key: 'token', hosts: [] }
const SESSION: Partial<PluginUiRequest> = { kind: 'session', requestId: 'r2', plugin: 'tasks' }

describe('the plugins of a host', () => {
  it('begin at the panels they mark for a phone, or else the tabs, while they are on and right', () => {
    const pages = mobilePagesOf([
      plugin('tasks'),
      plugin('notes', { panels: { main: { title: 'Main', mobile: false } } as never }),
      plugin('off', { enabled: false }),
      plugin('broken', { error: 'its manifest is wrong' }),
      plugin('Not an id')
    ])
    expect(pages.map(({ plugin: { id }, surface, name }) => `${id} ${surface} ${name}`)).toEqual([
      'tasks panel main',
      'notes tab item'
    ])
  })

  it('are there from what is kept, and live once the host says so', async () => {
    const { on, mine, plugins, save } = app(host(), { asOf: 5, plugins: [plugin('tasks')] })
    await settle()
    expect(mine.list.get()).toMatchObject({ asOf: 5, current: false })
    on.list([plugin('tasks'), plugin('notes')])
    expect(plugins.lists.get()[0]).toMatchObject({ current: true, plugins: [{ id: 'tasks' }, { id: 'notes' }] })
    expect(save).toHaveBeenCalledOnce()
    on.away()
    expect(mine.list.get()).toMatchObject({ current: false, plugins: [{ id: 'tasks' }, { id: 'notes' }] })
  })

  it('leave nothing on the phone once gone, unlike one turned off or not readable now', async () => {
    const { on, gone } = app()
    await settle()
    on.list([plugin('tasks'), plugin('off'), plugin('broken')])
    on.list([plugin('off', { enabled: false }), plugin('broken', { id: null })])
    await settle()
    expect(gone).toEqual(['files tasks', 'stored tasks', `floti://plugin/${HOST.id}/tasks/panel/main`])
  })

  it('go with the host the user removes', async () => {
    const { on, hosts, gone, plugins } = app()
    await settle()
    on.list([plugin('tasks')])
    hosts.set([])
    await settle()
    expect(plugins.hosts.get()).toEqual([])
    expect(on.hearing.size).toBe(0)
    expect(gone.slice(0, 3)).toEqual(['list', 'files all', 'stored tasks'])
    expect(gone).toHaveLength(5)
  })
})

describe('what a host asks for a page', () => {
  it('is refused where no open page waits for it', async () => {
    const { on, mine, open } = app()
    await settle()
    open('tasks')
    open('notes', ['secrets.request', 'sessions.start'])
    on.ask(SECRET)
    on.ask(SESSION)
    expect(mine.asks.get()).toEqual([])
    expect(on.asked).toEqual([
      ['plugins:answer', { requestId: 'r1' }],
      ['plugins:session', { requestId: 'r2', start: false, cols: 80, rows: 24 }]
    ])
  })

  it('is answered once', async () => {
    const { on, mine, open } = app()
    await settle()
    open('tasks', ['sessions.start'])
    on.ask(SESSION)
    expect(await mine.startSession('r2', { cols: 40, rows: 30 })).toBe(7)
    mine.sessionRefused('r2')
    expect(await mine.startSession('r2', { cols: 40, rows: 30 })).toBeNull()
    expect(on.asked).toEqual([['plugins:session', { requestId: 'r2', start: true, cols: 40, rows: 30 }]])
  })

  it('is over when the host takes it back, or goes', async () => {
    const { on, mine, open } = app()
    await settle()
    open('tasks', ['sessions.start', 'secrets.request'])
    on.ask(SESSION)
    on.ask({ kind: 'sessionWithdrawn', requestId: 'r2' } as never)
    expect(mine.asks.get()).toEqual([])
    on.ask(SECRET)
    on.away()
    expect(mine.asks.get()).toEqual([])
    expect(on.asked).toEqual([])
  })

  it("reaches a plugin's own pages alone, while one is open", async () => {
    const { on, open } = app()
    await settle()
    expect(on.hearing.has('plugins:deliver')).toBe(false)
    const tasks = open('tasks')
    const notes = open('notes')
    on.hearing.get('plugins:deliver')?.event({ plugin: 'tasks', event: 'message', data: 1, to: 'pages' })
    on.hearing.get('plugins:deliver')?.event({ plugin: 'tasks', event: 'message', data: 2, to: 'background' })
    expect(tasks.event.mock.calls).toEqual([['message', 1]])
    expect(notes.event).not.toHaveBeenCalled()
    tasks.close()
    notes.close()
    expect(tasks.calls.end).toHaveBeenCalledOnce()
    expect(on.hearing.has('plugins:deliver')).toBe(false)
  })
})
