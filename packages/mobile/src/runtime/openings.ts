import type {
  ConversationSnapshot,
  OpeningTiming,
  TimingNetwork,
  TimingWay
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Clock, Link, SnapshotCame } from './ports'
import { msOf, wayOf } from './timings'

/** How long a tap waits for its page, in ms. One whose page comes later, or never, says nothing. */
const PAGE_WITHIN = 5_000

/** What the pages tell of the chats on them. It changes nothing they do. */
export interface ChatsOpened {
  /** The user tapped what leads to the page of `session`. Not told, the tap counts from when the page is on show. */
  tapped(session: number): void
  /** The chat of `session`, or what stands for one with nothing in it, is on the screen. */
  drawn(session: number): void
  /** The user went from the chat of `session` to its terminal. */
  left(session: number): void
  /** What the page of `session` shows is no chat. */
  none(session: number): void
}

/** What was so at the tap. */
interface Tap {
  readonly session: number
  readonly at: number
  readonly connected: boolean
  readonly network: TimingNetwork
}

interface Opening extends Tap {
  had: boolean
  refused: boolean
  /** When it was asked for. */
  asked: number | null
  /** It came, which nothing after it changes. `when` is absent where the core does not know. */
  came: { readonly when: SnapshotCame | undefined; readonly hostMs: number | undefined; readonly way: TimingWay } | null
}

/** Times each chat the user opens, from the tap until it is drawn or they leave it. One at a time. */
export class Openings implements ChatsOpened {
  #link: Link | null = null
  #tap: Tap | null = null
  #callOffTap = () => {}
  #opening: Opening | null = null
  /** The session whose page is on show. */
  #shown: number | null = null
  /** The last one that was drawn, while its page is there: coming back to it from a sheet opens nothing. */
  #drawn: number | null = null

  constructor(
    private readonly clock: Clock,
    private readonly network: () => TimingNetwork,
    /** Told once an opening or the wait for its page is over, with its timing where it has one. */
    private readonly over: (timing: OpeningTiming | null) => void
  ) {}

  /** Whether the user waits for a chat, or for its page. */
  get waits(): boolean {
    return this.#opening !== null || this.#tap !== null
  }

  tapped(session: number): void {
    if (this.#shown === session) return
    this.#callOffTap()
    this.#tap = this.#begin(session)
    this.#callOffTap = this.clock.after(PAGE_WITHIN, () => {
      this.#tap = null
      this.over(null)
    })
  }

  /** The page of `session` is on show, or null for none. `chat` is how far its chat is. */
  show(session: number | null, chat: 'no' | 'asked' | 'here'): void {
    this.#shown = session
    const before = this.#opening
    const left = before && this.#timed(before, { leftMs: this.#since(before) })
    this.#opening = null
    if (session !== null) {
      // No timer runs while the app is behind.
      const isOld = this.#tap !== null && this.clock.now() - this.#tap.at >= PAGE_WITHIN
      const tap = this.#tap?.session === session && !isOld ? this.#tap : null
      this.#callOffTap()
      this.#tap = null
      if (tap || this.#drawn !== session) {
        this.#drawn = null
        const from = tap ?? this.#begin(session)
        this.#opening = { ...from, had: chat === 'here', refused: false, asked: chat === 'asked' ? from.at : null, came: null }
      }
    }
    if (left) this.over(left)
  }

  /** What was on its way comes no more, and is asked for again on `link`. What came stays. */
  carryOver(link: Link | null): void {
    this.#link = link
    if (this.#opening?.came === null) this.#opening.asked = null
  }

  /** The chat of `session` is asked for. */
  asked(session: number | null): void {
    const opening = this.#of(session)
    if (opening?.came === null) opening.asked = this.clock.now()
  }

  /** It came. `when` is when it did, where the core knows. */
  came(session: number | null, { tookMs }: Partial<ConversationSnapshot>, when?: SnapshotCame): void {
    const opening = this.#of(session)
    if (opening?.came === null) opening.came = { when, hostMs: tookMs, way: wayOf(this.#link) }
  }

  /** The host does not give it. */
  refused(session: number | null): void {
    const opening = this.#of(session)
    if (opening) opening.refused = true
  }

  /** Nothing follows the chat of `session` any more. */
  gone(session: number | null): void {
    if (this.#drawn === session) this.#drawn = null
  }

  drawn(session: number): void {
    const opening = this.#of(session)
    if (!opening) return
    // What is drawn and did not come was here already.
    const had = opening.had || (opening.came === null && !opening.refused)
    this.#drawn = session
    this.#end({ ...this.#timed(opening, { drawnMs: this.#since(opening) }), had })
  }

  left(session: number): void {
    const opening = this.#of(session)
    if (opening) this.#end(this.#timed(opening, { leftMs: this.#since(opening) }))
  }

  /** The user left the app. */
  away(): void {
    if (this.#opening) this.left(this.#opening.session)
  }

  none(session: number): void {
    if (this.#of(session)) this.#end(null)
  }

  #begin(session: number): Tap {
    return { session, at: this.clock.now(), connected: this.#link !== null, network: this.network() }
  }

  #of(session: number | null): Opening | null {
    return this.#opening?.session === session ? this.#opening : null
  }

  #end(timing: OpeningTiming | null): void {
    this.#opening = null
    this.over(timing)
  }

  #since({ at }: Opening, then = this.clock.now()): number {
    return msOf(then - at)
  }

  #timed(opening: Opening, end: { drawnMs: number } | { leftMs: number }): OpeningTiming {
    const { connected, network, had, asked, came } = opening
    return {
      connected,
      had,
      ...(asked !== null && { askedMs: this.#since(opening, asked) }),
      ...(came?.when && {
        firstMs: this.#since(opening, came.when.firstAt),
        wholeMs: this.#since(opening, came.when.wholeAt),
        bytes: came.when.bytes
      }),
      ...(came?.hostMs !== undefined && { hostMs: came.hostMs }),
      ...end,
      way: came ? came.way : wayOf(this.#link),
      network
    }
  }
}
