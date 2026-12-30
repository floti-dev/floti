import type { SpeechState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../../../core/src/chat/store'
import { adpcmWriter } from '../../../core/src/speech/adpcm'
import { type AskSpeech, sayTo } from '../../../core/src/speech/saying'
import type { TalkingTo } from '../../../core/src/speech/talking'
import { type HostRuntime, RequestFailed } from '../runtime/types'

const LOST = 'The connection was lost. Say it again.'

/** Dictation on a host, for a phone: the sound goes there at a quarter of its size. */
export class PhoneSpeech implements TalkingTo {
  /** Null on a host that has none, which one before 4.46 is. While the host is away it is as it last was. */
  readonly state = new Cell<SpeechState | null>(null)
  readonly #host: HostRuntime
  #followers = 0
  #stop = () => {}

  constructor(host: HostRuntime) {
    this.#host = host
  }

  /** Follows how it stands, for as long as anybody does. Answers how to stop. */
  readonly follow = (): (() => void) => {
    if (this.#followers++ === 0) {
      const hear = (state: SpeechState) => this.state.set(this.#takesSound() ? state : null)
      const following = this.#host.subscribe('speech:status', null, { snapshot: hear, event: hear, refused: () => this.state.set(null) })
      this.#stop = () => following.unsubscribe()
    }
    return () => {
      if (--this.#followers === 0) this.#stop()
    }
  }

  /** Whether the host reads the phone's sound, which one from protocol 4.46 does. */
  #takesSound(): boolean {
    const now = this.#host.state.get()
    if (now.state !== 'online') return false
    const { major, minor } = now.welcome.protocol
    return major > 4 || (major === 4 && minor >= 46)
  }

  readonly turnOn = async (): Promise<void> => {
    await this.#host.request('speech:turnOn', { part: 'speech' })
  }

  readonly begin = () => sayTo(this.#connection(), { encoding: 'imaAdpcm', write: adpcmWriter() })

  /** The connection there is now. The host throws a text away with the one it was begun on. */
  async #connection(): Promise<AskSpeech> {
    const { state } = this.#host
    const now = state.get()
    if (now.state !== 'online') throw new Error(LOST)
    return async (channel, payload) => {
      const then = state.get()
      if (then.state === 'online' && then.welcome !== now.welcome) throw new Error(LOST)
      try {
        return await this.#host.request(channel, payload)
      } catch (error) {
        throw error instanceof RequestFailed && error.kind === 'offline' ? new Error(LOST) : error
      }
    }
  }
}
