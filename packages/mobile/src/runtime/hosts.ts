import type { Phone } from './connection'
import { OneHost } from './host'
import type { Ports, SavedHost } from './ports'
import { Cell } from './store'
import type { Host, HostAddress, HostCode, HostId, HostRuntime, HostsRuntime, HostTrial } from './types'

/** What a host is called whose computer gives no name. */
const UNNAMED = 'Computer'

/** Every host the user added, each connected by itself. */
export class Hosts implements HostsRuntime {
  readonly hosts = new Cell<readonly OneHost[]>([])
  readonly #trials = new Set<OneHost>()
  #phone: Phone
  /** The book is written one change after another, so an older one never lands last. */
  #writing: Promise<unknown> = Promise.resolve()

  private constructor(
    private readonly ports: Ports,
    phone: Phone
  ) {
    this.#phone = phone
  }

  /** Reads what is saved and begins connecting. A list that cannot be read is gone without. */
  static async open(ports: Ports, phone: Phone): Promise<Hosts> {
    const all = new Hosts(ports, phone)
    const saved = await ports.book.load()
    const hosts = await Promise.all(
      saved.map(async (each) => {
        const sessions = await ports.cache.load(each.host.id).catch((error: unknown) => {
          ports.log('reading a session list', error)
          return null
        })
        return new OneHost(ports, each, sessions, all.#phone, {
          isTrial: () => false,
          learned: (learned) => all.#save(learned),
          nameFor: (computer) => all.#nameFor(computer)
        })
      })
    )
    all.hosts.set(hosts)
    for (const host of hosts) host.start()
    ports.push?.subscribe(() => {
      for (const host of all.hosts.get()) host.register()
    })
    return all
  }

  get(id: HostId): HostRuntime | undefined {
    return this.#find(id) ?? [...this.#trials].find((trial) => trial.id === id)
  }

  /** The phone moved to another network, or the app to the front or behind. */
  phoneChanged(phone: Phone): void {
    this.#phone = phone
    for (const host of [...this.hosts.get(), ...this.#trials]) host.phoneChanged(phone)
  }

  add(name: string, address: HostAddress): HostTrial {
    return this.#try({ id: this.ports.newId(), name, address }, null)
  }

  addByCode(code: HostCode): HostTrial {
    return this.#try({ id: this.ports.newId(), name: UNNAMED, door: code.door }, code)
  }

  withKey(flotiHostKey: string): HostRuntime | undefined {
    return this.hosts.get().find(({ saved }) => saved.known?.flotiHostKey === flotiHostKey)
  }

  renew(id: HostId, code: HostCode): void {
    this.#find(id)?.renew(code)
  }

  #try(host: Host, code: HostCode | null): HostTrial {
    const owner = {
      isTrial: () => this.#trials.has(runtime),
      learned: (learned: SavedHost) => {
        if (this.#trials.delete(runtime)) this.hosts.set([...this.hosts.get(), runtime])
        this.#save(learned)
      },
      nameFor: (computer: string | undefined) => this.#nameFor(computer)
    }
    const runtime: OneHost = new OneHost(this.ports, { host, known: null }, null, this.#phone, owner, code)
    this.#trials.add(runtime)
    runtime.start()
    return {
      runtime,
      letIn: (password) => runtime.letIn(password),
      cancel: () => {
        if (this.#trials.delete(runtime)) runtime.stop()
      }
    }
  }

  async change(id: HostId, name: string, address?: HostAddress): Promise<void> {
    const host = this.#find(id)
    if (!host) return
    host.change(address ? { id, name, address } : { ...host.host.get(), name })
    await this.#write(() => this.#keep(host.saved))
  }

  async remove(id: HostId): Promise<void> {
    const host = this.#find(id)
    if (!host) return
    await this.#write(async () => {
      await host.unregister()
      // It stays one of the hosts until its keys are gone.
      await this.ports.book.remove(id)
      this.hosts.set(this.hosts.get().filter((each) => each !== host))
      host.stop()
    })
    await this.ports.cache.remove(id).catch((error: unknown) => this.ports.log('removing a session list', error))
  }

  #find(id: HostId): OneHost | undefined {
    return this.hosts.get().find((host) => host.id === id)
  }

  /** `computer`, with a number after it where another host is called that. */
  #nameFor(computer: string | undefined): string {
    const name = computer?.trim() || UNNAMED
    const taken = new Set(this.hosts.get().map(({ host }) => host.get().name))
    let free = name
    for (let number = 2; taken.has(free); number++) free = `${name} ${number}`
    return free
  }

  #save(saved: SavedHost): void {
    this.#write(() => this.#keep(saved)).catch((error: unknown) => this.ports.log('saving a host', error))
  }

  /** Saves a host, unless it was removed before its turn came. */
  async #keep(saved: SavedHost): Promise<void> {
    if (this.#find(saved.host.id)) await this.ports.book.save(saved)
  }

  #write(change: () => Promise<void>): Promise<void> {
    const written = this.#writing.then(change)
    this.#writing = written.catch(() => {})
    return written
  }
}
