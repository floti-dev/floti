import type {
  PromptAnswer,
  SessionPrompt
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import { RequestFailed, type Store } from '../../runtime/types'

/**
 * How long after one answer, and after a prompt's card comes, a tap is taken, in ms: one made sooner was
 * meant for what was there before.
 */
export const QUICK_MS = 500

/**
 * Where a prompt stands. `asked`: the host has not said. `refused`: it will not
 * give the answer. `unsure`: nothing came back, so it may have been given or not.
 */
export type PromptStanding = 'open' | 'asked' | 'answered' | 'refused' | 'unsure'

export interface PromptState {
  readonly promptId: string
  readonly standing: PromptStanding
  /** Why it was not answered, as a sentence. */
  readonly reason: string | null
}

/** Answers a session's prompts, each once. The host keeps an answer from any prompt but its own. */
export class Answering {
  readonly #ask: (promptId: string, answer: PromptAnswer) => Promise<unknown>
  readonly #answered: (prompt: SessionPrompt, answer: PromptAnswer) => void
  readonly #clock: Clock
  /** The last prompt that was answered here. */
  readonly #last = new Cell<PromptState | null>(null)
  #at = Number.NEGATIVE_INFINITY

  /** `answered` is told of each answer the host has given. */
  constructor(
    ask: (promptId: string, answer: PromptAnswer) => Promise<unknown>,
    answered: (prompt: SessionPrompt, answer: PromptAnswer) => void,
    clock: Clock
  ) {
    this.#ask = ask
    this.#answered = answered
    this.#clock = clock
  }

  get last(): Store<PromptState | null> {
    return this.#last
  }

  /** A prompt's card has come, where something else was until now. */
  came(): void {
    this.#at = this.#clock.now()
  }

  give(prompt: SessionPrompt, answer: PromptAnswer): void {
    const { standing } = stateOf(this.#last.get(), prompt.id)
    const now = this.#clock.now()
    if ((standing !== 'open' && standing !== 'unsure') || now - this.#at < QUICK_MS) return
    this.#at = now
    this.#last.set({ promptId: prompt.id, standing: 'asked', reason: null })
    this.#ask(prompt.id, answer).then(
      () => {
        this.#stands(prompt.id, 'answered', null)
        this.#answered(prompt, answer)
      },
      (error: unknown) => {
        if (error instanceof RequestFailed && error.kind === 'refused') this.#stands(prompt.id, 'refused', error.message)
        else this.#stands(prompt.id, 'unsure', 'It may not have been sent.')
      }
    )
  }

  /** An answer about a prompt that another has followed changes nothing of that one. */
  #stands(promptId: string, standing: PromptStanding, reason: string | null): void {
    if (this.#last.get()?.promptId === promptId) this.#last.set({ promptId, standing, reason })
  }
}

/** Where the prompt stands, by the last one answered. */
export function stateOf(last: PromptState | null, promptId: string): PromptState {
  return last?.promptId === promptId ? last : { promptId, standing: 'open', reason: null }
}
