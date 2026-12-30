import { Cell } from '@floti/core/chat'
import { PCM16, sayTo, type TalkingTo } from '@floti/core/speech'
import type { HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { forAction, type HostReach } from './history'

/**
 * Speech dictation on this PC's host, over the window's own connection: how it
 * stands, turning it on and off, and one text at a time written down from
 * sound. No sound and no word of it goes in the log.
 */
export interface HostSpeech extends TalkingTo {
  /** Turns a part of it on: Basic dictation, unless another is named. */
  turnOn(part?: P.SpeechPartName): Promise<void>
  /** Turns a part off, and with `remove` deletes what was downloaded for it. Without Basic dictation there is no other part. */
  turnOff(part: P.SpeechPartName, remove: boolean): Promise<void>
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
    async turnOn(part = 'speech') {
      await (await connection()).request('speech:turnOn', { part })
    },
    async turnOff(part, remove) {
      await (await connection()).request('speech:turnOff', { part, remove })
    },
    begin: () => sayTo(connection().then((host) => (channel, payload) => host.request(channel, payload)), PCM16)
  }
}
