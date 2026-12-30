import { Cell } from '../../../core/src/chat/store'
import type { Talking } from '../../../core/src/speech/talking'
import type { PhoneSpeech } from './speech'

interface PressesDeps {
  readonly speech: Pick<PhoneSpeech, 'state'>
  readonly talking: Talking
  /** The box the microphone is in. */
  readonly box: string
  /** Asks the user for the microphone, where they have not said. Answers whether it may be used. */
  readonly ask: () => Promise<boolean>
  /** Which connection there is to the host, another each time. */
  readonly connection: () => unknown
  /** Dictation is off there, and the user pressed the microphone. */
  readonly onOffer: () => void
}

/**
 * What a press of a box's microphone does: talks, offers to turn dictation
 * on, or asks for the phone's microphone, which the first press that would
 * listen does and nothing before it. An answer that comes once the user has
 * gone on to something else begins nothing.
 */
export class Presses {
  /** The user keeps the microphone from the app. */
  readonly refused = new Cell(false)
  readonly #deps: PressesDeps
  /** The microphone may be used, as far as is known without asking. */
  #isAllowed = false
  #isOffering = false
  /** The user is being asked for the microphone, to talk once they have said yes. */
  #asking: { readonly connection: unknown } | null = null

  constructor(deps: PressesDeps) {
    this.#deps = deps
  }

  /** What the system says of the microphone, asked for by nobody. */
  allowed(isAllowed: boolean): void {
    this.#isAllowed = isAllowed
    if (isAllowed) this.refused.set(false)
  }

  readonly press = (): void => {
    const { talking, box } = this.#deps
    this.refused.set(false)
    if (this.#calledOff()) return
    this.#isOffering = this.#isOff()
    if (this.#isOffering) return
    if (this.#asks()) this.#ask()
    else talking.press('button', box)
  }

  readonly release = (): void => {
    const { talking, onOffer } = this.#deps
    if (this.#isOffering) onOffer()
    else talking.release('button')
    this.#isOffering = false
  }

  /** Pressed by a screen reader, whose press has no length. */
  readonly toggle = (): void => {
    const { talking, box, onOffer } = this.#deps
    this.refused.set(false)
    if (this.#calledOff()) return
    if (this.#isOff()) onOffer()
    else if (this.#asks()) this.#ask()
    else talking.toggle(box)
  }

  /** The user types: what was said over the box was read. */
  readonly away = (): void => {
    this.leave()
    this.refused.set(false)
    this.#deps.talking.away()
  }

  /** The user went elsewhere, or threw the talk away: a yes that comes now begins none. */
  readonly leave = (): void => {
    this.#asking = null
  }

  /** A press while the user is asked is the one that stops. */
  #calledOff(): boolean {
    const wasAsking = this.#asking !== null
    this.#asking = null
    return wasAsking
  }

  #isOff(): boolean {
    return this.#deps.speech.state.get()?.speech.standing.kind === 'off'
  }

  /** Whether the press would listen, and may not yet. */
  #asks(): boolean {
    const { talking } = this.#deps
    return !this.#isAllowed && talking.isReady && !talking.isOn
  }

  /** The finger is on the system's question by then, so it listens until the next press. */
  #ask(): void {
    const { talking, box, ask, connection } = this.#deps
    const asking = { connection: connection() }
    this.#asking = asking
    void ask()
      .catch(() => false)
      .then((isAllowed) => {
        this.#isAllowed = isAllowed
        if (this.#asking !== asking) return
        this.#asking = null
        this.refused.set(!isAllowed)
        if (isAllowed && !talking.isOn && connection() === asking.connection) talking.toggle(box)
      })
  }
}
