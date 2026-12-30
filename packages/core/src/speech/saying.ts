import type { RequestChannels, SoundForm, SpeechText } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

type Channel = 'speech:start' | 'speech:sound' | 'speech:finish' | 'speech:cancel'

/** Asks the host, on one connection for as long as a text is said. */
export type AskSpeech = <C extends Channel>(channel: C, payload: RequestChannels[C]['request']) => Promise<RequestChannels[C]['response']>

/** A text that is being said. */
export interface SpokenText {
  /** The next of its sound: 16 kHz, one channel. Resolves once the host has it and all before it. */
  sound(piece: Int16Array): Promise<void>
  /** What was said, as heard and as it is to be used. Both are empty where nothing was. */
  finish(): Promise<SpeechText>
  /** Throws it away. */
  cancel(): void
}

export interface SoundWriter {
  readonly encoding: SoundForm['encoding']
  readonly write: (samples: Int16Array) => Uint8Array
}

/** The samples as they are. */
export const PCM16: SoundWriter = {
  encoding: 'pcm16',
  write: (samples) => new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength)
}

/** The most samples in one request: 10 seconds, well under what the host takes. */
const MOST_AT_ONCE = 160_000

/**
 * Says a text to the host that `on` leads to. One piece is on its way at a
 * time, and what is heard meanwhile goes as the next, so a slow connection
 * falls no further behind than one answer takes. A piece is let go of as it is
 * sent.
 */
export function sayTo(on: Promise<AskSpeech>, { encoding, write }: SoundWriter): SpokenText {
  const started = on.then((ask) => ask('speech:start', { form: { encoding, rate: 16_000, channels: 1 } }))
  // Said by whichever call comes next.
  started.catch(() => undefined)
  let waiting: Int16Array[] = []
  let going: Promise<void> | null = null
  let isCancelled = false
  const send = async (): Promise<void> => {
    const [ask, { id }] = await Promise.all([on, started])
    while (waiting.length > 0) {
      const next = joined(waiting)
      waiting = []
      for (let from = 0; from < next.length && !isCancelled; from += MOST_AT_ONCE) {
        await ask('speech:sound', { id, sound: write(next.subarray(from, from + MOST_AT_ONCE)) })
      }
    }
    going = null
  }
  return {
    sound(piece) {
      if (isCancelled) return Promise.resolve()
      waiting.push(piece)
      // One that failed stays failed: what comes after it has a hole before it.
      return (going ??= send())
    },
    async finish() {
      const [ask, { id }] = await Promise.all([on, started])
      return ask('speech:finish', { id })
    },
    cancel() {
      isCancelled = true
      waiting = []
      // One that is over already is thrown away as well.
      void Promise.all([on, started]).then(([ask, { id }]) => ask('speech:cancel', { id })).catch(() => undefined)
    }
  }
}

function joined(pieces: readonly Int16Array[]): Int16Array {
  const [first] = pieces
  if (first !== undefined && pieces.length === 1) return first
  const whole = new Int16Array(pieces.reduce((length, piece) => length + piece.length, 0))
  let at = 0
  for (const piece of pieces) {
    whole.set(piece, at)
    at += piece.length
  }
  return whole
}
