import type { Clock } from '../runtime/ports'
import type { Attachment } from './attachment'

export interface PreparingPorts {
  /** Makes the picture at `address` ready to be sent. */
  readonly prepare: (address: string) => Promise<Uint8Array>
  /** Deletes the picture at `address`, where the camera left it for this app. */
  readonly discard: (address: string) => void
  readonly clock: Clock
}

/** How long one picture may take: the app that has it may never hand it over. */
export const PREPARE_LIMIT = 30_000

const NOTHING: Promise<null> = Promise.resolve(null)

/** Makes pictures ready one at a time: a photo takes much memory as it is read. */
export class Preparing {
  readonly #ports: PreparingPorts
  /** Done once the last one asked for has had its turn. */
  #last: Promise<void> = Promise.resolve()

  constructor(ports: PreparingPorts) {
    this.#ports = ports
  }

  begin(address: string): Pick<Attachment, 'ready' | 'drop'> {
    const { prepare, discard, clock } = this.#ports
    let dropped = false
    let settle: (body: Uint8Array | null) => void = () => {}
    let ready = new Promise<Uint8Array | null>((resolve) => (settle = resolve))
    this.#last = this.#last.then(() => {
      if (dropped) return
      return new Promise<void>((end) => {
        const over = (body: Uint8Array | null) => {
          callOff()
          settle(body)
          end()
        }
        const callOff = clock.after(PREPARE_LIMIT, () => over(null))
        prepare(address).then(over, () => over(null))
      })
    })
    return {
      get ready() {
        return ready
      },
      drop() {
        if (dropped) return
        dropped = true
        settle(null)
        ready = NOTHING
        discard(address)
      }
    }
  }
}
