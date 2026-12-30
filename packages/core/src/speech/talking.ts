import type { SpeechState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Store } from '../chat/host'
import { Cell } from '../chat/store'
import { barsOf } from './loudness'
import type { SpokenText } from './saying'

/** What was heard so far. */
export interface TalkHeard {
  /** How loud it was, from 0 to 1, the latest last. */
  readonly levels: readonly number[]
  readonly seconds: number
}

/** What is said at the microphone. */
export type TalkSays =
  /** Speech dictation is off: how large it is, or null where it is on the disk already. */
  | { readonly what: 'offer'; readonly bytes: number | null }
  /** Why nothing was written, and whether it can be tried again there. */
  | { readonly what: 'trouble'; readonly text: string; readonly canRetry: boolean }
  /** Why the words went nowhere, and the words, to copy. */
  | { readonly what: 'lost'; readonly text: string; readonly words: string }

export interface Microphone {
  /** Closes it, once the last of the sound was handed on. */
  close(): Promise<void>
}

export interface HeardFrom {
  /** The next of the sound: 16 kHz, one channel, 16-bit samples, about a tenth of a second. */
  onPiece: (sound: Int16Array) => void
  /** It is gone, unplugged or taken by the system. */
  onGone: () => void
}

/** Speech dictation on the host that writes down what is said. */
export interface TalkingTo {
  /** How it stands, or null while that is not known. */
  readonly state: Store<SpeechState | null>
  /** Turns it on, which downloads what is not on the disk. */
  turnOn(): Promise<void>
  /** Begins a text. It belongs to the connection there is now, and ends with it. */
  begin(): SpokenText
}

/** Somewhere that words can be said into: a message box, or a terminal. */
export interface TalkPlace {
  /** What it is as the talking begins, which `say` is given back to tell whether it is that still. */
  mark: () => unknown
  /**
   * Puts the words at the cursor. Answers null, or why they were not. Where
   * they were improved, `original` is the text before that.
   */
  say: (words: string, mark: unknown, original: string | null) => string | null
  /** Gives it the keyboard. */
  focus: () => void
}

export interface TalkingNow {
  /** The place that is talked into, or that something is said at. */
  readonly place: string | null
  readonly doing: 'rest' | 'listening' | 'writing'
  readonly says: TalkSays | null
}

export interface TalkingDeps {
  speech: TalkingTo
  /** Opens the microphone. `cancelled` turns it off at once, open or on its way. */
  open: (from: HeardFrom, cancelled: AbortSignal) => Promise<Microphone>
  /** Keeps words that went nowhere, once no microphone says so any more. */
  lost: (words: string) => void
  /** Copies them for the user. False when they were not. */
  copy: (words: string) => Promise<boolean>
  now: () => number
  /** Calls `then` after so long. Its answer stops that. */
  after: (ms: number, then: () => void) => () => void
}

/** Let go sooner, a press keeps the microphone on until the next one. */
export const HOLD_MS = 400
/** A key held for a shortcut shows nothing for this long. */
export const SHOWN_AFTER_MS = 150
/** The host takes ten minutes at once; what is said is written down before. */
export const MOST_SECONDS = 590
const SAMPLES_A_SECOND = 16_000
/** As many as the widest wave draws, and some. */
const BARS_KEPT = 120

const REST: TalkingNow = { place: null, doing: 'rest', says: null }
const NOTHING_HEARD: TalkHeard = { levels: [], seconds: 0 }

type By = 'key' | 'button'

/** One time of talking, from the press to the words. */
interface Run<P> {
  readonly place: string
  readonly to: P
  readonly mark: unknown
  readonly since: number
  /** What is held down for it, or null once it stays on by itself. */
  heldBy: By | null
  /** The key is down again to end it. */
  ending: boolean
  readonly text: SpokenText
  readonly microphone: Promise<Microphone>
  /** Turns the microphone off at once, open or on its way. */
  readonly turnOff: () => void
  /** Settles once the host has all the sound there was. */
  sent: Promise<void>
  samples: number
  stopShow: () => void
}

/**
 * Talking: from a press of the key or a microphone to the words at the cursor.
 *
 * There is one microphone, opened by the press and closed as soon as the talking ends. The words go where the talking
 * began, wherever the user went meanwhile, and the sound is in memory only,
 * until the host has it.
 */
export class Talking<P extends TalkPlace = TalkPlace> {
  readonly now = new Cell<TalkingNow>(REST)
  readonly heard = new Cell<TalkHeard>(NOTHING_HEARD)
  readonly #places = new Map<string, P>()
  readonly #changed = new Set<() => void>()
  /** What went wrong at a place that could not be seen, until it can. */
  readonly #unseen = new Map<string, TalkSays>()
  readonly #deps: TalkingDeps
  #run: Run<P> | null = null

  constructor(deps: TalkingDeps) {
    this.#deps = deps
    deps.speech.state.subscribe(() => {
      const { says } = this.now.get()
      if (says?.what === 'offer' && this.#standing() !== 'off') this.#set(REST)
    })
  }

  /** Whether it listens or writes, shown yet or not. */
  get isOn(): boolean {
    return this.#run !== null
  }

  get isListening(): boolean {
    return this.#run !== null && this.now.get().doing !== 'writing'
  }

  /** Where the words go, while it listens or writes. */
  get into(): P | null {
    return this.#run?.to ?? null
  }

  /** The places there are, by their keys. */
  get places(): ReadonlyMap<string, P> {
    return this.#places
  }

  get isReady(): boolean {
    return this.#standing() === 'ready'
  }

  /** Counts a place in while its microphone can be seen. Returns what counts it out. */
  add(key: string, place: P): () => void {
    this.#places.set(key, place)
    this.#tell()
    this.#sayUnseen(key)
    return () => {
      if (this.#places.get(key) !== place) return
      this.#places.delete(key)
      this.#tell()
      // Drawn anew it is back at once. Gone, the microphone would be on with nothing to show it.
      queueMicrotask(() => {
        if (this.#places.has(key)) return
        if (this.#run?.place === key) this.finish()
        else if (this.now.get().place === key) this.#set(REST)
      })
    }
  }

  /** Calls `listener` as the places there are change. */
  readonly onPlaces = (listener: () => void): (() => void) => {
    this.#changed.add(listener)
    return () => this.#changed.delete(listener)
  }

  /** The key went down or a microphone was pressed at `place`. */
  press(by: By, place: string | null): void {
    const run = this.#run
    if (run !== null) {
      if (!this.isListening || run.heldBy !== null) return
      // The key can still turn out to be a shortcut's.
      if (by === 'key') run.ending = true
      else this.finish()
      return
    }
    if (place === null) return
    if (by === 'button') this.#places.get(place)?.focus()
    if (this.isReady) this.#start(place, by)
    else if (by === 'button') this.#offer(place)
  }

  /** It was let go. */
  release(by: By): void {
    const run = this.#run
    if (run === null || !this.isListening) return
    if (run.ending && by === 'key') this.finish()
    else if (run.heldBy === by) {
      if (this.#deps.now() - run.since >= HOLD_MS) return this.finish()
      run.heldBy = null
      this.#show(run)
    }
  }

  /** The microphone was pressed from the keyboard. */
  toggle(place: string): void {
    this.press('button', place)
    if (this.#run?.heldBy === 'button') this.#run.heldBy = null
  }

  /** Another key came while the key was down: it was a shortcut. */
  otherKey(): void {
    const run = this.#run
    if (run === null) return
    if (run.heldBy === 'key') this.discard()
    else run.ending = false
  }

  /** The keyboard left while the key was down. */
  leave(): void {
    const run = this.#run
    if (run === null || !this.isListening) return
    if (run.ending) this.finish()
    else if (run.heldBy === 'key') {
      if (this.#deps.now() - run.since >= HOLD_MS) this.finish()
      else this.discard()
    }
  }

  /** Throws away what was said. */
  discard(): void {
    const run = this.#end()
    if (run === null) return
    this.#set(REST)
    run.text.cancel()
  }

  /** Has what was said written down. */
  finish(): void {
    const run = this.#run
    if (run === null || !this.isListening) return
    run.stopShow()
    this.#set({ place: run.place, doing: 'writing', says: null })
    void this.#write(run).catch((error: unknown) => this.#fail(run, error))
  }

  /** Turns Speech dictation on, or tries again what failed. */
  turnOn(): void {
    const { place } = this.now.get()
    this.#set(REST)
    this.#deps.speech.turnOn().catch((error: unknown) => {
      if (this.#run === null) this.#say(place, { what: 'trouble', text: readable(error), canRetry: true })
    })
  }

  /** Puts away what is said at a microphone. */
  readonly away = (): void => {
    if (this.now.get().says !== null) this.#set(REST)
  }

  /** Throws away the words that went nowhere. */
  readonly drop = (): void => {
    if (this.now.get().says?.what === 'lost') this.now.set(REST)
  }

  /** Copies them. */
  readonly copy = (): void => {
    const { says } = this.now.get()
    if (says?.what !== 'lost') return
    const failed = (): void => {
      const { place, says: still } = this.now.get()
      if (still === says) this.now.set({ place, doing: 'rest', says: { ...says, text: 'They could not be copied.' } })
    }
    this.#deps.copy(says.words).then((isCopied) => {
      if (!isCopied) failed()
      else if (this.now.get().says === says) this.drop()
    }, failed)
  }

  /** What stands at a microphone makes way. Words that went nowhere are kept then. */
  #set(next: TalkingNow): void {
    const { says } = this.now.get()
    this.now.set(next)
    if (says?.what === 'lost') this.#deps.lost(says.words)
  }

  /** Whether `heard` is the text before it was improved. A host that improves none answers what its model wrote. */
  #improves(): boolean {
    return (this.#deps.speech.state.get()?.cleanup ?? null) !== null
  }

  #standing(): string {
    return this.#deps.speech.state.get()?.speech.standing.kind ?? 'unavailable'
  }

  #tell(): void {
    for (const listener of [...this.#changed]) listener()
  }

  #say(place: string | null, says: TalkSays): void {
    if (place !== null && this.#places.has(place)) this.#set({ place, doing: 'rest', says })
    else if (says.what === 'lost') this.#deps.lost(says.words)
    else if (place !== null) this.#unseen.set(place, says)
  }

  /** Says what went wrong at `place` while it could not be seen, unless something else stands there by now. */
  #sayUnseen(place: string): void {
    const says = this.#unseen.get(place)
    if (says === undefined || this.#run !== null || this.now.get().says !== null) return
    this.#unseen.delete(place)
    this.#set({ place, doing: 'rest', says })
  }

  /** What a press does where nothing can listen yet. */
  #offer(place: string): void {
    const speech = this.#deps.speech.state.get()?.speech
    if (speech === undefined) return
    if (this.now.get().says !== null && this.now.get().place === place) return this.#set(REST)
    if (speech.standing.kind === 'off') this.#say(place, { what: 'offer', bytes: speech.here >= speech.bytes ? null : speech.bytes })
    else if (speech.standing.kind === 'failed') this.#say(place, { what: 'trouble', text: speech.standing.why, canRetry: true })
  }

  #start(place: string, by: By): void {
    const to = this.#places.get(place)
    if (to === undefined) return
    const { speech, open, now, after } = this.#deps
    const text = speech.begin()
    const microphoneOff = new AbortController()
    const run: Run<P> = {
      place,
      to,
      mark: to.mark(),
      since: now(),
      heldBy: by,
      ending: false,
      text,
      microphone: open({ onPiece: (piece) => this.#hear(run, piece), onGone: () => this.#run === run && this.finish() }, microphoneOff.signal),
      turnOff: () => microphoneOff.abort(),
      sent: Promise.resolve(),
      samples: 0,
      stopShow: () => undefined
    }
    this.#run = run
    this.#unseen.delete(place)
    this.heard.set(NOTHING_HEARD)
    if (by === 'button') this.#show(run)
    else {
      this.#set(REST)
      run.stopShow = after(SHOWN_AFTER_MS, () => this.#show(run))
    }
    this.#tell()
    run.microphone.catch((error: unknown) => this.#fail(run, error))
  }

  #show(run: Run<P>): void {
    run.stopShow()
    if (this.#run === run) this.#set({ place: run.place, doing: 'listening', says: null })
  }

  #hear(run: Run<P>, piece: Int16Array): void {
    if (this.#run !== run) return
    run.samples += piece.length
    const seconds = run.samples / SAMPLES_A_SECOND
    this.heard.set({ levels: [...this.heard.get().levels, ...barsOf(piece)].slice(-BARS_KEPT), seconds })
    run.sent = run.text.sound(piece)
    run.sent.catch((error: unknown) => this.#fail(run, error))
    if (seconds >= MOST_SECONDS) this.finish()
  }

  async #write(run: Run<P>): Promise<void> {
    await (await run.microphone).close()
    await run.sent
    const { text, heard } = await run.text.finish()
    const words = text.trim()
    if (this.#run !== run) return
    this.#run = null
    this.#set(REST)
    this.#tell()
    if (words === '') return this.#say(run.place, { what: 'trouble', text: 'Nothing was heard.', canRetry: false })
    const why = run.to.say(words, run.mark, this.#improves() && heard.trim() !== words ? heard.trim() : null)
    if (why !== null) this.#say(run.place, { what: 'lost', text: why, words })
  }

  #fail(run: Run<P>, error: unknown): void {
    if (this.#run !== run) return
    this.#end()
    run.text.cancel()
    this.#set(REST)
    this.#say(run.place, { what: 'trouble', text: readable(error), canRetry: false })
  }

  /** Ends the talking there is, and closes its microphone. */
  #end(): Run<P> | null {
    const run = this.#run
    if (run === null) return null
    this.#run = null
    run.stopShow()
    run.turnOff()
    this.#tell()
    return run
  }
}

const readable = (error: unknown): string => (error instanceof Error ? error.message : String(error))
