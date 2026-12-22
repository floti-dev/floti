import type { Store } from './types'

/** A `Store` its owner writes. Setting what it holds already tells nobody. */
export class Cell<T> implements Store<T> {
  readonly #listeners = new Set<() => void>()
  #value: T

  constructor(value: T) {
    this.#value = value
  }

  // Both are handed to React by themselves, so they keep hold of their store.
  readonly get = (): T => this.#value

  readonly subscribe = (listener: () => void): (() => void) => {
    // One of its own for each call, so the same function twice is told twice.
    const told = () => listener()
    this.#listeners.add(told)
    return () => {
      this.#listeners.delete(told)
    }
  }

  set(value: T): void {
    if (Object.is(value, this.#value)) return
    this.#value = value
    for (const told of [...this.#listeners]) told()
  }
}
