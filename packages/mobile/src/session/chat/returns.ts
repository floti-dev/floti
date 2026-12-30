import type { CameBack, Outbox } from '../../../../core/src/chat/outbox'

/** Tells a message box of each cancelled message that comes back to it while the user looks at it. */
export class Returns {
  #outbox: Outbox
  #seen: CameBack | null

  constructor(outbox: Outbox) {
    this.#outbox = outbox
    this.#seen = outbox.view.get().back
  }

  /**
   * Where the cursor goes, once for each that came back, or null where the
   * box stays as it is. One that came while another page was on show does not
   * open the keyboard later. Words that were said never open it, and leave the
   * cursor after them wherever they came.
   */
  caret(outbox: Outbox, showing: boolean): number | null {
    const { back } = outbox.view.get()
    const isNew = outbox === this.#outbox && back !== this.#seen
    this.#outbox = outbox
    this.#seen = back
    return isNew && back !== null && (showing || back.spoken) ? back.caret : null
  }
}
