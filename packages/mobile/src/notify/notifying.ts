import type { Push, PushState } from '../../modules/push/src'
import type { SavedHost } from '../runtime/ports'
import { Cell } from '../runtime/store'
import type { HostId, HostSession } from '../runtime/types'

interface Parts {
  /** Null on a phone that has none. */
  readonly push: Push | null
  readonly hosts: () => Promise<readonly SavedHost[]>
  /** What a login takes, as the plan has it. */
  readonly login: () => Promise<{ sshPublicPoint: number[]; deviceKey: number[]; capabilities: readonly string[] }>
  readonly log: (what: string, error: unknown) => void
}

const NONE: PushState = { on: false, notifications: true, push: 'ready' }

/** The switch for notifications, and what is handed over for them while it is on. */
export class Notifying {
  readonly state: Cell<PushState>
  /** Counts what the phone's own part had to tell, such as a reply that did not get there. */
  readonly news = new Cell(0)
  readonly #parts: Parts
  /** What was handed over last. */
  #plan: string | null = null
  /** One change after another, so what is handed over last is the newest. */
  #changing: Promise<unknown> = Promise.resolve()

  constructor(parts: Parts) {
    this.#parts = parts
    this.state = new Cell(parts.push?.state() ?? NONE)
  }

  get available(): boolean {
    return this.#parts.push !== null
  }

  /** The user, or the system, may have changed it elsewhere. */
  look(): void {
    const now = this.#parts.push?.state() ?? NONE
    const was = this.state.get()
    if (now.on !== was.on || now.notifications !== was.notifications || now.push !== was.push) this.state.set(now)
  }

  /** The phone's own part has something to tell. */
  told(): void {
    this.look()
    this.news.set(this.news.get() + 1)
  }

  /** The user turned it on or off. On, the system asks them whether the app may notify. */
  async turn(on: boolean): Promise<void> {
    const { push } = this.#parts
    if (!push) return
    await this.#change('turning notifications on or off', async () => {
      this.#plan = null
      if (on) await this.#handOver(push)
      else await push.off()
    })
    this.look()
    const { on: isOn, notifications } = this.state.get()
    if (!isOn || notifications) return
    await push.askToNotify()
    this.look()
  }

  /** A host was added, changed or removed, or its keys were learned. */
  hostsChanged(): Promise<void> {
    const { push } = this.#parts
    if (!push) return Promise.resolve()
    return this.#change('handing over the hosts', async () => {
      if (push.state().on) await this.#handOver(push)
    })
  }

  /** The user has a session on the screen. */
  seen(host: HostId, session: number): void {
    this.#parts.push?.seen(host, session)
  }

  /** The user left its page. */
  left(host: HostId, session: number): void {
    this.#parts.push?.left(host, session)
  }

  /** A reply to a session that did not get there from its notification, and how to say it was used. */
  async unsent(host: HostId, session: number): Promise<{ text: string; used: () => void } | null> {
    const { push } = this.#parts
    const text = (await push?.unsent(host, session)) ?? null
    if (!push || text === null) return null
    const used = () => {
      push.drop(host, session, text).catch((error: unknown) => this.#parts.log('dropping a reply that was used', error))
    }
    return { text, used }
  }

  /** Puts right what stands in the way, or opens where the user can. */
  putRight(): void {
    const { push } = this.#parts
    const { notifications } = this.state.get()
    if (notifications) push?.again()
    else push?.openNotifications()
  }

  async #handOver(push: Push): Promise<void> {
    const [hosts, login] = await Promise.all([this.#parts.hosts(), this.#parts.login()])
    const plan = JSON.stringify({ ...login, hosts: hosts.flatMap(hostOf) })
    if (plan === this.#plan) return
    await push.use(plan)
    this.#plan = plan
  }

  #change(what: string, change: () => Promise<void>): Promise<void> {
    const changed = this.#changing.then(change).catch((error: unknown) => this.#parts.log(what, error))
    this.#changing = changed
    return changed
  }
}

/** The sessions whose notification still says how they are, by what it says. One whose state is not known keeps it. */
export function standing(sessions: readonly HostSession[]): { needsYou: number[]; finished: number[] } {
  const ids = (still: (session: HostSession) => boolean) => sessions.filter(still).map(({ id }) => id)
  return {
    needsYou: ids(({ state }) => state === 'waiting' || state === 'unknown'),
    finished: ids(({ state, behind }) => state !== 'working' || behind === true)
  }
}

/** What keeps notifications from coming, and what the user can press for it, or null. */
export function missingFrom({ on, notifications, push }: PushState, os: string): { says: string; press: string | null } | null {
  if (push === 'notSetUp') return { says: 'Push is not set up in this build.', press: null }
  if (push === 'noPlayServices') return { says: 'They need Google Play services, which this phone does not have.', press: null }
  if (!on) return null
  if (!notifications) return { says: `Blocked in ${os === 'ios' ? 'iPhone' : 'Android'} settings.`, press: 'Open settings' }
  return push === 'unreachable' ? { says: `${os === 'ios' ? 'Apple' : 'Google'} could not be reached.`, press: 'Try again' } : null
}

/** A host whose keys are not known yet is left out: only the user's first connection there pins them. */
function hostOf({ host, known }: SavedHost): object[] {
  if (!known) return []
  const { id, name, address, door } = host
  const { sshHostKey, flotiHostKey, flotiPath, route = null } = known
  if (door) return [{ id, name, flotiHostKey, door }]
  return [{ id, name, ...address, sshHostKey, flotiHostKey, flotiPath, route }]
}
