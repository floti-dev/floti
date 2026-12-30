import type { ClientMessage, ConversationBlock } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type Attachment, type ChannelListener, type ChatHost, MOST_PICTURES, RequestFailed, type Store } from './host'
import type { Row } from './rows'
import { withWords, type DraftPlace } from './spoken'
import { saidDrafts, type SaidDraft, type Shows, type Stretch } from '../speech/improved'
import { Cell } from './store'
import { isOnline, upload } from './upload'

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
  /** It waits for the agent's turn alone, and can be given to the agent during it. */
  readonly canSendNow: boolean
  /** It was given to the agent during a turn, which reads it only after the step it is on. */
  readonly duringTurn: boolean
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
  /** A cancelled message came back to the box, or words were said into it, another object each time, until the box is changed. */
  readonly back: CameBack | null
  /** The words just said were improved: which of the two texts is there and where they differ, until the box is changed or sent. */
  readonly improved: { readonly shows: Shows; readonly marks: readonly Stretch[] } | null
}

/** Text that was put in the box, not typed: a cancelled message, or spoken words. */
export interface CameBack {
  /** Where its text ends in the draft. */
  readonly caret: number
  /** It was said, and not a message that was cancelled. */
  readonly spoken: boolean
}

/** The conversation of the session, as the outbox reads it. */
export interface Told {
  readonly view: Store<{ readonly rows: readonly Row[] }>
  /** Whether a block for which `test` holds has come, drawn or not. */
  has(test: (block: ConversationBlock) => boolean): boolean
}

/** A message sent from here. */
interface Mine {
  readonly key: string
  readonly text: string
  pictures: readonly Attachment[]
  /** What the host knows each of its pictures by. */
  readonly uploadIds: readonly string[]
  /** Whether the host is still the computer it was written to. */
  readonly isThere: () => boolean
  /** Aborted to stop its pictures. */
  readonly stop: AbortController
  /** The newest message the host had when it was sent, or null when that was not known. */
  newest: number | null
  /** The host's id for it, once known. */
  id: number | null
  fate: 'uploading' | 'asked' | 'taken' | 'unknown' | 'failed'
  reason: string | null
}

/** A message the user cancelled, whose answer has not come. */
interface Asked {
  readonly text: string
  readonly pictures: readonly Attachment[]
  /** The connection ended before the answer. */
  lost: boolean
}

/**
 * What the user writes to one session: the draft and its pictures, and each
 * message sent, until the conversation has it. One is asked for once, after its
 * pictures have arrived, and none overtakes another. One whose answer never came is
 * looked for in the host's own list, and is sent again only by the user.
 */
export class Outbox implements ChannelListener<'session:messages'> {
  readonly #host: ChatHost
  readonly #session: number
  readonly #view = new Cell<OutboxView>({
    draft: '',
    pictures: [],
    trouble: null,
    items: [],
    sends: 0,
    back: null,
    improved: null
  })
  #draft = ''
  #pictures: readonly Attachment[] = []
  #trouble: string | null = null
  /** Why what is in the box came back to it, until it is sent or the box is emptied. */
  #returned: string | null = null
  /** A reply that came to the box from a notification, for as long as it is there as it came. */
  #restored: { readonly text: string; readonly above: string; readonly draft: string; readonly used: () => void } | null = null
  #back: CameBack | null = null
  /** The text that came back over one being written, until the box is next changed. */
  #over: { readonly text: string; readonly under: string } | null = null
  /** The words that were just said into the draft, until the box is next changed. */
  #said: { readonly before: string; readonly place: DraftPlace; readonly words: string; readonly at: number } | null = null
  /** The draft with each of the two texts of what was just said, for as long as it is one of them. */
  #improved: { readonly shows: Shows; readonly drafts: Readonly<Record<Shows, SaidDraft>> } | null = null
  /** The last message that waits for pictures, until it is asked for. */
  #uploading: Promise<void> | null = null
  #sends = 0
  #kept = 0
  #mine: Mine[] = []
  /** The host's list, or null until it has given one on this connection. */
  #listed: readonly ClientMessage[] | null = null
  /** Messages shown while they waited, so that what became of them is shown too. */
  readonly #shown = new Set<number>()
  /** What each message that is asked back had when it was, until it is known whether it was taken back. */
  readonly #cancelling = new Map<number, Asked>()
  /** Messages asked to be given now, until that is answered or the connection ends. */
  readonly #sendingNow = new Set<number>()
  /** Messages given to the agent during its turn, until the conversation has them or that turn has ended. */
  readonly #duringTurn = new Set<number>()
  /** Whether the agent is in a turn, as was last known, or null before that. */
  #inTurn: boolean | null = null
  /** Messages there is nothing more to show of. */
  readonly #done = new Set<number>()
  /** For each message that was typed in, the last block shown at the time. */
  readonly #after = new Map<number, string | null>()
  #conversation: Told | null = null

  constructor(host: ChatHost, session: number) {
    this.#host = host
    this.#session = session
    // Also while nobody looks: a turn that ends then is not taken for the next one.
    host.sessions.subscribe(() => this.#followTurn())
    this.#followTurn()
  }

  get view(): Store<OutboxView> {
    return this.#view
  }

  /** Follows the host's list, and what the session's `conversation` has of it. Answers how to stop. */
  follow(conversation: Told): () => void {
    this.#conversation = conversation
    const following = this.#host.subscribe('session:messages', { hostSessionId: this.#session }, this)
    const stop = this.#host.sessions.subscribe(() => this.#keepReturned())
    const stopTelling = conversation.view.subscribe(() => {
      if (this.#duringTurn.size > 0) this.#publish()
    })
    this.#keepReturned()
    return () => {
      following.unsubscribe()
      stop()
      stopTelling()
      this.#listed = null
      this.#conversation = null
    }
  }

  /** Lets go what was given during a turn once that turn has ended, whether or not it was recorded. */
  #followTurn(): void {
    const sessions = this.#host.sessions.get()
    if (!this.#isOnline() || sessions.current !== true) return
    const session = sessions.list.find(({ id }) => id === this.#session)
    const inTurn = session === undefined ? false : isInTurn(session.state)
    if (inTurn === null) return
    this.#inTurn = inTurn
    if (inTurn || this.#duringTurn.size === 0) return
    for (const id of this.#duringTurn) this.#settle(id)
    this.#publish()
  }

  /** A message was given during the turn the agent is in. Where that has ended meanwhile, it is as any other. */
  #given(id: number): void {
    if (this.#inTurn !== false && !this.#done.has(id)) this.#duringTurn.add(id)
  }

  /** There is nothing more to show of a message that was given during a turn. */
  #settle(id: number): void {
    this.#duringTurn.delete(id)
    this.#done.add(id)
  }

  /**
   * Puts a reply that did not get there from a notification in the box, below what is being written there. `used`
   * is called once the user sends it or changes the box: until then it is kept, should the app end.
   */
  restore(text: string, used: () => void): void {
    if (this.#restored?.text === text) return
    // Another one is kept with the one before, which is still in the box.
    const above = this.#restored?.above ?? this.#draft.trim()
    this.#draft = above === '' ? text : `${above}\n\n${text}`
    this.#restored = { text, above, draft: this.#draft, used }
    this.#trouble = 'Your reply was not sent.'
    this.#returned = 'Not sent.'
    this.#publish()
    this.#keepReturned()
  }

  /** The reply from a notification is the user's again. */
  #use(): void {
    const restored = this.#restored
    this.#restored = null
    restored?.used()
  }

  write(draft: string): void {
    const text = this.#withSaid(this.#withOver(draft))
    if (this.#restored && text !== this.#restored.draft) this.#use()
    this.#draft = text
    this.#trouble = null
    this.#back = null
    if (this.#isEmpty()) this.#returned = null
    this.#publish()
  }

  /**
   * Puts spoken words in the draft where the cursor is, or at its end. They wait there as typed ones do, and are
   * shown as a message that was not sent once the session has ended. Where they were improved, `original` is the text
   * before that, which `swap` puts in their place.
   */
  say(words: string, at: DraftPlace = { start: this.#draft.length, end: this.#draft.length }, original: string | null = null): void {
    const before = this.#draft
    const { draft, caret } = withWords(before, at, words)
    if (draft === before) return
    this.write(draft)
    this.#said = { before, place: at, words, at: Date.now() }
    this.#back = { caret, spoken: true }
    const drafts = original === null ? null : saidDrafts(before, at, original, words)
    this.#improved = drafts && { shows: 'improved', drafts }
    if (this.#hasEnded()) this.#returned = 'Not sent.'
    this.#publish()
    this.#keepReturned()
  }

  /** Puts the other of the two texts of what was just said in place of the one that is there. */
  swap(): void {
    if (this.#improved === null) return
    const { shows, drafts } = this.#improved
    const other = shows === 'improved' ? 'original' : 'improved'
    const { draft, caret } = drafts[other]
    this.#said = null
    this.write(draft)
    this.#improved = { shows: other, drafts }
    this.#back = { caret, spoken: true }
    this.#publish()
  }

  /**
   * `draft` with the words just said, where what was typed as they came was typed in the text before them: a phone
   * tells of a key only after, as `#withOver` says.
   */
  #withSaid(draft: string): string {
    const said = this.#said
    this.#said = null
    if (!said || Date.now() - said.at > TOLD_WITHIN) return draft
    const { before, place, words } = said
    const [head, tail] = [before.slice(0, place.end), before.slice(place.end)]
    const typed = draft.slice(head.length, draft.length - tail.length)
    if (typed.trim() === '' || draft.length <= before.length || !draft.startsWith(head) || !draft.endsWith(tail)) return draft
    // It has them already, whole or as the user changed them since.
    if (startsAs(typed.trimStart(), words.trim())) return draft
    const { draft: whole, caret } = withWords(before, place, words)
    return `${whole.slice(0, caret)}${typed}${whole.slice(caret)}`
  }

  /**
   * `draft` with the text that came back over it. A phone's keyboard may have gone on with what was in the box
   * before it had the new text, and tells of it only after.
   */
  #withOver(draft: string): string {
    const over = this.#over
    this.#over = null
    if (!over || draft.startsWith(over.text) || draft === over.under || !draft.startsWith(over.under)) return draft
    return `${over.text}\n\n${draft}`
  }

  /** How many more pictures the draft takes. */
  get room(): number {
    return MOST_PICTURES - this.#pictures.length
  }

  /** Adds the pictures at `addresses` to the draft, as many as it takes. */
  attach(addresses: readonly string[], make: (address: string) => Attachment): void {
    if (addresses.length === 0) return
    const made = addresses.map(make)
    const added = made.slice(0, this.room)
    for (const picture of made.slice(added.length)) picture.drop()
    this.#trouble = added.length < addresses.length ? FULL : null
    this.#pictures = [...this.#pictures, ...added]
    this.#publish()
    this.#watch(added)
  }

  /** Takes those of `pictures` that cannot be read out of the draft, once that is known. */
  #watch(pictures: readonly Attachment[]): void {
    for (const picture of pictures) {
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
    picture.drop()
    this.#pictures = this.#pictures.filter((each) => each !== picture)
    if (this.#isEmpty()) this.#returned = null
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
    this.#clear()
    this.#use()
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
    for (const picture of this.#mine.find((each) => each.key === key)?.pictures ?? []) picture.drop()
    this.#mine = this.#mine.filter((each) => each.key !== key)
    this.#publish()
  }

  /** Takes back one that waits, and puts it in the box. It stays when it was typed in first. */
  cancel(key: string): void {
    const going = this.#mine.find((mine) => mine.key === key && mine.fate === 'uploading')
    if (going) {
      going.stop.abort()
      this.#mine = this.#mine.filter((mine) => mine !== going)
      this.#bringBack(going)
      return this.#publish()
    }
    const id = this.#idOf(key)
    const item = this.#view.get().items.find((each) => each.key === key)
    if (id === null || !item || this.#cancelling.get(id)?.lost === false) return
    const asked: Asked = { text: item.text, pictures: item.pictures, lost: false }
    this.#cancelling.set(id, asked)
    this.#publish()
    this.#host
      .request('session:cancelQueued', { hostSessionId: this.#session, messageId: id })
      .then(
        ({ cancelled }) => this.#answered(id, cancelled),
        (error: unknown) => {
          if (error instanceof RequestFailed && error.kind === 'refused') return this.#answered(id, false)
          // It still waits, for all that is known, and can be cancelled again. The host's list tells.
          asked.lost = true
        }
      )
      .finally(() => this.#publish())
  }

  /** Gives the agent one that waits for its turn during that turn. It goes on waiting where the host could not. */
  sendNow(key: string): void {
    const id = this.#idOf(key)
    const item = this.#view.get().items.find((each) => each.key === key)
    if (id === null || !item?.canSendNow) return
    this.#sendingNow.add(id)
    this.#publish()
    this.#host
      .request('session:sendNow', { hostSessionId: this.#session, messageId: id })
      .then(
        ({ sent }) => {
          if (sent) this.#given(id)
        },
        // It still waits, for all that is known, and the host's list tells where it stands.
        () => {}
      )
      .finally(() => {
        this.#sendingNow.delete(id)
        this.#publish()
      })
  }

  /** It is known whether a message that was asked back was taken back. */
  #answered(id: number, cancelled: boolean): void {
    const asked = this.#cancelling.get(id)
    this.#cancelling.delete(id)
    // One that was let go, or sent again, has its pictures elsewhere.
    if (!asked || this.#done.has(id)) return
    if (cancelled) {
      this.#done.add(id)
      this.#mine = this.#mine.filter((mine) => mine.id !== id)
      this.#bringBack(asked)
    } else if (!this.#mine.some((mine) => mine.id === id)) {
      for (const picture of asked.pictures) picture.drop()
    }
  }

  /** Looks in the host's list for what became of those whose answer was lost. */
  #findLost(): void {
    if (this.#listed === null) return
    for (const [id, { lost }] of this.#cancelling) {
      const state = lost && this.#listed.find((message) => message.id === id)?.state
      if (state !== false && state !== 'queued') this.#answered(id, state === 'cancelled')
    }
  }

  /**
   * Puts what did not reach this session, and what is in its box, in the box
   * of `next`, which goes on with its conversation. What may have been sent
   * stays here.
   */
  moveTo(next: Outbox): void {
    const unsent = this.#view.get().items.filter(({ standing, unsure }) => standing === 'failed' || (standing === 'dropped' && !unsure))
    const texts = [...unsent.map(({ text }) => text), this.#draft.trim()]
    const pictures = [...unsent.flatMap(({ pictures }) => pictures), ...this.#pictures]
    for (const { key } of unsent) {
      const id = this.#idOf(key)
      if (id !== null) this.#done.add(id)
    }
    const keys = new Set(unsent.map(({ key }) => key))
    this.#mine = this.#mine.filter(({ key }) => !keys.has(key))
    this.#clear()
    this.#use()
    this.#publish()
    next.#receive(texts, pictures)
  }

  #receive(texts: readonly string[], pictures: readonly Attachment[]): void {
    this.#putOver(texts.filter((text) => text !== '').join('\n\n'), pictures)
    this.#publish()
  }

  /** Puts a cancelled message in the box, over what is being written there. */
  #bringBack({ text, pictures }: Pick<Mine, 'text' | 'pictures'>): void {
    const above = text.trim()
    if (above === '' && pictures.length === 0) return
    const before = this.#over
    const under = this.#draft
    this.#putOver(above, pictures)
    if (above !== '' && under.trim() !== '') {
      this.#over = before ? { text: `${above}\n\n${before.text}`, under: before.under } : { text: above, under }
    }
    this.#back = { caret: above === '' ? this.#draft.length : above.length, spoken: false }
  }

  /** Puts `text` and `pictures` over what is in the box, which is kept: pictures there is no room for are let go. */
  #putOver(text: string, pictures: readonly Attachment[]): void {
    const over = (under: string) => [text, under].filter((each) => each.trim() !== '').join('\n\n')
    if (text !== '') this.#draft = over(this.#draft)
    if (this.#restored) this.#restored = { ...this.#restored, above: over(this.#restored.above), draft: this.#draft }
    const added = pictures.slice(0, this.room)
    for (const picture of pictures.slice(added.length)) picture.drop()
    if (added.length < pictures.length) this.#trouble = FULL
    this.#pictures = [...added, ...this.#pictures]
    this.#watch(added)
  }

  #clear(): void {
    this.#draft = ''
    this.#pictures = []
    this.#trouble = null
    this.#returned = null
    this.#back = null
    this.#over = null
    this.#said = null
  }

  snapshot(list: readonly ClientMessage[]): void {
    this.#listed = list
    this.#claim()
    // One that still waits on another connection was never taken back, and another client may do so from now on.
    for (const { id, state } of list) if (state === 'queued' && this.#cancelling.get(id)?.lost) this.#cancelling.delete(id)
    // The conversation comes afresh as well, with what was typed in meanwhile, but for what the agent has yet to read.
    for (const { id, state } of list) if (state === 'sent' && !this.#duringTurn.has(id)) this.#done.add(id)
    this.#publish()
  }

  event(list: readonly ClientMessage[]): void {
    this.#listed = list
    this.#publish()
  }

  #isOnline(): boolean {
    return this.#host.state.get().state === 'online'
  }

  #isEmpty(): boolean {
    return this.#draft.trim() === '' && this.#pictures.length === 0
  }

  /** The session runs no more, as far as its host has said. */
  #hasEnded(): boolean {
    const sessions = this.#host.sessions.get()
    return this.#isOnline() && sessions.current === true && !sessions.list.some(({ id }) => id === this.#session)
  }

  /** Shows what came back to the box as a message that was not sent once the session has ended, as its box goes then. */
  #keepReturned(): void {
    const reason = this.#returned
    if (reason === null || !this.#hasEnded()) return
    this.#use()
    this.#mine.push({ ...this.#made(`kept ${++this.#kept}`, this.#draft.trim(), this.#pictures), fate: 'failed', reason })
    this.#clear()
    this.#publish()
  }

  #idOf(key: string): number | null {
    const mine = this.#mine.find((each) => each.key === key)
    if (mine) return mine.id
    return this.#listed?.find(({ id }) => keyOf(id) === key)?.id ?? null
  }

  #made(key: string, text: string, pictures: readonly Attachment[]): Mine {
    return {
      key,
      text,
      pictures,
      uploadIds: pictures.map(newUploadId),
      isThere: this.#host.here(),
      stop: new AbortController(),
      newest: null,
      id: null,
      fate: 'uploading',
      reason: null
    }
  }

  /** The host, for as long as it is the computer `mine` was written to. */
  #hostOf({ isThere }: Mine): Pick<ChatHost, 'request' | 'state'> {
    const host = this.#host
    return {
      state: host.state,
      request: (channel, payload) =>
        isThere() ? host.request(channel, payload) : Promise.reject(new Moved())
    }
  }

  #ask(text: string, pictures: readonly Attachment[]): void {
    const mine = this.#made(`sent ${++this.#sends}`, text, pictures)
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
        const body = await unlessStopped(picture.ready, signal)
        if (signal.aborted) return
        if (body === null) {
          const read = await unlessStopped(Promise.all(mine.pictures.map(({ ready }) => ready)), signal)
          if (signal.aborted) return
          const unreadable = mine.pictures.filter((_, each) => read?.[each] === null)
          return this.#notBrought(mine, UNREADABLE, unreadable)
        }
        if (!(await upload(this.#hostOf(mine), this.#session, mine.uploadIds[index] as string, body, signal))) return
      }
      if (!(await isOnline(this.#host, signal))) return
    } catch (error) {
      if (!signal.aborted) this.#notBrought(mine, reasonOf(error) ?? NOT_SENT)
      return
    }
    await this.#enqueue(mine)
  }

  /** Puts a message with pictures that was not sent back in the box, unless another is being written there or the box is gone. */
  #notBrought(mine: Mine, reason: string, unreadable: readonly Attachment[] = []): void {
    for (const picture of unreadable) picture.drop()
    mine.pictures = mine.pictures.filter((each) => !unreadable.includes(each))
    if (this.#isEmpty() && !this.#hasEnded()) {
      this.#mine = this.#mine.filter((each) => each !== mine)
      this.#draft = mine.text
      this.#pictures = mine.pictures
      this.#trouble = reason
      this.#returned = this.#isEmpty() ? null : reason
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
      const { messageId } = await this.#hostOf(mine).request('session:enqueue', {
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

  /**
   * Finds the messages whose answer has not come in the host's list: the same,
   * and newer than what it had. One with pictures is known by them alone, as no
   * other has their ids.
   */
  #claim(): void {
    const taken = new Set(this.#mine.map(({ id }) => id))
    for (const mine of this.#mine) {
      const { newest, uploadIds } = mine
      if (mine.id !== null || mine.fate === 'failed' || mine.fate === 'uploading') continue
      if (uploadIds.length === 0 && newest === null) continue
      const found = this.#listed?.find(
        ({ id, text, pictures = [] }) =>
          (uploadIds.length > 0 || id > (newest ?? 0)) && text === mine.text && !taken.has(id) && pictures.join('\n') === uploadIds.join('\n')
      )
      if (!found) continue
      mine.id = found.id
      mine.fate = 'taken'
      taken.add(found.id)
    }
  }

  #publish(): void {
    const improved = this.#improved
    // However the draft was changed.
    if (improved?.drafts[improved.shows].draft !== this.#draft) this.#improved = null
    this.#claim()
    this.#findLost()
    const listed = this.#listed ?? []
    const newest = listed.at(-1)?.id ?? 0
    const byId = new Map(listed.map((message) => [message.id, message]))
    // The host lists only the latest of those that wait no more.
    this.#mine = this.#mine.filter(({ id, pictures }) => {
      if (id === null || !(this.#done.has(id) || byId.get(id)?.state === 'cancelled' || (id < newest && !byId.has(id)))) return true
      // Those of one that is asked back may yet go in the box.
      if (this.#done.has(id) || !this.#cancelling.has(id)) for (const picture of pictures) picture.drop()
      return false
    })
    const mine = new Map(this.#mine.map((each) => [each.id, each]))
    const items: Outgoing[] = []
    for (const [index, message] of listed.entries()) {
      const own = mine.get(message.id)
      if (message.state === 'queued' || own) this.#shown.add(message.id)
      // Until then it may be dropped, and sent again from here.
      if (message.state === 'sent') for (const picture of own?.pictures ?? []) picture.drop()
      if (message.state === 'cancelled' || this.#done.has(message.id) || !this.#shown.has(message.id)) continue
      if (message.state === 'sent' && !this.#after.has(message.id)) {
        this.#after.set(message.id, lastOf(this.#conversation?.view.get().rows ?? []))
        // Any client may have had it given before those ahead of it.
        if (listed.slice(0, index).some(({ state }) => state === 'queued')) this.#given(message.id)
      }
      if (this.#duringTurn.has(message.id) && this.#conversation?.has((block) => isSaid(block, message.text, message.at, message.pictures?.length ?? 0))) {
        this.#settle(message.id)
        continue
      }
      const cancelling = this.#cancelling.get(message.id)?.lost === false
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
        canSendNow: message.state === 'queued' && message.canSendNow === true && !cancelling && !this.#sendingNow.has(message.id),
        duringTurn: this.#duringTurn.has(message.id),
        cancelling,
        reason: null,
        at: message.at,
        after: this.#after.get(message.id) ?? null
      })
    }
    for (const { key, text, pictures, id, fate, reason } of this.#mine) {
      if (id !== null && byId.has(id)) continue
      const standing = fate === 'asked' || fate === 'taken' ? 'sending' : fate
      const again = (fate === 'unknown' || fate === 'failed') && (text !== '' || pictures.length > 0)
      const more = { pictures, pictureCount: pictures.length, unsure: false, again }
      items.push({ key, text, ...more, standing, behindTyping: false, canSendNow: false, duringTurn: false, cancelling: false, reason, at: null, after: null })
    }
    this.#view.set({
      draft: this.#draft,
      pictures: this.#pictures,
      trouble: this.#trouble,
      items,
      sends: this.#sends,
      back: this.#back,
      improved: this.#improved && { shows: this.#improved.shows, marks: this.#improved.drafts[this.#improved.shows].marks }
    })
  }
}

/** Whether `typed` begins as `words` do. One letter in common may be the first of something else. */
function startsAs(typed: string, words: string): boolean {
  const enough = Math.min(2, Math.max(1, words.length - 1))
  return typed.slice(0, enough) === words.slice(0, enough)
}

const FULL = `A message can have ${MOST_PICTURES} pictures at most.`
/** How late a phone may tell of a key that was pressed in the text before, in ms. */
const TOLD_WITHIN = 300
const UNREADABLE = 'A picture could not be read.'
const NOT_SENT = 'The pictures could not be sent.'

const newUploadId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`

/** What `value` resolves to, or null as soon as `signal` says to stop. */
function unlessStopped<T>(value: Promise<T>, signal: AbortSignal): Promise<T | null> {
  if (signal.aborted) return Promise.resolve(null)
  return new Promise((resolve, reject) => {
    const stopped = () => resolve(null)
    signal.addEventListener('abort', stopped)
    void value.then(resolve, reject).finally(() => signal.removeEventListener('abort', stopped))
  })
}

/** The host's entry is for another computer than the message was written to. */
class Moved extends Error {}

/** Why it was not sent, in the host's words where it refused, or null when that is not known. */
function reasonOf(error: unknown): string | null {
  if (error instanceof Moved) return 'Not sent: this computer’s address was changed.'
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
    case 'started':
      return row.tools.at(-1)?.id ?? null
    case 'edit':
      return row.tool.id
    case 'todos':
      return row.calls.at(-1)?.id ?? null
    case 'artifact':
      return row.tool.id
    default:
      return null
  }
}

/**
 * Those of `items` to show under `rows`. One that was typed in goes once the
 * conversation has it, or has gone on, or the next one was typed in: not every
 * text is recorded as it was sent, such as a command's. One given during a turn
 * stays until the outbox lets it go, as the agent goes on with its step before
 * it reads it.
 */
export function pending(items: readonly Outgoing[], rows: readonly Row[]): readonly Outgoing[] {
  const last = lastOf(rows)
  const isRecorded = ({ text, at, pictureCount }: Outgoing) => rows.some((row) => row.kind === 'text' && isSaid(row.block, text, at ?? 0, pictureCount))
  const newest = items.findLast(({ standing, duringTurn }) => standing === 'sent' && !duringTurn)
  const isWaitedFor = (item: Outgoing) => item.duringTurn || (item === newest && item.after === last)
  return items.filter((item) => item.standing !== 'sent' || (isWaitedFor(item) && !isRecorded(item)))
}

/** Whether `block` is a message of the user's, as it was sent at `at` or later. */
const isSaid = (block: ConversationBlock, text: string, at: number, pictureCount: number) =>
  block.kind === 'user' && block.at >= at && (block.pictures?.length ?? 0) === pictureCount && plain(block.text) === plain(text)

/** Whether an agent whose session's state is `state` is in a turn, or null where that is not known. */
function isInTurn(state: string | undefined): boolean | null {
  if (state === 'working' || state === 'waiting') return true
  return state === 'idle' || state === 'pending' || state === 'error' ? false : null
}

const plain = (text: string) => text.replaceAll(/\r\n?/g, '\n').trim()
