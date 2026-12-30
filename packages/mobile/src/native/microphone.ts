import { Camera } from 'expo-camera'
import { nativeMicrophone } from '../../modules/microphone/src'
import type { HeardFrom } from '../../../core/src/speech/talking'
import { openMicrophone } from '../speech/microphone'

export const openPhoneMicrophone = (from: HeardFrom, cancelled: AbortSignal) => openMicrophone(nativeMicrophone, from, cancelled)

/** Whether the user lets the app use it. It asks nobody. */
export const mayUseMicrophone = async (): Promise<boolean> => (await Camera.getMicrophonePermissionsAsync()).granted

/** Asks for it where the system still lets the app ask. Answers whether it may be used. */
export async function askForMicrophone(): Promise<boolean> {
  const now = await Camera.getMicrophonePermissionsAsync()
  return now.granted || (now.canAskAgain && (await Camera.requestMicrophonePermissionsAsync()).granted)
}
