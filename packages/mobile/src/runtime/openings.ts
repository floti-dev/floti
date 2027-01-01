import type {
  ConversationSnapshot,
  OpeningTiming,
  TimingNetwork
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { CameAgo, Link } from './ports'
import { msOf, wayOf } from './timings'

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
  /** What had come by then on the connection there is. */
  bytes: number
}

interface Opening extends Tap {
  had: boolean
  refused: boolean
  /** When it was asked for, and came. */
  asked: number | null
  came: { readonly first: number; readonly whole: number; readonly hostMs: number | undefined; readonly bytes: number } | null
}

/** Times each chat the user opens, from the tap until it is drawn or they leave it. One at a time. */
export class Openings implements ChatsOpened {
  #link: Link | null = null
  #tap: Tap | null = null
  #opening: Opening | null = null
  /** The session whose page is on show. */
  #shown: number | null = null
  /** The last one that was drawn, while its page is there: coming back to it from a sheet opens nothing. */
  #drawn: number | null = null

  constructor(
    private readonly now: () => number,
    private readonly network: () => TimingNetwork,
    /** Told once an opening is over, with its timing where it has one. */
    private readonly over: (timing: OpeningTiming | null) => void
  ) {}

  /** Whether the user waits for a chat, or for its page. */
  get waits(): boolean {
    return this.#opening !== null || this.#tap !== null
  }

  tapped(session: number): void {
    if (this.#shown !== session) this.#tap = this.#begin(session)
  }

  /** The page of `session` is on show, or null for none. `chat` is how far its chat is. */
  show(session: number | null, chat: 'no' | 'asked' | 'here'): void {
    this.#shown = session
    const before = this.#opening
    const left = before && this.#timed(before, { leftMs: this.#since(before) })
    this.#opening = null
    if (session !== null) {
      const tap = this.#tap?.session === session ? this.#tap : null
      this.#tap = null
      if (tap || this.#drawn !== session) {
        this.#drawn = null
        const from = tap ?? this.#begin(session)
        this.#opening = { ...from, had: chat === 'here', refused: false, asked: chat === 'asked' ? from.at : null, came: null }
      }
    }
    if (left) this.over(left)
  }

  /** What was on its way comes no more, and is asked for again on `link`. */
  carryOver(link: Link | null): void {
    this.#link = link
    // The next link counts from nothing.
    if (this.#tap) this.#tap.bytes = 0
    if (this.#opening) Object.assign(this.#opening, { asked: null, came: null, bytes: 0 })
  }

  /** The chat of `session` is asked for. */
  asked(session: number | null): void {
    const opening = this.#of(session)
    if (opening) opening.asked = this.now()
  }

  /** It came. `ago` says when, where the core knows. */
  came(session: number | null, { tookMs }: Partial<ConversationSnapshot>, ago?: () => CameAgo | null): void {
    const opening = this.#of(session)
    if (!opening || opening.came) return
    const now = this.now()
    const { first, whole } = ago?.() ?? { first: 0, whole: 0 }
    const bytes = Math.max(0, (this.#link?.received() ?? 0) - opening.bytes)
    opening.came = { first: now - first, whole: now - whole, hostMs: tookMs, bytes }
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
    const link = this.#link
    return { session, at: this.now(), connected: link !== null, network: this.network(), bytes: link?.received() ?? 0 }
  }

  #of(session: number | null): Opening | null {
    return this.#opening?.session === session ? this.#opening : null
  }

  #end(timing: OpeningTiming | null): void {
    this.#opening = null
    this.over(timing)
  }

  #since({ at }: Opening, then = this.now()): number {
    return msOf(then - at)
  }

  #timed(opening: Opening, end: { drawnMs: number } | { leftMs: number }): OpeningTiming {
    const { connected, network, had, asked, came } = opening
    return {
      connected,
      had,
      ...(asked !== null && { askedMs: this.#since(opening, asked) }),
      ...(came && {
        firstMs: this.#since(opening, came.first),
        wholeMs: this.#since(opening, came.whole),
        ...(came.hostMs !== undefined && { hostMs: came.hostMs }),
        bytes: came.bytes
      }),
      ...end,
      way: wayOf(this.#link),
      network
    }
  }
}
