import type { NativeMicrophone } from '../../modules/microphone/src'
import type { HeardFrom, Microphone } from '../../../core/src/speech/talking'

const NOT_OPENED = 'The microphone could not be opened. Another app may be using it.'

/** Opens the phone's microphone, and hands on what it hears until it is closed. */
export async function openMicrophone(native: NativeMicrophone, { onPiece, onGone }: HeardFrom, cancelled: AbortSignal): Promise<Microphone> {
  const listening = await native.open().catch(() => {
    throw new Error(NOT_OPENED)
  })
  let closing = false
  const close = () => {
    closing = true
    native.close(listening)
  }
  if (cancelled.aborted) close()
  else cancelled.addEventListener('abort', close, { once: true })
  const hear = async () => {
    for (;;) {
      const piece = await native.next(listening)
      if (piece === null) break
      onPiece(samplesOf(piece))
    }
    if (!closing) onGone()
  }
  const heard = hear().catch(() => {
    if (!closing) onGone()
  })
  return {
    async close() {
      close()
      await heard
    }
  }
}

/** Copied, as samples begin at an even byte. */
const samplesOf = (bytes: Uint8Array): Int16Array => new Int16Array(bytes.slice().buffer)
