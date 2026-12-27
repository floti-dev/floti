/** Holds what was used last, up to a limit in bytes. What makes room is handed to `dropped`. */
export class Limited<T> {
  readonly #held = new Map<string, { readonly value: T; readonly bytes: number }>()
  #bytes = 0

  constructor(
    private readonly most: number,
    private readonly dropped: (value: T, key: string) => void = () => {}
  ) {}

  get bytes(): number {
    return this.#bytes
  }

  get(key: string): T | undefined {
    const held = this.#held.get(key)
    if (!held) return undefined
    // The last used is the last to go.
    this.#held.delete(key)
    this.#held.set(key, held)
    return held.value
  }

  put(key: string, value: T, bytes: number): void {
    this.take(key)
    this.#held.set(key, { value, bytes })
    this.#bytes += bytes
    for (const [oldest, { value: old }] of this.#held) {
      if (this.#bytes <= this.most) return
      this.take(oldest)
      this.dropped(old, oldest)
    }
  }

  /** Takes it out, without dropping it. */
  take(key: string): T | undefined {
    const held = this.#held.get(key)
    if (!held) return undefined
    this.#held.delete(key)
    this.#bytes -= held.bytes
    return held.value
  }
}
