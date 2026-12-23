import type { ClientMessage } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../../runtime/store'
import { type ChannelListener, type HostRuntime, RequestFailed, type Store } from '../../runtime/types'
import type { Row } from './rows'

/**
 * Where a text the user sent stands. `sending`: the host has not answered.
 * `unknown`: the connection ended before it did, so the text may be there or
 * not. `failed`: the host refused it. `dropped`: the session ended first.
 */
export type Standing = 'sending' | 'queued' | 'sent' | 'unknown' | 'failed' | 'dropped'

/** A text on its way to the session, as the chat shows it. */
export interface Outgoing {
  /** Stays its own from the press of Send to the last it is shown. */
  readonly key: string
  readonly text: string
  readonly standing: Standing
  /** It waits because a person typed in the session's terminal. */
  readonly behindTyping: boolean
  readonly cancelling: boolean
  /** Why it was refused, in the host's words. */
  readonly reason: string | null
  /** When the host queued it, by the host's clock, or null until it says. */
  readonly at: number | null
  /** The last block that was shown when it was typed in, or null. */
  readonly after: string | null
}

export interface OutboxView {
  /** What is typed and not sent. */
  readonly draft: string
  /** Oldest first. */
  readonly items: readonly Outgoing[]
  /** How many times something was sent from here. */
  readonly sends: number
}

/** A text sent from here. */
interface Mine {
  readonly key: string
  readonly text: string
  /** The newest message the host had when it was sent, or null when that was not known. */
  readonly newest: number | null
  /** The host's id for it, once known. */
  id: number | null
  fate: 'asked' | 'taken' | 'unknown' | 'failed'
  reason: string | null
}

/**
 * What the user writes to one session: the draft, and each text sent, until the
 * conversation has it. A text is asked for once. One whose answer never came is
 * looked for in the host's own list, and is sent again only by the user.
 */
export class Outbox implements ChannelListener<'session:messages'> {
  readonly #host: Pick<HostRuntime, 'request' | 'subscribe' | 'state'>
  readonly #session: number
  readonly #view = new Cell<OutboxView>({ draft: '', items: [], sends: 0 })
  #draft = ''
  #sends = 0
  #mine: Mine[] = []
  /** The host's list, or null until it has given one on this connection. */
  #listed: readonly ClientMessage[] | null = null
  /** Messages shown while they waited, so that what became of them is shown too. */
  readonly #shown = new Set<number>()
  readonly #cancelling = new Set<number>()
  /** Messages there is nothing more to show of. */
  readonly #done = new Set<number>()
  /** For each message that was typed in, the last block shown at the time. */
  readonly #after = new Map<number, string | null>()
  #last: () => string | null = () => null

  constructor(host: Pick<HostRuntime, 'request' | 'subscribe' | 'state'>, session: number) {
    this.#host = host
    this.#session = session
  }

  get view(): Store<OutboxView> {
    return this.#view
  }

  /** Follows the host's list. `last` answers the last block shown. Answers how to stop. */
  follow(last: () => string | null): () => void {
    this.#last = last
    const following = this.#host.subscribe('session:messages', { hostSessionId: this.#session }, this)
    return () => {
      following.unsubscribe()
      this.#listed = null
      this.#last = () => null
    }
  }

  write(draft: string): void {
    this.#draft = draft
    this.#publish()
  }

  /** Sends the draft. False when there is nothing in it, or no host to send it to. */
  send(): boolean {
    const text = this.#draft.trim()
    if (text === '' || !this.#isOnline()) return false
    this.#draft = ''
    this.#ask(text)
    return true
  }

  /** Sends a text again that was refused, or that may not have been sent. */
  sendAgain(key: string): void {
    const mine = this.#mine.find((each) => each.key === key)
    if (!mine || (mine.fate !== 'unknown' && mine.fate !== 'failed') || !this.#isOnline()) return
    this.#mine = this.#mine.filter((each) => each !== mine)
    this.#ask(mine.text)
  }

  /** Stops showing one that will not be sent. */
  dismiss(key: string): void {
    const id = this.#idOf(key)
    if (id !== null) this.#done.add(id)
    this.#mine = this.#mine.filter((each) => each.key !== key)
    this.#publish()
  }

  /** Takes back one that waits. It stays when it was typed in first. */
  cancel(key: string): void {
    const id = this.#idOf(key)
    if (id === null || this.#cancelling.has(id)) return
    this.#cancelling.add(id)
    this.#publish()
    this.#host
      .request('session:cancelQueued', { hostSessionId: this.#session, messageId: id })
      .then(
        ({ cancelled }) => {
          if (cancelled) this.#done.add(id)
        },
        // It still waits, for all that is known, and can be cancelled again.
        () => {}
      )
      .finally(() => {
        this.#cancelling.delete(id)
        this.#publish()
      })
  }

  snapshot(list: readonly ClientMessage[]): void {
    this.#listed = list
    this.#claim()
    // The conversation comes afresh as well, with what was typed in meanwhile.
    for (const { id, state } of list) if (state === 'sent') this.#done.add(id)
    this.#publish()
  }

  event(list: readonly ClientMessage[]): void {
    this.#listed = list
    this.#publish()
  }

  #isOnline(): boolean {
    return this.#host.state.get().state === 'online'
  }

  #idOf(key: string): number | null {
    const mine = this.#mine.find((each) => each.key === key)
    if (mine) return mine.id
    return this.#listed?.find(({ id }) => keyOf(id) === key)?.id ?? null
  }

  #ask(text: string): void {
    const newest = this.#listed && this.#listed.reduce((most, { id }) => Math.max(most, id), 0)
    const mine: Mine = { key: `sent ${++this.#sends}`, text, newest, id: null, fate: 'asked', reason: null }
    this.#mine.push(mine)
    this.#publish()
    this.#host
      .request('session:enqueue', { hostSessionId: this.#session, text })
      .then(
        ({ messageId }) => {
          mine.id = messageId
          mine.fate = 'taken'
        },
        (error: unknown) => {
          // The host's list may have told of it already.
          if (mine.id !== null) return
          const refused = error instanceof RequestFailed && error.kind === 'refused'
          mine.fate = refused ? 'failed' : 'unknown'
          mine.reason = refused ? error.message : null
        }
      )
      .finally(() => this.#publish())
  }

  /** Finds the texts whose answer has not come in the host's list: newer than what it had, and the same. */
  #claim(): void {
    const taken = new Set(this.#mine.map(({ id }) => id))
    for (const mine of this.#mine) {
      const { newest } = mine
      if (mine.id !== null || mine.fate === 'failed' || newest === null) continue
      const found = this.#listed?.find(({ id, text }) => id > newest && text === mine.text && !taken.has(id))
      if (!found) continue
      mine.id = found.id
      mine.fate = 'taken'
      taken.add(found.id)
    }
  }

  #publish(): void {
    this.#claim()
    const listed = this.#listed ?? []
    const newest = listed.at(-1)?.id ?? 0
    const byId = new Map(listed.map((message) => [message.id, message]))
    // The host lists only the latest of those that wait no more.
    this.#mine = this.#mine.filter(
      ({ id }) => id === null || !(this.#done.has(id) || (byId.get(id)?.state === 'cancelled') || (id < newest && !byId.has(id)))
    )
    const mine = new Map(this.#mine.map((each) => [each.id, each]))
    const items: Outgoing[] = []
    for (const message of listed) {
      const own = mine.get(message.id)
      if (message.state === 'queued' || own) this.#shown.add(message.id)
      if (message.state === 'cancelled' || this.#done.has(message.id) || !this.#shown.has(message.id)) continue
      if (message.state === 'sent' && !this.#after.has(message.id)) this.#after.set(message.id, this.#last())
      items.push({
        key: own?.key ?? keyOf(message.id),
        text: message.text,
        standing: message.state,
        behindTyping: message.waitsFor === 'personTyped',
        cancelling: this.#cancelling.has(message.id),
        reason: null,
        at: message.at,
        after: this.#after.get(message.id) ?? null
      })
    }
    for (const { key, text, id, fate, reason } of this.#mine) {
      if (id !== null && byId.has(id)) continue
      const standing = fate === 'asked' || fate === 'taken' ? 'sending' : fate
      items.push({ key, text, standing, behindTyping: false, cancelling: false, reason, at: null, after: null })
    }
    this.#view.set({ draft: this.#draft, items, sends: this.#sends })
  }
}

const keyOf = (id: number) => `message ${id}`

/** The last block of `rows`, or null when there is none. */
export function lastOf(rows: readonly Row[]): string | null {
  const row = rows.findLast(({ kind }) => kind !== 'answered')
  switch (row?.kind) {
    case 'text':
      return row.block.id
    case 'tools':
      return row.tools.at(-1)?.id ?? null
    case 'edit':
      return row.tool.id
    case 'todos':
      return row.calls.at(-1)?.id ?? null
    default:
      return null
  }
}

/**
 * Those of `items` to show under `rows`. One that was typed in goes once the
 * conversation has it, or has gone on, or the next one was typed in: not every
 * text is recorded as it was sent, such as a command's.
 */
export function pending(items: readonly Outgoing[], rows: readonly Row[]): readonly Outgoing[] {
  const last = lastOf(rows)
  const isRecorded = ({ text, at }: Outgoing) =>
    rows.some(
      (row) =>
        row.kind === 'text' && row.block.kind === 'user' && row.block.at >= (at ?? 0) && plain(row.block.text) === plain(text)
    )
  const newest = items.findLast(({ standing }) => standing === 'sent')
  return items.filter((item) => item.standing !== 'sent' || (item === newest && item.after === last && !isRecorded(item)))
}

const plain = (text: string) => text.replaceAll(/\r\n?/g, '\n').trim()

const outboxes = new WeakMap<object, Map<number, Outbox>>()

/** The one outbox of a session, which keeps what was typed for as long as the app runs. */
export function outboxOf(host: HostRuntime, session: number): Outbox {
  let ofHost = outboxes.get(host)
  if (!ofHost) outboxes.set(host, (ofHost = new Map()))
  let outbox = ofHost.get(session)
  if (!outbox) ofHost.set(session, (outbox = new Outbox(host, session)))
  return outbox
}
