/** The first row on show, and how far its top is under the list's. */
export interface ReadingPlace {
  readonly key: string
  readonly top: number
}

/**
 * Where the user is in one session's chat: how far they have read, and what
 * they opened. It is plain state that outlives the drawing, so a chat that goes
 * and comes back is as it was left.
 */
export class ChatPlace {
  #at: ReadingPlace | null = null
  readonly #opened = new Map<string, boolean>()
  readonly #heights = new Map<string, number>()

  /** Null at the end, which is followed. */
  get at(): ReadingPlace | null {
    return this.#at
  }

  readAt(at: ReadingPlace | null): void {
    this.#at = at
  }

  /** Whether something was opened, or shown whole. */
  isOpen(id: string): boolean {
    return this.#opened.get(id) ?? false
  }

  setOpen(id: string, open: boolean): void {
    this.#opened.set(id, open)
  }

  /** How high a row was when it was last drawn, or undefined for one that never was. */
  heightOf(key: string): number | undefined {
    return this.#heights.get(key)
  }

  setHeight(key: string, height: number): void {
    this.#heights.set(key, height)
  }
}
