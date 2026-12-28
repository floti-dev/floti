import type {
  ConversationBlock,
  ConversationEvent,
  ConversationPage,
  ConversationSnapshot,
  EarlierWork,
  ModelUse,
  PromptAnswer,
  SessionPrompt
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { ChannelListener, Clock, Store } from './host'
import { parse, unitsOf } from './markdown'
import { Reveal, type Revealing } from './reveal'
import { type Answered, answerKey, isInRun, type Row, rowsOf } from './rows'
import { Cell } from './store'
import { sameUse } from './using'
import { type ConversationWork, hasChanged, NO_WORK, sameWork, workOf } from './work'

/** How many more blocks are drawn at a time. */
export const DRAWN = 40
/** How many earlier blocks the phone asks for at a time: a few screens, as its connection may be slow. */
export const PAGE = 60

export interface ConversationView {
  /**
   * `none`: nothing is recorded yet. `unknown`: it could not be read. The two
   * are never shown as the same. `loading`: the host has not said.
   */
  readonly phase: 'loading' | 'ready' | 'none' | 'unknown'
  /** What is drawn, oldest first. */
  readonly rows: readonly Row[]
  /** Whether there is more before the first row, here or on the host. */
  readonly earlier: 'none' | 'more' | 'loading' | 'failed'
}

export interface ConversationPorts {
  readonly clock: Clock
  /** Asks the host for the blocks before the one it names. */
  readonly before: (id: string) => Promise<ConversationPage>
}

/** A page asked for: the blocks that changed since, which it may be older than. */
interface Asking {
  readonly changed: Map<string, ConversationBlock>
}

/**
 * One session's conversation as the phone shows it: what the host said of it,
 * how far back it is drawn, and what is still to be shown as typed.
 */
export class Conversation implements ChannelListener<'session:conversation'> {
  readonly #ports: ConversationPorts
  readonly #view = new Cell<ConversationView>({ phase: 'loading', rows: [], earlier: 'none' })
  readonly #work = new Cell<ConversationWork>(NO_WORK)
  readonly #using = new Cell<ModelUse | null>(null)
  readonly #reveal: Reveal
  #motion = true
  #phase: ConversationView['phase'] = 'loading'
  #conversationId: string | null = null
  #blocks: ConversationBlock[] = []
  /** The first block drawn. */
  #from = 0
  /** Whether the host has blocks before the first one here. */
  #hasEarlier = false
  #failed = false
  #asking: Asking | null = null
  /** Stands for the page being read again, so that a late one is left. */
  #readingAgain: object | null = null
  /** Rows that came in while the chat was open and have not been drawn. */
  readonly #entering = new Set<string>()
  /** The prompts answered from here, oldest first: kept for as long as this is. */
  #answers: readonly Answered[] = []
  /** What the host says came before its last snapshot, or null where it does not say. */
  #before: EarlierWork | null = null
  /** The first block of that snapshot: those from it on are counted here. */
  #countedFrom: string | null = null
  /** Whether the snapshot was the whole conversation. */
  #wasWhole = false
  /** The calls from before it that were done since. */
  readonly #late = new Map<string, ConversationBlock>()

  constructor(ports: ConversationPorts) {
    this.#ports = ports
    this.#reveal = new Reveal(ports.clock, () => this.#draw())
  }

  get view(): Store<ConversationView> {
    return this.#view
  }

  /** The files its calls changed and its to-do list, over all of it and not only what is here. */
  get work(): Store<ConversationWork> {
    return this.#work
  }

  /** The model that answers and how full its context is, or null where nothing says. */
  get using(): Store<ModelUse | null> {
    return this.#using
  }

  /** The agent's own id for it, or null while there is none or it is not known. It changes only with the view. */
  get id(): string | null {
    return this.#conversationId
  }

  /** The block being shown as typed, or null. */
  get revealing(): Store<Revealing | null> {
    return this.#reveal.now
  }

  /** Whether what arrives is shown as typed, or at once. */
  setMotion(on: boolean): void {
    this.#motion = on
    if (!on) this.showAll()
  }

  /** Shows everything that arrived. */
  showAll(): void {
    this.#reveal.finish()
  }

  /** Whether the row came in just now. True once: it moves in when it is first drawn. */
  enters(key: string): boolean {
    return this.#entering.delete(key)
  }

  snapshot(state: ConversationSnapshot): void {
    this.#take(state)
    this.#draw()
  }

  event(event: ConversationEvent): void {
    switch (event.event) {
      case 'append':
        if (event.using !== undefined) this.#use(event.using)
        // One that brings no block says only what changed beside them.
        if (event.blocks.length > 0) this.#append(event.blocks)
        return
      case 'update':
        this.#update(event.block)
        break
      case 'reset': {
        // The first thing said in a session that had said nothing comes as a reset.
        const { state, blocks, hasEarlier } = event.snapshot
        const begins = blocks.filter(({ kind }) => kind === 'user').length <= 1 && !hasEarlier
        if (this.#phase === 'none' && state === 'ready' && begins) {
          this.#take({ ...event.snapshot, blocks: [] })
          this.#append(blocks)
          return
        }
        this.#take(event.snapshot)
      }
    }
    this.#draw()
  }

  /** The user answered a prompt, which shows after all there is by now. */
  answered(prompt: SessionPrompt, answer: PromptAnswer): void {
    this.#answers = [...this.#answers, { prompt, answer, after: this.#blocks.at(-1)?.id ?? null }]
    if (this.#motion) this.#entering.add(answerKey(prompt.id))
    this.#draw()
  }

  refused(): void {
    // What was read stays: a session that ended has nothing more to follow.
    if (this.#phase === 'loading') this.#phase = 'unknown'
    this.#draw()
  }

  /** Whether a block for which `test` holds has come and is not held back to be shown as typed, whether or not it is drawn. */
  has(test: (block: ConversationBlock) => boolean): boolean {
    return this.#blocks.slice(0, this.#blocks.length - this.#reveal.waiting).some(test)
  }

  /** Draws further back: what is here first, then what the host has. */
  showEarlier(): void {
    if (this.#from > 0) {
      this.#from = this.#startOf(this.#from - DRAWN)
      this.#draw()
      return
    }
    const first = this.#blocks[0]
    if (!first || !this.#hasEarlier || this.#asking) return
    const asking: Asking = { changed: new Map() }
    this.#asking = asking
    this.#failed = false
    this.#draw()
    this.#ports.before(first.id).then(
      (page) => this.#prepend(asking, page),
      () => {
        if (this.#asking !== asking) return
        this.#asking = null
        this.#failed = true
        this.#draw()
      }
    )
  }

  /** Draws only the end again, as when it opened. */
  showLatest(): void {
    this.#from = this.#startOf(this.#blocks.length - DRAWN)
    this.#draw()
  }

  #prepend(asking: Asking, page: ConversationPage): void {
    if (this.#asking !== asking) return
    this.#asking = null
    const held = new Set(this.#blocks.map(({ id }) => id))
    const earlier = page.blocks.filter(({ id }) => !held.has(id)).map((block) => asking.changed.get(block.id) ?? block)
    this.#blocks = [...earlier, ...this.#blocks]
    this.#count()
    // A page with nothing new would be asked for again and again.
    this.#hasEarlier = page.hasEarlier && earlier.length > 0
    // Unless it was wanted and is no longer, as after `showLatest`.
    this.#from = this.#from > 0 ? this.#from + earlier.length : this.#startOf(earlier.length - DRAWN)
    this.#draw()
  }

  /** The whole state, shown at once, with what was read from before it kept. */
  #take({ state, conversationId, blocks, hasEarlier, before, using }: ConversationSnapshot): void {
    const first = blocks[0]
    const joins =
      first && conversationId === this.#conversationId ? this.#blocks.findIndex(({ id }) => id === first.id) : -1
    this.#readingAgain = null
    if (first && joins >= 0) {
      this.#blocks = [...this.#blocks.slice(0, joins), ...blocks]
      if (joins === 0) this.#hasEarlier = hasEarlier
      this.#from = Math.min(this.#from, this.#startOf(this.#blocks.length - DRAWN))
      this.#readAgain(first.id)
    } else {
      this.#blocks = [...blocks]
      this.#hasEarlier = hasEarlier
      this.#from = this.#startOf(blocks.length - DRAWN)
      this.#asking = null
    }
    if (this.#conversationId !== null && this.#conversationId !== conversationId) this.#answers = []
    this.#phase = state
    this.#conversationId = conversationId
    this.#failed = false
    this.#entering.clear()
    this.#before = before ?? null
    this.#use(using ?? null)
    this.#countedFrom = first?.id ?? null
    this.#wasWhole = !hasEarlier
    this.#late.clear()
    this.#count()
    this.#reveal.finish()
  }

  #use(using: ModelUse | null): void {
    if (!sameUse(this.#using.get(), using)) this.#using.set(using)
  }

  /** The host counted what is before its snapshot, whatever pages of it are here. */
  #count(): void {
    const before = this.#before
    const from = before === null ? 0 : this.#blocks.findIndex(({ id }) => id === this.#countedFrom)
    const counted = [...this.#late.values(), ...this.#blocks.slice(Math.max(0, from))]
    const next = workOf(counted, before ?? { edits: [], todos: [] }, before !== null || this.#wasWhole)
    this.#work.set(sameWork(this.#work.get(), next))
  }

  #append(blocks: readonly ConversationBlock[]): void {
    this.#blocks = [...this.#blocks, ...blocks]
    this.#count()
    if (!this.#motion) {
      this.#draw()
      return
    }
    for (const { id } of blocks) this.#entering.add(id)
    this.#reveal.add(
      blocks.map((block) => ({ id: block.id, units: block.kind === 'assistant' ? unitsOf(parse(block.text)) : 0 }))
    )
    this.#draw()
  }

  /**
   * A tool that ran before `id` may have ended while the host was away, and
   * nothing would say so: the pages with one still running are read again.
   */
  #readAgain(id: string): void {
    const end = this.#blocks.findIndex((block) => block.id === id)
    if (!this.#blocks.slice(0, Math.max(0, end)).some(isRunning)) return
    const reading = {}
    this.#readingAgain = reading
    this.#ports.before(id).then(
      ({ blocks, hasEarlier }) => {
        if (this.#readingAgain !== reading) return
        this.#readingAgain = null
        const read = new Map(blocks.map((block) => [block.id, block]))
        // One that is not running any more was changed since.
        this.#blocks = this.#blocks.map((block) => (isRunning(block) ? (read.get(block.id) ?? block) : block))
        this.#draw()
        const first = blocks[0]
        if (first && hasEarlier) this.#readAgain(first.id)
      },
      // The next reconnect reads them.
      () => {}
    )
  }

  /** The block may be one from before those here: then only what it changed is counted. */
  #update(block: ConversationBlock): void {
    this.#asking?.changed.set(block.id, block)
    const index = this.#blocks.findLastIndex(({ id }) => id === block.id)
    const from = this.#blocks.findIndex(({ id }) => id === this.#countedFrom)
    if (this.#before !== null && index < from && hasChanged(block)) this.#late.set(block.id, block)
    if (index >= 0) this.#blocks = this.#blocks.with(index, block)
    this.#count()
  }

  /** `index`, or the start of the run of tool calls it would cut. */
  #startOf(index: number): number {
    let start = Math.max(0, index)
    while (start > 0 && isInRun(this.#blocks[start]) && isInRun(this.#blocks[start - 1])) start--
    return start
  }

  #draw(): void {
    const view = this.#view.get()
    const drawn = this.#blocks.slice(this.#from, this.#blocks.length - this.#reveal.waiting)
    // One from before the first block belongs only over that one.
    const answers = this.#from === 0 ? this.#answers : this.#answers.filter(({ after }) => after !== null)
    const next = rowsOf(drawn, view.rows, answers)
    const same = next.length === view.rows.length && next.every((row, index) => row === view.rows[index])
    const earlier = this.#asking
      ? 'loading'
      : this.#from > 0
        ? 'more'
        : this.#failed
          ? 'failed'
          : this.#hasEarlier
            ? 'more'
            : 'none'
    if (same && view.earlier === earlier && view.phase === this.#phase) return
    this.#view.set({ phase: this.#phase, rows: same ? view.rows : next, earlier })
  }
}

function isRunning(block: ConversationBlock): boolean {
  return block.kind === 'tool' && block.state === 'running'
}
