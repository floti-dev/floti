import { requireNativeModule } from 'expo'

/**
 * The microphone. One listening is open at a time. It ends by itself, and at
 * once, as the app goes behind, the phone is locked, a call comes in, or the
 * system takes the microphone, and once five seconds of sound were not taken.
 * The sound is in memory only.
 */
export interface NativeMicrophone {
  /** Opens it, once the user has allowed it. Answers the listening's number. */
  open(): Promise<number>
  /** The next of its sound, once it is heard: a tenth of a second or less at 16 kHz, one channel, as signed 16-bit samples, little-endian. Null once it is over. */
  next(listening: number): Promise<Uint8Array | null>
  /** Closes it at once. What it heard before is still to be had from `next`. */
  close(listening: number): void
}

export const nativeMicrophone: NativeMicrophone = requireNativeModule<NativeMicrophone>('FlotiMicrophone')
