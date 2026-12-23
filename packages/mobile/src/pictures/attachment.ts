import type { Store } from '../runtime/types'
import type { Drawn } from './loader'

/** The most pictures one message has: what the host takes. */
export const MOST_PICTURES = 10

/** A picture the user adds to a message, held in memory until the session has it. */
export interface Attachment {
  readonly key: string
  /** To be shown, or null until there is one. */
  readonly thumb: Store<Drawn | null>
  /** What is sent of it, once it is made ready, or null when it could not be read. */
  readonly ready: Promise<Uint8Array | null>
  /**
   * Nothing of it is to be sent any more: `ready` is null at once, and its bytes
   * and what the camera wrote are let go. What is shown of it stays.
   */
  drop(): void
}
