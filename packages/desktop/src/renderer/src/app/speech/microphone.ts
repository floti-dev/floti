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

/**
 * Opens the microphone called `name`, or the system's own for null or one that
 * is not there. It is always Floti's window that listens, whichever window the
 * words go to: a panel's own has no address, and is refused.
 */
export async function openMicrophone(name: string | null, { onPiece, onGone }: HeardFrom): Promise<Microphone> {
  const stream = await streamOf(name)
  const stop = (): void => {
    for (const track of stream.getTracks()) track.stop()
  }
  let context: AudioContext | null = null
  try {
    context = new AudioContext({ sampleRate: 16_000 })
    const open = context
    await open.audioWorklet.addModule(pieces)
    const node = new AudioWorkletNode(open, 'floti-pieces', { numberOfInputs: 1, numberOfOutputs: 0, channelCount: 1, channelCountMode: 'explicit' })
    let last: () => void = () => undefined
    const ended = new Promise<void>((resolve) => (last = resolve))
    node.port.onmessage = ({ data }: MessageEvent<{ sound: ArrayBuffer; isLast: boolean }>) => {
      if (data.sound.byteLength > 0) onPiece(new Int16Array(data.sound))
      if (data.isLast) last()
    }
    stream.getAudioTracks()[0]?.addEventListener('ended', onGone)
    open.createMediaStreamSource(stream).connect(node)
    await open.resume()
    return {
      async close() {
        node.port.postMessage(null)
        await Promise.race([ended, new Promise((resolve) => setTimeout(resolve, LAST_WITHIN_MS))])
        stop()
        await open.close()
      }
    }
  } catch (error) {
    stop()
    void context?.close()
    throw error
  }
}

const FORM: MediaTrackConstraints = { channelCount: 1, echoCancellation: false, noiseSuppression: false, autoGainControl: true }

async function streamOf(name: string | null): Promise<MediaStream> {
  const { mediaDevices } = navigator
  const open = (deviceId?: string): Promise<MediaStream> =>
    mediaDevices.getUserMedia({ audio: { ...FORM, ...(deviceId === undefined ? {} : { deviceId: { exact: deviceId } }) } })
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
  if (!isNamed(error, 'NotAllowedError')) return 'The microphone could not be opened. Another program may be using it.'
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
