import type { PlainTerminal } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from './store'
import type { HostTerminals } from './types'

type Which = Pick<PlainTerminal, 'id' | 'startedAtMs'>

/** A host that starts anew uses its numbers again, so a terminal is known by when it started too. */
export const sameTerminal = (a: Which, b: Which): boolean => a.id === b.id && a.startedAtMs === b.startedAtMs

/**
 * A host's plain terminals, as it lists them, and those that exited. A host
 * lists only the open ones, so one that was opened here is kept until its page
 * was left with the user told that it exited.
 */
export class TerminalList {
  readonly shown = new Cell<HostTerminals>({ list: [], current: false })
  #listed: readonly PlainTerminal[] = []
  /** Those opened here, as they were last listed, each with how many pages show it. */
  #held: { terminal: PlainTerminal; pages: number }[] = []
  /** Closed here, and maybe still in a list that was on its way. */
  #closed: readonly Which[] = []

  /** The host gave its list. */
  told(list: readonly PlainTerminal[]): void {
    this.#closed = this.#closed.filter((each) => list.some((terminal) => sameTerminal(each, terminal)))
    this.#listed = list.filter((terminal) => !this.#closed.some((each) => sameTerminal(each, terminal)))
    for (const held of this.#held) held.terminal = this.#find(held.terminal) ?? held.terminal
    this.#publish(true)
  }

  /** The connection ended: what is shown is as it was. */
  lost(): void {
    if (this.shown.get().current) this.shown.set({ ...this.shown.get(), current: false })
  }

  /** It is another computer from here on. */
  startOver(): void {
    this.#listed = []
    this.#held = []
    this.#closed = []
    this.#publish(false)
  }

  /** A page shows `terminal`. Answers what the page says as it goes. */
  hold(terminal: PlainTerminal): () => void {
    let held = this.#held.find((each) => sameTerminal(each.terminal, terminal))
    if (!held) this.#held.push((held = { terminal, pages: 0 }))
    held.pages += 1
    return () => {
      held.pages -= 1
      if (held.pages > 0 || this.#find(held.terminal) || !this.#held.includes(held)) return
      this.#drop(held.terminal)
    }
  }

  /** The user closed `terminal` here, and need not be told that it exited. */
  closed(terminal: Which): void {
    this.#closed = [...this.#closed, terminal]
    this.#listed = this.#listed.filter((each) => !sameTerminal(each, terminal))
    this.#drop(terminal)
  }

  #drop(terminal: Which): void {
    this.#held = this.#held.filter((each) => !sameTerminal(each.terminal, terminal))
    this.#publish(this.shown.get().current)
  }

  #find(terminal: Which): PlainTerminal | undefined {
    return this.#listed.find((each) => sameTerminal(each, terminal))
  }

  #publish(current: boolean): void {
    const exited = this.#held.map(({ terminal }) => terminal).filter((terminal) => !this.#find(terminal))
    this.shown.set({
      list: [
        ...this.#listed.map((terminal) => ({ ...terminal, exited: false })),
        ...exited.map((terminal) => ({ ...terminal, exited: true }))
      ],
      current
    })
  }
}
