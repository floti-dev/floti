/**
 * How long connections and openings of a chat took, sent to the host for a user
 * who asked it to keep that. Nothing waits for any of it, and nothing of it is
 * shown, logged or written on the phone.
 */
import type {
  ConnectionTiming,
  SentTiming,
  Timing,
  TimingNetwork,
  TimingWay,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Link } from './ports'
import { STEPS, type Tried } from './steps'
import { RequestFailed } from './types'

/** How many wait to be sent, the newest. The host takes as many at once. */
export const MOST_TIMINGS = 100

/** The most a host takes for a time. */
const LONGEST = 2 ** 32 - 1

/** A time as the host takes it. The phone's clock may have been set back meanwhile. */
export const msOf = (ms: number): number => Math.min(Math.max(0, Math.round(ms)), LONGEST)

export function wayOf(link: Link | null): TimingWay {
  const way = link?.way()
  if (!link || !way) return 'unknown'
  if (!way.byRoute) return 'ssh'
  return link.relayed() ? 'relayed' : 'direct'
}

/** The connection `link` as it was made, or failed. */
export function connectionTiming({ connected, times }: Tried, link: Link, network: TimingNetwork): ConnectionTiming {
  const steps: ConnectionTiming['steps'] = {}
  for (const step of STEPS) {
    const ms = times[step]
    if (ms !== undefined) steps[step] = msOf(ms)
  }
  return { made: connected, steps, bytes: link.received(), way: wayOf(link), network }
}

/** Whether a host takes timings at all: one before protocol 4.51 is not asked. */
export const takesTimings = ({ protocol: { major, minor } }: Pick<Welcome, 'protocol'>): boolean =>
  major > 4 || (major === 4 && minor >= 51)

interface Waiting {
  readonly timing: Timing
  /** When it was over. */
  readonly at: number
  /** It was sent once, and that failed. */
  readonly failed: boolean
}

/** The timings of one host, on their way there. */
export class Timings {
  /** The oldest first. */
  #waiting: readonly Waiting[] = []
  #link: Link | null = null
  /** Whether the host keeps them, as far as it has said on this connection. */
  #kept: 'unasked' | 'asked' | 'yes' | 'no' = 'unasked'
  #sending = false
  #isDue = false

  /** `isQuiet` is whether nothing that the user waits for is on its way. */
  constructor(
    private readonly now: () => number,
    private readonly isQuiet: () => boolean
  ) {}

  /** There is another connection, or null for none. `takes` is whether its host takes timings. */
  carryOver(link: Link | null, takes: boolean): void {
    this.#link = link
    this.#kept = link && !takes ? 'no' : 'unasked'
    if (this.#kept === 'no') this.#waiting = []
  }

  /** Keeps `timing`, which is just over, until it is sent. It is not sent by this. */
  add(timing: Timing): void {
    if (this.#kept !== 'no') this.#wait([...this.#waiting, { timing, at: this.now(), failed: false }])
  }

  /**
   * Asks and sends what there is, unless the user waits for something. To be
   * called whenever that may have changed: it looks once what calls it is done.
   */
  advance(): void {
    if (this.#isDue || !this.#link) return
    this.#isDue = true
    void Promise.resolve().then(() => {
      this.#isDue = false
      this.#send()
    })
  }

  #send(): void {
    const link = this.#link
    if (!link || !this.isQuiet()) return
    if (this.#kept === 'unasked') {
      this.#kept = 'asked'
      link.request('timings:wanted', null).then(
        (kept) => this.#answered(link, kept === true),
        // One that ended first is asked on the next.
        (error: unknown) => {
          if (!(error instanceof RequestFailed && error.kind === 'offline')) this.#answered(link, false)
        }
      )
      return
    }
    // One that failed goes with the next, and not by itself.
    if (this.#kept !== 'yes' || this.#sending || !this.#waiting.some(({ failed }) => !failed)) return
    const sent = this.#waiting
    this.#waiting = []
    this.#sending = true
    const over = () => {
      this.#sending = false
      this.advance()
    }
    const now = this.now()
    const timings: SentTiming[] = sent.map(({ timing, at }) => ({ agoMs: msOf(now - at), timing }))
    link.request('timings:add', timings).then(
      (kept) => {
        if (kept !== true) this.#answered(link, false)
        over()
      },
      () => {
        const again = sent.filter(({ failed }) => !failed).map((each) => ({ ...each, failed: true }))
        this.#wait([...again, ...this.#waiting])
        over()
      }
    )
  }

  #answered(link: Link, kept: boolean): void {
    // One that ended meanwhile says nothing of the next.
    if (this.#link !== link) return
    this.#kept = kept ? 'yes' : 'no'
    if (!kept) this.#waiting = []
    this.advance()
  }

  #wait(timings: readonly Waiting[]): void {
    this.#waiting = timings.slice(-MOST_TIMINGS)
  }
}
