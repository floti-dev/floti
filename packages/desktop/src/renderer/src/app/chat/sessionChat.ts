import {
  Answering,
  Cell,
  commandIn,
  Conversation,
  Outbox,
  PAGE_MOST,
  Stop,
  thumbMost,
  type Attachment,
  type ChatHost,
  type Clock,
  type Command,
  type Loader,
  type PictureOf
} from '@floti/core/chat'
import type { SessionActivity } from '@floti/core/types'
import { ChatPlace, type ChatPictures, type DrawnPicture } from '@floti/ui'
import type { ChatsAdapter } from '../host/chats'
import { attaching, loaderOf, windowCanvas, type Canvas, type PictureName } from './pictures'

export type ChatsOf = Pick<ChatsAdapter, 'follow' | 'state' | 'ask'>

/** What a session does, in the words `ChatHost` has for it. */
const STATES: Record<SessionActivity, string> = { busy: 'working', waiting: 'waiting', idle: 'idle', shell: 'pending', error: 'error' }

type Running = ChatHost['sessions'] extends { get(): infer T } ? T : never

export const windowClock: Clock = {
  now: () => Date.now(),
  after(ms, ring) {
    const timer = setTimeout(ring, ms)
    return () => clearTimeout(timer)
  }
}

/**
 * Everything of one session's chat that outlives its drawing: the
 * conversation, what is written and on its way, and where the user is in it.
 * It follows the session from the first look until it is closed, so going to
 * the terminal and back finds it as it was left.
 */
export class SessionChat {
  readonly host: ChatsOf
  readonly session: number
  readonly conversation: Conversation
  readonly outbox: Outbox
  readonly answering: Answering
  readonly stop: Stop
  readonly place = new ChatPlace()
  readonly pictures: ChatPictures
  readonly #running = new Cell<Running>({ list: [] })
  #state: string | undefined
  readonly #attach: (file: File) => Attachment
  readonly #ends: (() => void)[]
  #lookers = 0

  constructor(host: ChatsOf, session: number, clock: Clock = windowClock, canvas: Canvas = windowCanvas) {
    this.host = host
    this.session = session
    this.conversation = new Conversation({
      clock,
      before: (before) => host.ask('conversation:before', { hostSessionId: session, before, limit: 200 })
    })
    this.conversation.setMotion(false)
    this.outbox = new Outbox(
      {
        state: host.state,
        sessions: this.#running,
        request: (channel, payload) => host.ask(channel, payload),
        subscribe: (channel, { hostSessionId }, listener) => host.follow(channel, hostSessionId, listener),
        // A window's host is one computer for as long as the window knows it.
        here: () => () => true
      },
      session
    )
    this.answering = new Answering(
      (promptId, answer) => host.ask('session:answerPrompt', { hostSessionId: session, promptId, answer }),
      (prompt, answer) => this.conversation.answered(prompt, answer),
      clock
    )
    this.stop = new Stop(() => host.ask('session:interrupt', { hostSessionId: session }), clock)
    this.pictures = picturesFrom(
      loaderOf(canvas, {
        ask: ({ blockId, index }, offset) => host.ask('conversation:picture', { hostSessionId: session, blockId, index, offset }),
        state: host.state
      })
    )
    this.#attach = attaching(canvas, clock)
    const following = host.follow('session:conversation', session, this.conversation)
    this.#ends = [() => following.unsubscribe(), this.outbox.follow(this.conversation)]
  }

  /** Whether the session runs, as its host now says, or as it last did while it is away. */
  tell(running: boolean, current: boolean): void {
    this.#running.set({ list: running ? [{ id: this.session, state: this.#state }] : [], current })
  }

  /** What the session's agent does, or null where that is not known. */
  does(activity: SessionActivity | null): void {
    const state = activity === null ? undefined : STATES[activity]
    if (state === this.#state) return
    this.#state = state
    const { list, ...rest } = this.#running.get()
    this.#running.set({ list: list.map(({ id }) => ({ id, state })), ...rest })
  }

  /** The chat is on show: what comes is shown as it is typed, unless `still`. Answers how to stop. */
  look(still: boolean): () => void {
    this.#lookers++
    this.conversation.setMotion(!still)
    return () => {
      if (--this.#lookers > 0) return
      this.conversation.setMotion(false)
      this.conversation.showAll()
    }
  }

  /** Adds the pictures among `files` to the message. */
  addPictures(files: readonly File[]): void {
    const pictures = files.filter(({ type }) => type.startsWith('image/'))
    if (pictures.length === 0) return files.length > 0 ? this.outbox.notAdded() : undefined
    const byName = new Map(pictures.map((file, index) => [String(index), file]))
    this.outbox.attach([...byName.keys()], (name) => this.#attach(byName.get(name) as File))
  }

  /** Puts a file's path in the message, after what is written. */
  addPath(path: string): void {
    const { draft } = this.outbox.view.get()
    const before = draft === '' || /\s$/.test(draft) ? draft : `${draft} `
    this.outbox.write(`${before}${/\s/.test(path) ? `"${path}"` : path} `)
  }

  /** Sends what is written. Answers whether the session's own screen is what shows its result. */
  send(commands: readonly Command[]): boolean {
    const { draft, pictures } = this.outbox.view.get()
    // With pictures it is a message that names them first.
    const opens = pictures.length === 0 && commandIn(commands, draft)?.opensScreen === true
    return this.outbox.send() && opens
  }

  close(): void {
    for (const end of this.#ends.splice(0)) end()
    this.conversation.showAll()
  }
}

/** What each picture is decoded for: its thumbnail at the window's finest, or a page of its own. */
function picturesFrom(loader: Loader<DrawnPicture, PictureName>): ChatPictures {
  const most = (picture: PictureOf, whole: boolean) => (whole ? PAGE_MOST : thumbMost(picture, 2))
  const nameOf = ({ blockId, index }: PictureOf): PictureName => ({ blockId, index })
  return {
    shown: (picture, whole) => loader.shown(nameOf(picture), most(picture, whole)),
    want: (picture, whole) => loader.want(nameOf(picture), most(picture, whole))
  }
}

/** The chats of the window's sessions, each made at the first look. */
export class SessionChats {
  readonly #hosts: (host: string) => ChatsOf
  readonly #chats = new Map<string, SessionChat>()

  constructor(hosts: (host: string) => ChatsOf) {
    this.#hosts = hosts
  }

  of(host: string, session: number): SessionChat {
    const key = keyOf(host, session)
    let chat = this.#chats.get(key)
    if (chat === undefined) this.#chats.set(key, (chat = new SessionChat(this.#hosts(host), session)))
    return chat
  }

  /** What each session of `host` does. Also for a chat that is not on show, whose agent goes on. */
  does(host: string, activities: ReadonlyMap<number, { readonly activity: SessionActivity | null }>): void {
    for (const [key, chat] of this.#chats) if (key === keyOf(host, chat.session)) chat.does(activities.get(chat.session)?.activity ?? null)
  }

  /** Lets a session's chat go, with what was written in it. */
  close(host: string, session: number): void {
    const key = keyOf(host, session)
    this.#chats.get(key)?.close()
    this.#chats.delete(key)
  }

  /** `from` goes on as `to`, which gets what was written and not sent. */
  resumed(host: string, from: number, to: number): void {
    const before = this.#chats.get(keyOf(host, from))
    if (before === undefined || from === to) return
    before.outbox.moveTo(this.of(host, to).outbox)
    this.close(host, from)
  }
}

const keyOf = (host: string, session: number): string => `${host}/${String(session)}`
