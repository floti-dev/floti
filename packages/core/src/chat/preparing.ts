import type { Attachment, Clock } from './host'

/** `From` is where a picture is: an address on the phone, a file in the desktop's window. */
export interface PreparingPorts<From = string> {
  /** Makes the picture ready to be sent. */
  readonly prepare: (from: From) => Promise<Uint8Array>
  /** Lets go of what was there for this alone, such as what the camera left for the app. */
  readonly discard: (from: From) => void
  readonly clock: Clock
}

/** How long one picture may take: the app that has it may never hand it over. */
export const PREPARE_LIMIT = 30_000

const NOTHING: Promise<null> = Promise.resolve(null)

/** Makes pictures ready one at a time: a photo takes much memory as it is read. */
export class Preparing<From = string> {
  readonly #ports: PreparingPorts<From>
  /** Done once the last one asked for has had its turn. */
  #last: Promise<void> = Promise.resolve()

  constructor(ports: PreparingPorts<From>) {
    this.#ports = ports
  }

  begin(from: From): Pick<Attachment, 'ready' | 'drop'> {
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
        prepare(from).then(over, () => over(null))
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
        discard(from)
      }
    }
  }
}
