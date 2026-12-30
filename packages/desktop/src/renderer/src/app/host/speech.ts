import { Cell, type Store } from '@floti/core/chat'
import type { HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { forAction, type HostReach } from './history'

/**
 * Speech to text on this PC's host, over the window's own connection: how it
 * stands, turning it on and off, and one text at a time written down from
 * sound. No sound and no word of it goes in the log.
 */
export interface HostSpeech {
  /** How it stands, or null while that is not known: no connection yet, or a host that has none. */
  readonly state: Store<P.SpeechState | null>
  /** Turns it on, which downloads what is not on the disk. */
  turnOn(): Promise<void>
  /** Turns it off, and with `remove` deletes what was downloaded. */
  turnOff(remove: boolean): Promise<void>
  /** Begins a text. It belongs to the connection there is now, and ends with it. */
  begin(): SpokenText
}

/** A text that is being said. */
export interface SpokenText {
  /** The next of its sound. Resolves once the host has it. */
  sound(piece: Uint8Array): Promise<void>
  /** What was said, or empty where nothing was. */
  finish(): Promise<string>
  /** Throws it away. */
  cancel(): void
}

export interface HostSpeechLink extends HostReach {
  onEnded(listener: () => void): void
}

export function createHostSpeech(link: HostSpeechLink, log: (line: string) => void): HostSpeech {
  const state = new Cell<P.SpeechState | null>(null)
  const connection = forAction(link)
  let subscription: HostSubscription | null = null

  link.onConnected((connected) => {
    subscription?.unsubscribe()
    const hear = (now: P.SpeechState): void => state.set(now)
    subscription = connected.subscribe('speech:status', {
      snapshot: hear,
      event: hear,
      error: (error) => {
        log(`speech: hearing how it stands ended (${error.message})`)
        state.set(null)
      }
    })
  })
  link.onEnded(() => state.set(null))

  return {
    state,
    async turnOn() {
      await (await connection()).request('speech:turnOn', { part: 'speech' })
    },
    async turnOff(remove) {
      await (await connection()).request('speech:turnOff', { part: 'speech', remove })
    },
    begin() {
      const on = connection()
      const started = on.then((host) => host.request('speech:start', { form: { encoding: 'pcm16', rate: 16_000, channels: 1 } }))
      // Said by whichever call comes next.
      started.catch(() => undefined)
      return {
        async sound(piece) {
          const { id } = await started
          await (await on).request('speech:sound', { id, sound: piece })
        },
        async finish() {
          const { id } = await started
          return (await (await on).request('speech:finish', { id })).text
        },
        cancel() {
          // One that is over already is thrown away as well.
          void started.then(async ({ id }) => (await on).request('speech:cancel', { id })).catch(() => undefined)
        }
      }
    }
  }
}
