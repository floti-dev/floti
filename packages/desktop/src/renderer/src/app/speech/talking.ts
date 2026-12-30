import { Cell } from '@floti/core/chat'
import type { TalkHeard, TalkSays } from '@floti/ui'
import type { HostSpeech, SpokenText } from '../host/speech'
import { barsOf } from './loudness'
import type { HeardFrom, Microphone } from './microphone'

/** Somewhere that words can be said into: a message box, or a terminal. */
export interface TalkPlace {
  /** What the keyboard is in when the words go here. */
  element: () => HTMLElement | null
  /** What it is as the talking begins, which `say` is given back to tell whether it is that still. */
  mark: () => unknown
  /** Puts the words at the cursor. Answers null, or why they were not. */
  say: (words: string, mark: unknown) => string | null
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
  speech: HostSpeech
  /** The microphone chosen in Settings, by its name. */
  microphone: () => string | null
  open: (name: string | null, from: HeardFrom, cancelled: AbortSignal) => Promise<Microphone>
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
const BARS_KEPT = 64

const REST: TalkingNow = { place: null, doing: 'rest', says: null }
const NOTHING_HEARD: TalkHeard = { levels: [], seconds: 0 }

type By = 'key' | 'button'

/** One time of talking, from the press to the words. */
interface Run {
  readonly place: string
  readonly to: TalkPlace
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
  /** The sound on its way to the host, in order. */
  sent: Promise<void>
  samples: number
  stopShow: () => void
}

/**
 * Talking: from a press of the key or a microphone to the words at the cursor.
 *
 * There is one of it for the whole app and one microphone, opened by the press
 * and closed as soon as the talking ends. The words go where the talking
 * began, wherever the user went meanwhile, and the sound is in memory only,
 * until the host has it.
 */
export class Talking {
  readonly now = new Cell<TalkingNow>(REST)
  readonly heard = new Cell<TalkHeard>(NOTHING_HEARD)
  readonly #places = new Map<string, TalkPlace>()
  readonly #changed = new Set<() => void>()
  readonly #deps: TalkingDeps
  #run: Run | null = null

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

  get isReady(): boolean {
    return this.#standing() === 'ready'
  }

  /** Counts a place in while its microphone can be seen. Returns what counts it out. */
  add(key: string, place: TalkPlace): () => void {
    this.#places.set(key, place)
    this.#tell()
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

  /** The place that has the keyboard, by the element that has it. */
  placeOf(focused: Element | null): string | null {
    if (focused === null) return null
    for (const [key, place] of this.#places) if (place.element()?.contains(focused) === true) return key
    return null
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

  /** A window shows nothing any more: what is talked into there ends, and is written down. */
  hidden(view: Window | null): void {
    const run = this.#run
    if (run === null) return
    const element = run.to.element()
    if (element === null || element.ownerDocument.defaultView === view) this.finish()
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

  /** Turns speech to text on, or tries again what failed. */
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

  #standing(): string {
    return this.#deps.speech.state.get()?.speech.standing.kind ?? 'unavailable'
  }

  #tell(): void {
    for (const listener of [...this.#changed]) listener()
  }

  #say(place: string | null, says: TalkSays): void {
    if (place !== null && this.#places.has(place)) this.#set({ place, doing: 'rest', says })
    else if (says.what === 'lost') this.#deps.lost(says.words)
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
    const { speech, microphone, open, now, after } = this.#deps
    const text = speech.begin()
    const microphoneOff = new AbortController()
    const run: Run = {
      place,
      to,
      mark: to.mark(),
      since: now(),
      heldBy: by,
      ending: false,
      text,
      microphone: open(microphone(), { onPiece: (piece) => this.#hear(run, piece), onGone: () => this.#run === run && this.finish() }, microphoneOff.signal),
      turnOff: () => microphoneOff.abort(),
      sent: Promise.resolve(),
      samples: 0,
      stopShow: () => undefined
    }
    this.#run = run
    this.heard.set(NOTHING_HEARD)
    if (by === 'button') this.#show(run)
    else {
      this.#set(REST)
      run.stopShow = after(SHOWN_AFTER_MS, () => this.#show(run))
    }
    this.#tell()
    run.microphone.catch((error: unknown) => this.#fail(run, error))
  }

  #show(run: Run): void {
    run.stopShow()
    if (this.#run === run) this.#set({ place: run.place, doing: 'listening', says: null })
  }

  #hear(run: Run, piece: Int16Array): void {
    if (this.#run !== run) return
    run.samples += piece.length
    const seconds = run.samples / SAMPLES_A_SECOND
    this.heard.set({ levels: [...this.heard.get().levels, ...barsOf(piece)].slice(-BARS_KEPT), seconds })
    run.sent = run.sent.then(() => run.text.sound(new Uint8Array(piece.buffer, piece.byteOffset, piece.byteLength)))
    run.sent.catch((error: unknown) => this.#fail(run, error))
    if (seconds >= MOST_SECONDS) this.finish()
  }

  async #write(run: Run): Promise<void> {
    await (await run.microphone).close()
    await run.sent
    const words = (await run.text.finish()).trim()
    if (this.#run !== run) return
    this.#run = null
    this.#set(REST)
    this.#tell()
    if (words === '') return this.#say(run.place, { what: 'trouble', text: 'Nothing was heard.', canRetry: false })
    const why = run.to.say(words, run.mark)
    if (why !== null) this.#say(run.place, { what: 'lost', text: why, words })
  }

  #fail(run: Run, error: unknown): void {
    if (this.#run !== run) return
    this.#end()
    run.text.cancel()
    this.#set(REST)
    this.#say(run.place, { what: 'trouble', text: readable(error), canRetry: false })
  }

  /** Ends the talking there is, and closes its microphone. */
  #end(): Run | null {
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
