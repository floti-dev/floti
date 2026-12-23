import type { ClientMessage } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type Attachment, MOST_PICTURES } from '../../pictures/attachment'
import { isOnline, upload } from '../../pictures/upload'
import { Cell } from '../../runtime/store'
import { type ChannelListener, type HostRuntime, RequestFailed, type Store } from '../../runtime/types'
import type { Row } from './rows'

/**
 * Where a message the user sent stands. `uploading`: its pictures, or those of
 * one before it, are on their way. `sending`: the host has not answered.
 * `unknown`: the connection ended before it did, so the message may be there or
 * not. `failed`: it was refused. `dropped`: the host gave it up, as the session
 * ended or a picture was gone.
 */
export type Standing = 'uploading' | 'sending' | 'queued' | 'sent' | 'unknown' | 'failed' | 'dropped'

/** A message on its way to the session, as the chat shows it. */
export interface Outgoing {
  /** Stays its own from the press of Send to the last it is shown. */
  readonly key: string
  readonly text: string
  /** Its pictures, where it was sent from here. */
  readonly pictures: readonly Attachment[]
  readonly pictureCount: number
  readonly standing: Standing
  /** It was dropped, and may have been typed in all the same. */
  readonly unsure: boolean
  /** Whether it can be sent again from here. */
  readonly again: boolean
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
  /** The pictures that go with it. */
  readonly pictures: readonly Attachment[]
  /** Why one was not added or not sent, in a sentence, or null. */
  readonly trouble: string | null
  /** Oldest first. */
  readonly items: readonly Outgoing[]
  /** How many times something was sent from here. */
  readonly sends: number
}

/** A message sent from here. */
interface Mine {
  readonly key: string
  readonly text: string
  pictures: readonly Attachment[]
  /** What the host knows each of its pictures by. */
  readonly uploadIds: readonly string[]
  /** Aborted to stop its pictures. */
  readonly stop: AbortController
  /** The newest message the host had when it was sent, or null when that was not known. */
  newest: number | null
  /** The host's id for it, once known. */
  id: number | null
  fate: 'uploading' | 'asked' | 'taken' | 'unknown' | 'failed'
  reason: string | null
}

/**
 * What the user writes to one session: the draft and its pictures, and each
 * message sent, until the conversation has it. One is asked for once, after its
 * pictures have arrived, and none overtakes another. One whose answer never came is
 * looked for in the host's own list, and is sent again only by the user.
 */
export class Outbox implements ChannelListener<'session:messages'> {
  readonly #host: Pick<HostRuntime, 'request' | 'subscribe' | 'state'>
  readonly #session: number
  readonly #view = new Cell<OutboxView>({
    draft: '',
    pictures: [],
    trouble: null,
    items: [],
    sends: 0
  })
  #draft = ''
  #pictures: readonly Attachment[] = []
  #trouble: string | null = null
  /** The last message that waits for pictures, until it is asked for. */
  #uploading: Promise<void> | null = null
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
    this.#trouble = null
    this.#publish()
  }

  /** How many more pictures the draft takes. */
  get room(): number {
    return MOST_PICTURES - this.#pictures.length
  }

  /** Adds the pictures at `addresses` to the draft, as many as it takes. */
  attach(addresses: readonly string[], make: (address: string) => Attachment): void {
    if (addresses.length === 0) return
    const added = addresses.slice(0, this.room).map(make)
    this.#trouble = added.length < addresses.length ? FULL : null
    this.#pictures = [...this.#pictures, ...added]
    this.#publish()
    for (const picture of added) {
      void picture.ready.then((body) => {
        if (body === null && this.#pictures.includes(picture)) this.#without(picture, UNREADABLE)
      })
    }
  }

  /** Takes a picture out of the draft. */
  detach(key: string): void {
    const picture = this.#pictures.find((each) => each.key === key)
    if (picture) this.#without(picture, null)
  }

  /** Says that the draft takes no more pictures. */
  full(): void {
    this.#say(FULL)
  }

  /** Says that a picture did not come. */
  notAdded(): void {
    this.#say('Could not add a picture.')
  }

  #without(picture: Attachment, trouble: string | null): void {
    this.#pictures = this.#pictures.filter((each) => each !== picture)
    this.#say(trouble)
  }

  #say(trouble: string | null): void {
    this.#trouble = trouble
    this.#publish()
  }

  /** Sends the draft. False when there is nothing in it, or no host to send it to. */
  send(): boolean {
    const text = this.#draft.trim()
    const pictures = this.#pictures
    if ((text === '' && pictures.length === 0) || !this.#isOnline()) return false
    this.#draft = ''
    this.#pictures = []
    this.#trouble = null
    this.#ask(text, pictures)
    return true
  }

  /** Sends one again that was refused or dropped, or that may not have been sent. */
  sendAgain(key: string): void {
    const mine = this.#mine.find((each) => each.key === key)
    const again = this.#view.get().items.find((each) => each.key === key)?.again
    if (!mine || !again || !this.#isOnline()) return
    if (mine.id !== null) this.#done.add(mine.id)
    this.#mine = this.#mine.filter((each) => each !== mine)
    this.#ask(mine.text, mine.pictures)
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
    const going = this.#mine.find((mine) => mine.key === key && mine.fate === 'uploading')
    if (going) {
      going.stop.abort()
      return this.dismiss(key)
    }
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

  #ask(text: string, pictures: readonly Attachment[]): void {
    const mine: Mine = {
      key: `sent ${++this.#sends}`,
      text,
      pictures,
      uploadIds: pictures.map(newUploadId),
      stop: new AbortController(),
      newest: null,
      id: null,
      fate: 'uploading',
      reason: null
    }
    this.#mine.push(mine)
    const before = this.#uploading
    if (pictures.length === 0 && before === null) {
      void this.#enqueue(mine)
      return
    }
    const uploading = this.#upload(mine, before).finally(() => {
      if (this.#uploading === uploading) this.#uploading = null
    })
    this.#uploading = uploading
    this.#publish()
  }

  /** Brings the host the pictures of a message, once `before` has gone, and then the message. */
  async #upload(mine: Mine, before: Promise<void> | null): Promise<void> {
    const { signal } = mine.stop
    await before
    try {
      for (const [index, picture] of mine.pictures.entries()) {
        const body = await picture.ready
        if (signal.aborted) return
        if (body === null) return this.#notBrought(mine, UNREADABLE, picture)
        if (!(await upload(this.#host, this.#session, mine.uploadIds[index] as string, body, signal))) return
      }
      if (!(await isOnline(this.#host, signal))) return
    } catch (error) {
      if (!signal.aborted) this.#notBrought(mine, reasonOf(error) ?? NOT_SENT)
      return
    }
    await this.#enqueue(mine)
  }

  /** Puts a message whose pictures the host does not have back in the box, unless another is being written there. */
  #notBrought(mine: Mine, reason: string, unreadable?: Attachment): void {
    mine.pictures = mine.pictures.filter((each) => each !== unreadable)
    if (this.#draft.trim() === '' && this.#pictures.length === 0) {
      this.#mine = this.#mine.filter((each) => each !== mine)
      this.#draft = mine.text
      this.#pictures = mine.pictures
      this.#trouble = reason
    } else {
      mine.fate = 'failed'
      mine.reason = reason
    }
    this.#publish()
  }

  async #enqueue(mine: Mine): Promise<void> {
    const { text, uploadIds } = mine
    mine.newest = this.#listed && this.#listed.reduce((most, { id }) => Math.max(most, id), 0)
    mine.fate = 'asked'
    this.#publish()
    try {
      const { messageId } = await this.#host.request('session:enqueue', {
        hostSessionId: this.#session,
        text,
        ...(uploadIds.length > 0 ? { pictures: [...uploadIds] } : {})
      })
      mine.id = messageId
      mine.fate = 'taken'
    } catch (error) {
      // The host's list may have told of it already.
      if (mine.id === null) {
        const reason = reasonOf(error)
        if (reason !== null && uploadIds.length > 0) return this.#notBrought(mine, reason)
        mine.fate = reason === null ? 'unknown' : 'failed'
        mine.reason = reason
      }
    }
    this.#publish()
  }

  /** Finds the messages whose answer has not come in the host's list: newer than what it had, and the same. */
  #claim(): void {
    const taken = new Set(this.#mine.map(({ id }) => id))
    for (const mine of this.#mine) {
      const { newest, uploadIds } = mine
      if (mine.id !== null || mine.fate === 'failed' || mine.fate === 'uploading' || newest === null) continue
      const found = this.#listed?.find(
        ({ id, text, pictures = [] }) =>
          id > newest && text === mine.text && !taken.has(id) && pictures.join('\n') === uploadIds.join('\n')
      )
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
        pictures: own?.pictures ?? [],
        pictureCount: message.pictures?.length ?? 0,
        standing: message.state,
        unsure: message.unsure ?? false,
        // The session is still there after a picture was gone or typing was broken off, but not after a text alone.
        again: message.state === 'dropped' && own !== undefined && own.pictures.length > 0,
        behindTyping: message.waitsFor === 'personTyped',
        cancelling: this.#cancelling.has(message.id),
        reason: null,
        at: message.at,
        after: this.#after.get(message.id) ?? null
      })
    }
    for (const { key, text, pictures, id, fate, reason } of this.#mine) {
      if (id !== null && byId.has(id)) continue
      const standing = fate === 'asked' || fate === 'taken' ? 'sending' : fate
      const again = fate === 'unknown' || fate === 'failed'
      const more = { pictures, pictureCount: pictures.length, unsure: false, again }
      items.push({ key, text, ...more, standing, behindTyping: false, cancelling: false, reason, at: null, after: null })
    }
    this.#view.set({
      draft: this.#draft,
      pictures: this.#pictures,
      trouble: this.#trouble,
      items,
      sends: this.#sends
    })
  }
}

const FULL = `A message can have ${MOST_PICTURES} pictures at most.`
const UNREADABLE = 'A picture could not be read.'
const NOT_SENT = 'The pictures could not be sent.'

const newUploadId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`

/** Why the host refused, in its words, or null when it did not. */
function reasonOf(error: unknown): string | null {
  return error instanceof RequestFailed && error.kind === 'refused' ? error.message : null
}

/** What is said under a message that did not get there, and whether it may have. */
export function troubleOf({ standing, unsure, pictureCount, reason }: Outgoing): { says: string; unsure: boolean } {
  if (standing === 'unknown' || unsure) return { says: 'It may not have been sent.', unsure: true }
  if (standing !== 'dropped') return { says: reason ?? 'Not sent.', unsure: false }
  const why = pictureCount > 0 ? 'The session ended, or a picture was gone.' : 'The session ended.'
  return { says: `Not sent. ${why}`, unsure: false }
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
  const isRecorded = ({ text, at, pictureCount }: Outgoing) =>
    rows.some(
      (row) =>
        row.kind === 'text' &&
        row.block.kind === 'user' &&
        row.block.at >= (at ?? 0) &&
        (row.block.pictures?.length ?? 0) === pictureCount &&
        plain(row.block.text) === plain(text)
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
