/** The artifacts of the user's hosts: each host's list, what is kept of it for when it is away, and its pages. */
import type { KeptArtifact, KeptArtifacts, SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Clock } from '../runtime/ports'
import { Cell } from '../runtime/store'
import type { HostId, HostRuntime, Store, Subscription } from '../runtime/types'
import { ArtifactPages, type PageStore } from './files'

export type { KeptArtifact }

/** A host's artifacts as the app has them. */
export interface ArtifactList {
  /** Null until its host has said, now or before. */
  readonly artifacts: readonly KeptArtifact[] | null
  /** The connection there is has given this list. */
  readonly current: boolean
  /** The host is from before artifacts. */
  readonly tooOld: boolean
}

export interface ArtifactsPorts {
  readonly clock: Clock
  readonly lists: {
    load(host: HostId): Promise<readonly KeptArtifact[] | null>
    save(host: HostId, list: readonly KeptArtifact[]): Promise<void>
    remove(host: HostId): Promise<void>
  }
  readonly pages: PageStore
}

/** One host's artifacts. */
export class HostArtifacts {
  readonly list = new Cell<ArtifactList>({ artifacts: null, current: false, tooOld: false })
  /** What the host shares, as it last said. Null until it says, and for one that shares nothing. */
  readonly shares = new Cell<SharesState | null>(null)
  readonly pages: ArtifactPages
  readonly #stops: (() => void)[] = []
  #following: Subscription | null = null
  #sharing: Subscription | null = null
  #sharesRefused = false
  #stopped = false

  constructor(
    readonly host: HostRuntime,
    private readonly ports: ArtifactsPorts
  ) {
    this.pages = new ArtifactPages(host, ports.pages, ports.clock)
  }

  /** Reads what is kept, then follows the host. */
  async start(): Promise<void> {
    const kept = await this.ports.lists.load(this.host.id).catch(() => null)
    if (this.#stopped) return
    if (kept) this.list.set({ artifacts: kept, current: false, tooOld: false })
    this.#follow()
    this.#followShares()
    this.#stops.push(
      () => this.#following?.unsubscribe(),
      () => this.#sharing?.unsubscribe(),
      this.host.state.subscribe(() => {
        if (this.host.state.get().state === 'online') return
        const list = this.list.get()
        if (list.current) this.list.set({ ...list, current: false })
        // It may be a newer host by the next connection.
        if (list.tooOld) this.#follow()
        if (this.#sharesRefused) this.#followShares()
      })
    )
  }

  #follow(): void {
    if (this.list.get().tooOld) this.list.set({ ...this.list.get(), tooOld: false })
    this.#following = this.host.subscribe('artifacts:list', null, {
      snapshot: (list) => this.#take(list),
      event: (list) => this.#take(list),
      refused: () => this.list.set({ ...this.list.get(), current: false, tooOld: true })
    })
  }

  #followShares(): void {
    this.#sharesRefused = false
    const take = (state: SharesState) => this.shares.set(state)
    this.#sharing = this.host.subscribe('shares:state', null, {
      snapshot: take,
      event: take,
      refused: () => {
        this.#sharesRefused = true
        this.shares.set(null)
      }
    })
  }

  #take({ artifacts }: KeptArtifacts): void {
    this.list.set({ artifacts, current: true, tooOld: false })
    // What cannot be kept is asked for again.
    this.ports.lists.save(this.host.id, artifacts).catch(() => {})
    void this.pages.only(artifacts.map(({ id }) => id))
  }

  stop(): void {
    this.#stopped = true
    for (const stop of this.#stops.splice(0)) stop()
  }

  /** The user removed the host, and all that is kept of it goes too. */
  async remove(): Promise<void> {
    this.stop()
    await Promise.allSettled([this.ports.lists.remove(this.host.id), this.pages.remove()])
  }
}

/** Every host's artifacts, following the hosts as they come and go. */
export class Artifacts {
  readonly hosts = new Cell<readonly HostArtifacts[]>([])
  /** Each host's list, in the same order. */
  readonly lists = new Cell<readonly ArtifactList[]>([])

  constructor(hosts: Store<readonly HostRuntime[]>, ports: ArtifactsPorts) {
    const gather = () => this.lists.set(this.hosts.get().map(({ list }) => list.get()))
    const follow = () => {
      const had = this.hosts.get()
      const next = hosts.get().map((host) => had.find((each) => each.host === host) ?? new HostArtifacts(host, ports))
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

  get(host: HostId): HostArtifacts | null {
    return this.hosts.get().find((each) => each.host.id === host) ?? null
  }
}
