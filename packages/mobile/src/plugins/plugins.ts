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
  readonly stored: readonly Stored[]
}

/**
 * A plugin that may have something on the phone, by the id its pages went by.
 * Its folder on the host is what it is known by once its manifest cannot be read.
 */
export interface Stored {
  readonly path: string
  readonly id: string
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
  #following: Subscription | null = null
  /** The host would not say, on the connection there is. */
  #refused = false
  #stored: readonly Stored[] = []
  readonly #forgetting = new Set<string>()
  /** Who waits for a page to close. */
  readonly #closing = new Set<() => void>()
  /** When the user last closed the ask of each plugin for a secret. */
  readonly #secretsRefused = new Map<string, number>()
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
    if (kept) {
      this.#stored = kept.stored
      this.list.set({ plugins: kept.plugins, asOf: kept.asOf, current: false })
    }
    this.#follow()
    this.#stops.push(
      () => this.#following?.unsubscribe(),
      this.host.state.subscribe(() => {
        if (this.host.state.get().state === 'online') return
        const list = this.list.get()
        if (list.current) this.list.set({ ...list, current: false })
        // The host let go of them with the connection.
        this.asks.set([])
        // It is asked again on the next: it may be a newer host by then.
        if (this.#refused) this.#follow()
      })
    )
  }

  #follow(): void {
    this.#refused = false
    this.#following = this.host.subscribe('plugins:changed', null, {
      snapshot: (plugins) => this.#take(plugins),
      event: (plugins) => this.#take(plugins),
      // A host from before plugins has none.
      refused: () => {
        this.#refused = true
        this.list.set({ plugins: [], asOf: this.ports.clock.now(), current: true })
      }
    })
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
      for (const closed of [...this.#closing]) closed()
    }
  }

  /** Resolves once no page of `plugin` is open, which could store something again. */
  #closed(plugin: string): Promise<void> {
    const open = () => [...this.#pages].some((page) => page.plugin === plugin)
    if (!open()) return Promise.resolve()
    return new Promise((resolve) => {
      const closed = () => {
        if (open()) return
        this.#closing.delete(closed)
        resolve()
      }
      this.#closing.add(closed)
    })
  }

  /** What the page asked for is saved. */
  secretSaved(requestId: string): void {
    if (this.#settle(requestId)) this.#answerSecret(requestId)
  }

  /** The user will not give it. That is the answer to all the plugin asks for, until a tap in it asks again. */
  secretRefused(requestId: string): void {
    const ask = this.asks.get().find((each) => each.requestId === requestId)
    if (!ask) return
    this.#secretsRefused.set(ask.plugin, this.ports.clock.now())
    for (const each of this.asks.get()) {
      if (each.kind === 'secret' && each.plugin === ask.plugin && this.#settle(each.requestId)) this.#answerSecret(each.requestId)
    }
  }

  secretRefusedAt(plugin: string): number | null {
    return this.#secretsRefused.get(plugin) ?? null
  }

  secretAskedAgain(plugin: string): void {
    this.#secretsRefused.delete(plugin)
  }

  /** Has the host look what there is now. */
  #answerSecret(requestId: string): void {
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
    const asked = [...this.#pages].some(({ plugin, calls }) => plugin === request.plugin && calls.waitsFor(method))
    if (request.kind === 'session') {
      if (!asked) this.sessionRefused(request.requestId)
      // One for a secret may still have been on its way as the user refused another.
    } else if ((!asked || this.#secretsRefused.has(request.plugin)) && this.#settle(request.requestId)) {
      this.#answerSecret(request.requestId)
    }
  }

  #take(plugins: readonly PluginInfo[]): void {
    this.list.set({ plugins, asOf: this.ports.clock.now(), current: true })
    const known = [...this.#stored]
    for (const { path, id, error } of plugins) {
      if (error !== null || !isPluginId(id) || known.some((each) => each.path === path && each.id === id)) continue
      known.push({ path, id })
    }
    const here = new Set(known.filter((each) => this.#isThere(each)).map(({ id }) => id))
    // A folder that is gone while its plugin is there from another is nothing to remember.
    this.#stored = known.filter((each) => this.#isThere(each) || !here.has(each.id))
    void this.#save()
    for (const { id } of this.#stored) if (!here.has(id)) void this.#forget(id)
  }

  /** Whether the host still has the plugin: one that cannot be read now is there while its folder is. */
  #isThere({ path, id }: Stored): boolean {
    const now = this.list.get().plugins.find((plugin) => plugin.path === path)
    return now !== undefined && (now.error !== null || now.id === id)
  }

  async #save(): Promise<void> {
    const { plugins, asOf } = this.list.get()
    if (asOf === null || this.#stopped) return
    try {
      await this.ports.lists.save(this.host.id, { asOf, plugins, stored: this.#stored })
    } catch (error) {
      this.ports.log('saving a plugin list', error)
    }
  }

  /** Deletes all there is of a plugin that is gone. What fails is tried again with the host's next list. */
  async #forget(plugin: string): Promise<void> {
    if (!isPluginId(plugin) || this.#forgetting.has(plugin)) return
    this.#forgetting.add(plugin)
    try {
      await this.#closed(plugin)
      const isBack = () => this.#stored.some((each) => each.id === plugin && this.#isThere(each))
      if (this.#stopped || isBack()) return
      if (!(await this.#delete(plugin)) || this.#stopped) return
      this.#stored = this.#stored.filter((each) => each.id !== plugin || this.#isThere(each))
      await this.#save()
    } finally {
      this.#forgetting.delete(plugin)
    }
  }

  /** Answers whether all of it is gone. */
  async #delete(plugin: string): Promise<boolean> {
    const { id } = this.host
    this.#files.get(plugin)?.end()
    this.#files.delete(plugin)
    this.#secretsRefused.delete(plugin)
    const files = await this.#tried('removing a plugin’s files', () => this.ports.files.remove(id, plugin))
    const stored = await this.#tried('removing what a plugin stored', () => this.ports.forget(id, plugin))
    const links = await this.#tried('turning off a shortcut', () => disableUnder(this.ports, id, plugin))
    return files && stored && links
  }

  async #tried(what: string, act: () => Promise<void>): Promise<boolean> {
    try {
      await act()
      return true
    } catch (error) {
      this.ports.log(what, error)
      return false
    }
  }

  /** The user removed the host, and everything of its plugins goes with it. */
  async remove(): Promise<void> {
    this.stop()
    const { lists, files, forget } = this.ports
    const { id } = this.host
    for (const each of this.#files.values()) each.end()
    // It may be removed before what was kept of it is read.
    const kept = await lists.load(id).catch(() => null)
    const plugins = new Set([...this.#stored, ...(kept?.stored ?? [])].map((each) => each.id).filter(isPluginId))
    await this.#tried('removing a plugin list', () => lists.remove(id))
    await this.#tried('removing plugin files', () => files.remove(id))
    await this.#tried('turning off a shortcut', () => disableUnder(this.ports, id))
    for (const plugin of plugins) {
      await this.#closed(plugin)
      await this.#tried('removing what a plugin stored', () => forget(id, plugin))
    }
  }
}

/** Turns off the home screen's links to a plugin that is gone, or to every one of a host that is. */
async function disableUnder({ shortcuts }: PluginsPorts, host: HostId, plugin?: string): Promise<void> {
  const under = `floti://plugin/${host}/${plugin === undefined ? '' : `${plugin}/`}`
  const links = (await shortcuts.pinned()).filter((link) => link.startsWith(under))
  if (links.length > 0) await shortcuts.disable(links)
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
