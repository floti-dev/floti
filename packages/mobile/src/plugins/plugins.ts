/**
 * The plugins of the user's hosts, as the app knows them: each host's list,
 * what is kept of them for when it is away, and what its host asks the user on
 * behalf of a page that is open here.
 */
import type { PluginInfo, PluginUiRequest } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Clock } from '../runtime/ports'
import { Cell } from '../runtime/store'
import type { HostId, HostRuntime, Store, Subscription } from '../runtime/types'
import { isPluginId, type Surface } from './address'
import type { PageCalls } from './calls'
import { type FileStore, PageFiles } from './files'

/** A host's plugins as the app has them. */
export interface PluginList {
  readonly plugins: readonly PluginInfo[]
  /** When the host last said so, epoch ms, or null when it never has. */
  readonly asOf: number | null
  /** The connection there is has given this list. */
  readonly current: boolean
}

/** A list as it is kept. */
export interface KeptList {
  readonly asOf: number
  readonly plugins: readonly PluginInfo[]
}

export interface PluginsPorts {
  readonly clock: Clock
  readonly lists: {
    load(host: HostId): Promise<KeptList | null>
    save(host: HostId, list: KeptList): Promise<void>
    remove(host: HostId): Promise<void>
  }
  readonly files: FileStore
  /** Deletes what the pages of a plugin stored for themselves. */
  readonly forget: (host: HostId, plugin: string) => Promise<void>
  /** The pages on the home screen, by their links. */
  readonly shortcuts: {
    pinned(): Promise<readonly string[]>
    disable(links: readonly string[]): Promise<void>
  }
  readonly log: (what: string, error: unknown) => void
}

/** The host asking the user something for a page that is open here. */
export type Ask = Extract<PluginUiRequest, { kind: 'secret' | 'session' }>

/** A page that is open, for what comes from its host. */
export interface OpenPage {
  readonly plugin: string
  readonly calls: PageCalls
  readonly event: (name: string, data: unknown) => void
}

export interface MobilePage {
  readonly plugin: PluginInfo & { readonly id: string }
  readonly surface: Surface
  readonly name: string
  readonly title: string
}

/**
 * The pages to begin with of those each plugin marks for a phone: its panels.
 * Its tabs are opened from there, with what they are to show, and stand here
 * only for a plugin that marks no panel.
 */
export function mobilePagesOf(plugins: readonly PluginInfo[]): MobilePage[] {
  return plugins.flatMap((plugin) => {
    const { id } = plugin
    if (!isPluginId(id) || !plugin.enabled || plugin.error !== null) return []
    const on = { ...plugin, id }
    const pagesIn = (surface: Surface, all: { [name in string]?: { title: string; mobile?: boolean } }) =>
      Object.entries(all).flatMap(([name, page]) => (page?.mobile === true ? [{ plugin: on, surface, name, title: page.title }] : []))
    const panels = pagesIn('panel', plugin.panels)
    return panels.length > 0 ? panels : pagesIn('tab', plugin.tabs)
  })
}

/** One host's plugins. */
export class HostPlugins {
  readonly list = new Cell<PluginList>({ plugins: [], asOf: null, current: false })
  /** What the host waits on the user for, oldest first. */
  readonly asks = new Cell<readonly Ask[]>([])
  readonly #pages = new Set<OpenPage>()
  readonly #files = new Map<string, PageFiles>()
  readonly #stops: (() => void)[] = []
  #hearing: Subscription[] = []
  #stopped = false

  constructor(
    readonly host: HostRuntime,
    private readonly ports: PluginsPorts
  ) {}

  /** Reads what is kept, then follows the host. */
  async start(): Promise<void> {
    const kept = await this.ports.lists.load(this.host.id).catch((error: unknown) => {
      this.ports.log('reading a plugin list', error)
      return null
    })
    if (this.#stopped) return
    if (kept) this.list.set({ ...kept, current: false })
    const following = this.host.subscribe('plugins:changed', null, {
      snapshot: (plugins) => this.#take(plugins),
      event: (plugins) => this.#take(plugins),
      // A host from before plugins has none.
      refused: () => this.list.set({ plugins: [], asOf: this.ports.clock.now(), current: true })
    })
    this.#stops.push(
      () => following.unsubscribe(),
      this.host.state.subscribe(() => {
        if (this.host.state.get().state === 'online') return
        const list = this.list.get()
        if (list.current) this.list.set({ ...list, current: false })
        // The host let go of them with the connection.
        this.asks.set([])
      })
    )
  }

  stop(): void {
    this.#stopped = true
    for (const stop of this.#stops.splice(0)) stop()
    this.#hear(false)
  }

  get(plugin: string): PluginInfo | null {
    return this.list.get().plugins.find(({ id }) => id === plugin) ?? null
  }

  files(plugin: string): PageFiles {
    let files = this.#files.get(plugin)
    if (!files) this.#files.set(plugin, (files = new PageFiles(this.host, plugin, this.ports.files)))
    return files
  }

  /** Tells `page` what the host says to its plugin while it is open. Answers how it closes. */
  open(page: OpenPage): () => void {
    this.#pages.add(page)
    if (this.#pages.size === 1) this.#hear(true)
    return () => {
      page.calls.end()
      if (this.#pages.delete(page) && this.#pages.size === 0) this.#hear(false)
    }
  }

  /** The user's answer to a secret's dialog, once what was typed is saved or they gave it up. */
  secretAnswered(requestId: string): void {
    if (!this.#settle(requestId)) return
    this.host.request('plugins:answer', { requestId }).catch(() => {})
  }

  /** Whether the ask is still there to be answered, which it is once. */
  #settle(requestId: string): boolean {
    const asks = this.asks.get()
    const left = asks.filter((ask) => ask.requestId !== requestId)
    if (left.length === asks.length) return false
    this.asks.set(left)
    return true
  }

  /** The user will not have the session. */
  sessionRefused(requestId: string): void {
    if (!this.#settle(requestId)) return
    this.host.request('plugins:session', { requestId, start: false, cols: 80, rows: 24 }).catch(() => {})
  }

  /** The user will. Answers the session's id, or null for an ask that is gone. */
  async startSession(requestId: string, grid: { cols: number; rows: number }): Promise<number | null> {
    if (!this.#settle(requestId)) return null
    const record = await this.host.request('plugins:session', { requestId, start: true, ...grid })
    return record?.id ?? null
  }

  #hear(on: boolean): void {
    for (const each of this.#hearing.splice(0)) each.unsubscribe()
    if (!on) return this.asks.set([])
    this.#hearing = [
      this.host.subscribe('plugins:ui', null, { event: (request) => this.#asked(request) }),
      this.host.subscribe('plugins:deliver', null, {
        event: ({ plugin, event, data, to }) => {
          if (to === 'background') return
          for (const page of this.#pages) if (page.plugin === plugin) page.event(event, data)
        }
      })
    ]
  }

  #asked(request: PluginUiRequest): void {
    if (request.kind === 'sessionWithdrawn') {
      this.#settle(request.requestId)
      return
    }
    if (request.kind !== 'secret' && request.kind !== 'session') return
    this.asks.set([...this.asks.get(), request])
    // The host asks here only for a page of this app. One that is not waiting for it did not ask.
    const method = request.kind === 'secret' ? 'secrets.request' : 'sessions.start'
    if ([...this.#pages].some(({ plugin, calls }) => plugin === request.plugin && calls.waitsFor(method))) return
    if (request.kind === 'secret') this.secretAnswered(request.requestId)
    else this.sessionRefused(request.requestId)
  }

  #take(plugins: readonly PluginInfo[]): void {
    const before = this.list.get().plugins
    const asOf = this.ports.clock.now()
    this.list.set({ plugins, asOf, current: true })
    // Known by its folder too: a manifest that cannot be read now names no id.
    const there = new Set(plugins.flatMap(({ id, path }) => [id, path]))
    const gone = before.flatMap(({ id, path }) => (id !== null && !there.has(id) && !there.has(path) ? [id] : []))
    void this.#save({ asOf, plugins })
    for (const plugin of gone) void this.#forget(plugin)
  }

  async #save(list: KeptList): Promise<void> {
    try {
      await this.ports.lists.save(this.host.id, list)
    } catch (error) {
      this.ports.log('saving a plugin list', error)
    }
  }

  async #forget(plugin: string): Promise<void> {
    const { files, forget, log } = this.ports
    this.#files.delete(plugin)
    const { id } = this.host
    await files.remove(id, plugin).catch((error: unknown) => log('removing a plugin’s files', error))
    await forget(id, plugin).catch((error: unknown) => log('removing what a plugin stored', error))
    await disableUnder(this.ports, id, plugin)
  }

  /** The user removed the host, and everything of its plugins goes with it. */
  async remove(): Promise<void> {
    this.stop()
    const { lists, files, forget, log } = this.ports
    const { id } = this.host
    const plugins = this.list.get().plugins.flatMap((plugin) => (plugin.id === null ? [] : [plugin.id]))
    await lists.remove(id).catch((error: unknown) => log('removing a plugin list', error))
    await files.remove(id).catch((error: unknown) => log('removing plugin files', error))
    for (const plugin of plugins) await forget(id, plugin).catch((error: unknown) => log('removing what a plugin stored', error))
    await disableUnder(this.ports, id)
  }
}

/** Turns off the home screen's links to a plugin that is gone, or to every one of a host that is. */
async function disableUnder({ shortcuts, log }: PluginsPorts, host: HostId, plugin?: string): Promise<void> {
  const under = `floti://plugin/${host}/${plugin === undefined ? '' : `${plugin}/`}`
  try {
    const links = (await shortcuts.pinned()).filter((link) => link.startsWith(under))
    if (links.length > 0) await shortcuts.disable(links)
  } catch (error) {
    log('turning off a shortcut', error)
  }
}

/** Every host's plugins, following the hosts as they come and go. */
export class Plugins {
  readonly hosts = new Cell<readonly HostPlugins[]>([])
  /** Each host's list, in the same order. */
  readonly lists = new Cell<readonly PluginList[]>([])

  constructor(
    hosts: Store<readonly HostRuntime[]>,
    private readonly ports: PluginsPorts
  ) {
    const follow = () => {
      const now = hosts.get()
      const had = this.hosts.get()
      const next = now.map((host) => had.find((each) => each.host === host) ?? new HostPlugins(host, this.ports))
      const gather = () => this.lists.set(this.hosts.get().map(({ list }) => list.get()))
      this.hosts.set(next)
      gather()
      for (const each of next) {
        if (had.includes(each)) continue
        each.list.subscribe(gather)
        void each.start()
      }
      for (const each of had) if (!next.includes(each)) void each.remove()
    }
    hosts.subscribe(follow)
    follow()
  }

  get(host: HostId): HostPlugins | null {
    return this.hosts.get().find((each) => each.host.id === host) ?? null
  }
}
