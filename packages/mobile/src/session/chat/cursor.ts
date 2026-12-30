import type { Outbox } from '../../../../core/src/chat/outbox'
import type { DraftPlace } from '../../../../core/src/chat/spoken'

/**
 * Where the cursor is, or was last, in a message box. It is kept with the
 * draft it stood in, as that may be sent or changed from elsewhere meanwhile:
 * in another text it says nothing.
 */
export class Cursor {
  #at: { readonly outbox: Outbox; readonly draft: string; readonly place: DraftPlace } | null = null

  /** The user moved it, or it was put there. */
  moved(outbox: Outbox, place: DraftPlace): void {
    this.#at = { outbox, draft: outbox.view.get().draft, place }
  }

  /** The user typed. The phone may have told where the cursor went before that, or tells it next. */
  typed(outbox: Outbox): void {
    if (this.#at?.outbox === outbox) this.moved(outbox, this.#at.place)
  }

  /** Where it is in what the box holds now, or undefined where that is not known. */
  in(outbox: Outbox): DraftPlace | undefined {
    const at = this.#at
    return at?.outbox === outbox && at.draft === outbox.view.get().draft ? at.place : undefined
  }
}
