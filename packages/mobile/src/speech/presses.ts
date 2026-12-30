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
  /** Speech to text is off there, and the user pressed the microphone. */
  readonly onOffer: () => void
}

/**
 * What a press of a box's microphone does: talks, offers to turn speech to text
 * on, or asks for the phone's microphone, which the first press that would
 * listen does and nothing before it.
 */
export class Presses {
  /** The user keeps the microphone from the app. */
  readonly refused = new Cell(false)
  readonly #deps: PressesDeps
  /** The microphone may be used, as far as is known without asking. */
  #isAllowed = false
  #isOffering = false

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
    if (this.#isOff()) onOffer()
    else if (this.#asks()) this.#ask()
    else talking.toggle(box)
  }

  /** What was said over the box was read. */
  readonly away = (): void => {
    this.refused.set(false)
    this.#deps.talking.away()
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
    const { talking, box, ask } = this.#deps
    void ask()
      .catch(() => false)
      .then((isAllowed) => {
        this.#isAllowed = isAllowed
        this.refused.set(!isAllowed)
        if (isAllowed && !talking.isOn) talking.toggle(box)
      })
  }
}
