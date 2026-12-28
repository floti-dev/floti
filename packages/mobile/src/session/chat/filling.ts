import type { Clock } from '../../runtime/ports'

/** This many screens from its start, a chat the user has scrolled up is brought what came before. */
export const BACK = 1.5
/** How long new sizes have to be laid out before the chat is looked at, in ms. */
export const LAID_OUT = 100

/** Where a chat's list is: its own height, its content's, and how far down it stands. */
export interface Where {
  pinned: boolean
  offset: number
  height: number
  content: number
}

/** Whether what is drawn does not fill the list, or its start is near one who has scrolled up. */
function wantsMore({ pinned, offset, height, content }: Where): boolean {
  if (height === 0) return false
  return content <= height || (!pinned && offset < BACK * height)
}

/**
 * Keeps a chat longer than its list, which cannot be scrolled otherwise. A
 * host begins a chat with a few blocks, which may be a row or two, and one that
 * filled the list no longer does once the keyboard or an open row closes.
 */
export class Filling {
  readonly #clock: Clock
  #stop: (() => void) | null = null

  constructor(clock: Clock) {
    this.#clock = clock
  }

  /**
   * Rows came, or the list or its content has another height: once that has
   * settled, `ask` is called if there should be more.
   */
  changed(where: () => Where, ask: () => void): void {
    this.stop()
    this.#stop = this.#clock.after(LAID_OUT, () => {
      this.#stop = null
      if (wantsMore(where())) ask()
    })
  }

  stop(): void {
    this.#stop?.()
    this.#stop = null
  }
}
