import type { Allowed, Watch } from '../../modules/watch/src'
import type { SavedHost } from '../runtime/ports'
import { Cell } from '../runtime/store'
import type { HostId } from '../runtime/types'

interface Parts {
  /** Null on a phone that has none. */
  readonly watch: Watch | null
  readonly hosts: () => Promise<readonly SavedHost[]>
  /** What a login takes, as the plan has it. */
  readonly login: () => Promise<{ sshPublicPoint: number[]; deviceKey: number[]; capabilities: readonly string[] }>
  readonly log: (what: string, error: unknown) => void
}

const OFF: Allowed = { on: false, notifications: true, unrestricted: true }

/** The switch for notifications, and what is handed over for them while it is on. */
export class Notifying {
  readonly allowed: Cell<Allowed>
  readonly #parts: Parts
  /** What was handed over last. */
  #plan: string | null = null
  /** One change after another, so what is handed over last is the newest. */
  #changing: Promise<unknown> = Promise.resolve()

  constructor(parts: Parts) {
    this.#parts = parts
    this.allowed = new Cell(parts.watch?.allowed() ?? OFF)
  }

  get available(): boolean {
    return this.#parts.watch !== null
  }

  /** The user, or the system, may have changed it elsewhere. */
  look(): void {
    const now = this.#parts.watch?.allowed() ?? OFF
    const was = this.allowed.get()
    if (now.on !== was.on || now.notifications !== was.notifications || now.unrestricted !== was.unrestricted) {
      this.allowed.set(now)
    }
  }

  /** The user turned it on or off. On, the system asks them for what is missing. */
  async turn(on: boolean): Promise<void> {
    const { watch } = this.#parts
    if (!watch) return
    await this.#change('turning notifications on or off', async () => {
      this.#plan = null
      if (on) await this.#handOver(watch)
      else await watch.off()
    })
    this.look()
    if (!this.allowed.get().on) return
    if (!this.allowed.get().notifications) await watch.askToNotify()
    this.look()
    const { notifications, unrestricted } = this.allowed.get()
    if (notifications && !unrestricted) watch.askToRun()
  }

  /** A host was added, changed or removed, or its keys were learned. */
  hostsChanged(): Promise<void> {
    const { watch } = this.#parts
    if (!watch) return Promise.resolve()
    return this.#change('handing over the hosts', async () => {
      if (watch.allowed().on) await this.#handOver(watch)
    })
  }

  /** The user has a session on the screen. */
  seen(host: HostId, session: number): void {
    this.#parts.watch?.seen(host, session)
  }

  /** Opens what puts right what is missing. */
  putRight(): void {
    if (!this.allowed.get().notifications) this.#parts.watch?.openNotifications()
    else this.#parts.watch?.askToRun()
  }

  async #handOver(watch: Watch): Promise<void> {
    const [hosts, login] = await Promise.all([this.#parts.hosts(), this.#parts.login()])
    const plan = JSON.stringify({ ...login, hosts: hosts.flatMap(hostOf) })
    if (plan === this.#plan) return
    await watch.watch(plan)
    this.#plan = plan
  }

  #change(what: string, change: () => Promise<void>): Promise<void> {
    const changed = this.#changing.then(change).catch((error: unknown) => this.#parts.log(what, error))
    this.#changing = changed
    return changed
  }
}

/** A host whose keys are not known yet is left out: only the user's first connection there pins them. */
function hostOf({ host, known }: SavedHost) {
  if (!known) return []
  const { id, name, address } = host
  const { sshHostKey, flotiHostKey, flotiPath, route = null } = known
  return [{ id, name, ...address, sshHostKey, flotiHostKey, flotiPath, route }]
}
