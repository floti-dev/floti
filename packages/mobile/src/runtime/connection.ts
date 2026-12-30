import type { Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type AddKey, type Clock, type Dial, type KnownHost, type Link, type LinkEvents, type Network, NotConnected } from './ports'
import { onlyTheUserCanFix, waitAfter } from './retries'
import { Cell } from './store'
import type { Host, HostCode, HostProblem, HostState, KeyFailure } from './types'

/** A connection that lasted this long was a good one: the waits start over. */
const STEADY = 10_000

/**
 * On resume, how long the old connection has to answer before a new one is begun
 * beside it: twice its last round trip, within these.
 */
const LEAST_HEAD_START = 250
const MOST_HEAD_START = 2_000

/** Away this long, the phone has most likely ended the old connection, which gets no head start then. QUIC gives one up by itself after as long. */
const LONG_AWAY = 30_000

/** On resume, how long what was live may still be shown as live, unproven. */
const BENEFIT = 1_000

/** On resume, how long the old connection may say nothing at all. */
const PROBE = 5_000

const SILENT: HostProblem = { kind: 'lost', reason: 'The host did not answer.' }

export interface Phone {
  readonly network: Network
  readonly inFront: boolean
}

interface Attempt {
  readonly link: Link
}

interface Live {
  readonly link: Link
  readonly welcome: Welcome
  readonly since: number
  /** How long its last round trip took, or null while none was timed. */
  roundTrip: number | null
}

/**
 * Keeps one connection to one host. It owns every retry:
 *
 * - A connection that ends is made again at once, then after 1 s doubling to
 *   30 s, only while the app is in front and the phone has a network.
 * - A network change and the app coming to the front try at once.
 * - Coming to the front with a connection from before, it is asked whether it
 *   still answers and raced by a new one: the first good one is kept and the
 *   other closed.
 * - One that is made and then says nothing is ended by `unanswered()`.
 * - What only the user can fix waits for `retry()`, or for `letIn()` where the
 *   phone's key is what is missing.
 */
export class Connector {
  readonly state: Cell<HostState>
  #live: Live | null = null
  #attempt: Attempt | null = null
  /** The old connection is being asked, by the race of this number. */
  #asking = 0
  #races = 0
  #failures = 0
  #last: HostProblem | null = null
  /** The SSH key a computer proved when it refused the phone's: it is held to it from then on. */
  #sshHostKey: string | null = null
  /** The phone's key is being added there. */
  #adding: AbortController | null = null
  /** When the app went behind, until the connection has answered since. */
  #unproven: number | null = null
  #timers = new Set<() => void>()
  #phone: Phone
  #stopped = false

  constructor(
    private readonly options: {
      readonly clock: Clock
      readonly dial: Dial
      readonly addKey: AddKey
      readonly phone: Phone
      /** Read at each attempt. */
      readonly target: () => { host: Host; known: KnownHost | null; code: HostCode | null }
      /** A host being added: an attempt that fails is not made again by itself. */
      readonly trial: () => boolean
      /** Given each connection as it is made, and null when there is none. */
      readonly carry: (link: Link | null) => void
      /** Given each attempt that failed. */
      readonly failed: (link: Link) => void
      /** What each connection learned of the host. */
      readonly learned: (known: KnownHost, welcome: Welcome) => void
    }
  ) {
    this.#phone = options.phone
    this.state = new Cell<HostState>({ state: 'connecting', step: 'reaching', after: null })
  }

  get link(): Link | null {
    return this.#live?.link ?? null
  }

  /** When the connection there is, or was last, was known to be good. */
  get goodAt(): number {
    return this.#unproven ?? this.options.clock.now()
  }

  /** Connects, unless the phone is without a network or the app is behind. */
  start(): void {
    this.#try()
  }

  /** The user asked: whatever it waits for, it tries now, afresh where it has not got in yet. */
  retry(): void {
    const state = this.state.get()
    const gotIn = this.#attempt !== null && state.state === 'connecting' && state.step === 'asking'
    if (this.#live || gotIn || this.#adding) return
    this.#failures = 0
    this.#try()
  }

  /** Adds the phone's key over a login with `password`, then connects with the key. */
  async letIn(password: string): Promise<KeyFailure | null> {
    const sshHostKey = this.#sshHostKey
    const { address } = this.options.target().host
    if (this.#live || this.#attempt || this.#adding || sshHostKey === null || !address) return null
    const adding = new AbortController()
    this.#adding = adding
    let failure: KeyFailure | null = null
    let problem: HostProblem | null = null
    try {
      failure = await this.options.addKey(address, sshHostKey, password, adding.signal)
    } catch (error) {
      problem = problemOf(error)
    }
    // Given up meanwhile.
    if (this.#adding !== adding) return null
    this.#adding = null
    if (problem) this.#failed(problem)
    else if (!failure) this.retry()
    return failure
  }

  /** What `link` was asked as it was made was not answered in time: its path is gone, and nothing says so. */
  unanswered(link: Link): void {
    if (this.#live?.link !== link) return
    // The first is made again at once. A host that stays silent is asked less and less.
    this.#ended(SILENT, this.#failures)
  }

  /** Where the host is, or what lets the phone in there, has changed: what there is goes the old way. */
  startOver(): void {
    this.#drop()
    this.#failures = 0
    this.#last = null
    this.#sshHostKey = null
    this.#try()
  }

  phoneChanged(phone: Phone): void {
    const before = this.#phone
    this.#phone = phone
    if (this.#stopped) return
    if (before.inFront && !phone.inFront) this.#unproven ??= this.options.clock.now()
    if (!phone.network.connected) {
      if (before.network.connected) this.#lostNetwork()
      return
    }
    if (!phone.inFront) {
      // Timers stop once the app is behind, so nothing is left to one, and an
      // attempt would be cut off half way.
      if (before.inFront) this.#pause()
      return
    }
    const moved = !before.network.connected || before.network.via !== phone.network.via
    if (!moved && before.inFront) return
    if (this.#waitsForTheUser()) return
    this.#failures = 0
    if (this.#live) this.#race(this.#live)
    else this.#try()
  }

  /** Ends it for good. */
  stop(): void {
    this.#stopped = true
    this.#drop()
  }

  #waitsForTheUser(): boolean {
    const state = this.state.get()
    return state.state === 'offline' && !state.retries
  }

  #try(): void {
    this.#callOff()
    if (this.#stopped) return
    const { network, inFront } = this.#phone
    if (!network.connected) {
      this.#noNetwork()
      return
    }
    // Behind, it is on its way too: it goes on once the app is in front.
    this.state.set({ state: 'connecting', step: 'reaching', after: this.#last })
    if (!inFront) return
    this.#dial()
  }

  /** Begins an attempt, in place of any there is. */
  #dial(): void {
    this.#giveUpAttempt()
    const { host, known, code } = this.options.target()
    const events: LinkEvents = {
      loggedIn: () => {
        const state = this.state.get()
        if (this.#attempt?.link === link && state.state === 'connecting') {
          this.state.set({ ...state, step: 'asking' })
        }
      },
      closed: (problem) => {
        if (this.#live?.link === link) this.#ended(problem)
      }
    }
    const link: Link = this.options.dial(host, known, events, { sshHostKey: this.#sshHostKey, code })
    this.#attempt = { link }
    link.connect().then(
      ({ welcome, known }) => {
        if (this.#attempt?.link !== link) return link.close()
        this.#attempt = null
        this.options.learned(known, welcome)
        this.#install({ link, welcome, since: this.options.clock.now(), roundTrip: link.steps().welcome ?? null })
      },
      (error: unknown) => {
        link.close()
        if (this.#attempt?.link !== link) return
        this.#attempt = null
        this.options.failed(link)
        this.#failed(problemOf(error))
      }
    )
  }

  #install(live: Live): void {
    const old = this.#live
    this.#callOff()
    this.#asking = 0
    this.#live = live
    old?.link.close()
    this.#last = null
    this.state.set({ state: 'online', welcome: live.welcome })
    this.options.carry(live.link)
    this.#unproven = null
  }

  /** The connection ended. `failures` is how many in a row to wait for, where its age does not say. */
  #ended(problem: HostProblem, failures?: number): void {
    const live = this.#live
    if (!live) return
    this.#live = null
    this.#asking = 0
    this.#callOff()
    live.link.close()
    this.options.carry(null)
    this.#last = problem
    // An attempt that races it goes on in its place.
    if (this.#attempt) {
      this.state.set({ state: 'connecting', step: 'reaching', after: problem })
      return
    }
    const steady = this.options.clock.now() - live.since >= STEADY
    this.#failures = steady ? 0 : this.#failures + 1
    this.#wait(problem, failures)
  }

  /** An attempt failed. */
  #failed(problem: HostProblem): void {
    // The old connection may still answer.
    if (this.#asking !== 0) return
    this.#last = problem
    if (problem.kind === 'sshKeyRefused') this.#sshHostKey = problem.hostKey
    this.#failures += 1
    this.#wait(problem)
  }

  #wait(problem: HostProblem, failures = this.#failures): void {
    this.#callOff()
    if (onlyTheUserCanFix(problem) || this.options.trial()) {
      this.state.set({ state: 'offline', problem, retries: false })
      return
    }
    const ms = waitAfter(failures)
    if (ms === 0 && this.#phone.inFront) {
      this.#try()
      return
    }
    this.state.set({ state: 'offline', problem, retries: true })
    if (this.#phone.inFront) this.#after(ms, () => this.#try())
  }

  /** Asks `live` whether it still answers, and begins another beside it. */
  #race(live: Live): void {
    this.#callOff()
    this.#giveUpAttempt()
    const race = ++this.#races
    this.#asking = race
    const { clock } = this.options
    const wasLongAway = this.#unproven !== null && clock.now() - this.#unproven >= LONG_AWAY
    const headStart = Math.min(Math.max(2 * (live.roundTrip ?? 0), LEAST_HEAD_START), MOST_HEAD_START)
    // One that something still comes by is only slow.
    const dialOnce = () => {
      if (live.link.quiet() < headStart) this.#after(headStart, dialOnce)
      else this.#dial()
    }
    if (wasLongAway) this.#dial()
    else this.#after(headStart, dialOnce)
    this.#after(BENEFIT, () => {
      this.state.set({ state: 'connecting', step: 'reaching', after: null })
    })
    const settle = (answers: boolean) => {
      if (this.#asking !== race || this.#live !== live) return
      this.#asking = 0
      if (answers) {
        this.#callOff()
        this.#giveUpAttempt()
        this.#unproven = null
        this.state.set({ state: 'online', welcome: live.welcome })
        return
      }
      // Another is on its way, or has failed and is begun again.
      if (!this.#attempt) this.#dial()
      this.#ended(SILENT)
    }
    const ask = (): void => {
      const asked = clock.now()
      const answered = (answers: boolean) => {
        const took = clock.now() - asked
        if (answers) live.roundTrip = took
        const isRacing = this.#asking === race && this.#live === live
        // One that has ended says no at once. Asked again it would say so
        // without end, and nothing else in the app would have its turn.
        const isOnlySlow = !answers && took >= PROBE && live.link.quiet() < PROBE
        if (isRacing && isOnlySlow) ask()
        else settle(answers)
      }
      live.link.probe(PROBE).then(answered, () => settle(false))
    }
    ask()
  }

  #lostNetwork(): void {
    const state = this.state.get()
    // The network coming back would not put that right.
    if (state.state === 'offline' && onlyTheUserCanFix(state.problem)) return
    this.#drop()
    this.#noNetwork()
  }

  #noNetwork(): void {
    this.state.set({ state: 'offline', problem: { kind: 'noNetwork' }, retries: !this.options.trial() })
  }

  #pause(): void {
    this.#callOff()
    this.#giveUpAttempt()
    if (this.#live && this.#asking !== 0) this.state.set({ state: 'online', welcome: this.#live.welcome })
    this.#asking = 0
  }

  #drop(): void {
    this.#callOff()
    this.#giveUpAttempt()
    this.#adding?.abort()
    this.#adding = null
    this.#asking = 0
    const live = this.#live
    this.#live = null
    if (!live) return
    live.link.close()
    this.options.carry(null)
  }

  #giveUpAttempt(): void {
    const attempt = this.#attempt
    this.#attempt = null
    attempt?.link.close()
  }

  #after(ms: number, ring: () => void): void {
    const callOff = this.options.clock.after(ms, () => {
      this.#timers.delete(callOff)
      ring()
    })
    this.#timers.add(callOff)
  }

  #callOff(): void {
    for (const callOff of this.#timers) callOff()
    this.#timers.clear()
  }
}

function problemOf(error: unknown): HostProblem {
  if (error instanceof NotConnected) return error.problem
  return { kind: 'failed', reason: error instanceof Error ? error.message : String(error) }
}
