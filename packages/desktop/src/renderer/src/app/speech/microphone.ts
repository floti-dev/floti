import { hostOs } from '@floti/ui'
import pieces from './pieces.worklet.js?url&no-inline'

/** Why the microphone cannot be used, as a sentence for the user. */
export class NoMicrophone extends Error {}

export interface Microphone {
  /** Closes it, once the last of the sound was handed on. */
  close(): Promise<void>
}

export interface HeardFrom {
  /** The next of the sound: 16 kHz, one channel, 16-bit samples, about a tenth of a second. */
  onPiece: (sound: Int16Array) => void
  /** It was unplugged. */
  onGone: () => void
}

/** How long the last of the sound is waited for, from a sound system that may have stopped. */
const LAST_WITHIN_MS = 500
/** A headset takes seconds to be ready. After this long nothing comes any more. */
export const OPEN_WITHIN_MS = 10_000

const NOT_OPENED = 'The microphone could not be opened. Another program may be using it.'

/**
 * Opens the microphone called `name`, or the system's own for null or one that
 * is not there. It is always Floti's window that listens, whichever window the
 * words go to: a panel's own has no address, and is refused.
 *
 * `cancelled` turns it off at once, open or on its way, and one that takes too
 * long is given up. The system may still answer after either: what it gives
 * then is stopped as it comes.
 */
export async function openMicrophone(name: string | null, { onPiece, onGone }: HeardFrom, cancelled: AbortSignal): Promise<Microphone> {
  const over = new AbortController()
  const giveUp = (): void => over.abort(cancelled.reason)
  if (cancelled.aborted) giveUp()
  cancelled.addEventListener('abort', giveUp, { once: true })
  const deadline = setTimeout(() => over.abort(new NoMicrophone(NOT_OPENED)), OPEN_WITHIN_MS)
  let stream: MediaStream | null = null
  let context: AudioContext | null = null
  const stop = (): void => {
    for (const track of stream?.getTracks() ?? []) track.stop()
    if (context !== null && context.state !== 'closed') void context.close().catch(() => undefined)
  }
  const ended = new Promise<never>((_resolve, reject) => {
    const end = (): void => {
      stop()
      reject(over.signal.reason as Error)
    }
    if (over.signal.aborted) end()
    else over.signal.addEventListener('abort', end, { once: true })
  })
  ended.catch(() => undefined)
  const inTime = <T>(step: Promise<T>): Promise<T> => Promise.race([step, ended])
  try {
    const sound = await inTime(
      streamOf(name, over.signal).then((given) => {
        stream = given
        if (over.signal.aborted) stop()
        return given
      })
    )
    context = new AudioContext({ sampleRate: 16_000 })
    const open = context
    await inTime(open.audioWorklet.addModule(pieces))
    const node = new AudioWorkletNode(open, 'floti-pieces', { numberOfInputs: 1, numberOfOutputs: 0, channelCount: 1, channelCountMode: 'explicit' })
    let last: () => void = () => undefined
    const wasLast = new Promise<void>((resolve) => (last = resolve))
    node.port.onmessage = ({ data }: MessageEvent<{ sound: ArrayBuffer; isLast: boolean }>) => {
      if (data.sound.byteLength > 0) onPiece(new Int16Array(data.sound))
      if (data.isLast) last()
    }
    sound.getAudioTracks()[0]?.addEventListener('ended', onGone)
    open.createMediaStreamSource(sound).connect(node)
    await inTime(open.resume())
    return {
      async close() {
        node.port.postMessage(null)
        await Promise.race([wasLast, new Promise((resolve) => setTimeout(resolve, LAST_WITHIN_MS))])
        cancelled.removeEventListener('abort', giveUp)
        stop()
      }
    }
  } catch (error) {
    cancelled.removeEventListener('abort', giveUp)
    stop()
    throw error
  } finally {
    clearTimeout(deadline)
  }
}

const FORM: MediaTrackConstraints = { channelCount: 1, echoCancellation: false, noiseSuppression: false, autoGainControl: true }

async function streamOf(name: string | null, over: AbortSignal): Promise<MediaStream> {
  const { mediaDevices } = navigator
  const open = async (deviceId?: string): Promise<MediaStream> => {
    // Given up already, it is not asked for at all.
    over.throwIfAborted()
    return mediaDevices.getUserMedia({ audio: { ...FORM, ...(deviceId === undefined ? {} : { deviceId: { exact: deviceId } }) } })
  }
  try {
    const chosen = name === null ? undefined : (await inputs()).find(({ label }) => label === name)?.deviceId
    if (chosen === undefined) return await open()
    // It can go between the two.
    return await open(chosen).catch((error: unknown) => (isNamed(error, 'OverconstrainedError', 'NotFoundError') ? open() : Promise.reject(error as Error)))
  } catch (error) {
    throw new NoMicrophone(whyNot(error))
  }
}

const isNamed = (error: unknown, ...names: string[]): boolean => error instanceof DOMException && names.includes(error.name)

/** Why the system gave none, and where that is changed. */
export function whyNot(error: unknown): string {
  if (isNamed(error, 'NotFoundError')) return 'There is no microphone.'
  if (!isNamed(error, 'NotAllowedError')) return NOT_OPENED
  switch (hostOs()) {
    case 'win32':
      return 'Windows does not let Floti use the microphone. Allow it in Windows Settings, under Privacy & security, Microphone.'
    case 'darwin':
      return 'macOS does not let Floti use the microphone. Allow it in System Settings, under Privacy & Security, Microphone.'
    default:
      return 'The system does not let Floti use the microphone.'
  }
}

/** The microphones there are. Chromium lists the system's own choices again under other names, which are left out. */
async function inputs(): Promise<MediaDeviceInfo[]> {
  const found = await navigator.mediaDevices.enumerateDevices()
  return found.filter(({ kind, deviceId, label }) => kind === 'audioinput' && label !== '' && deviceId !== 'default' && deviceId !== 'communications')
}

/** Their names, each once. */
export const microphoneNames = async (): Promise<string[]> => [...new Set((await inputs()).map(({ label }) => label))]
