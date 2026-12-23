import { Camera } from 'expo-camera'
import { useCallback, useEffect, useState } from 'react'
import { AppState } from 'react-native'

/** Asks for the camera where the system still lets the app ask. Answers whether it may be used. */
export async function askForCamera(): Promise<boolean> {
  const now = await Camera.getCameraPermissionsAsync()
  return now.granted || (now.canAskAgain && (await Camera.requestCameraPermissionsAsync()).granted)
}

/** Whether the camera may be used, asked for at once and looked at again when the user comes back from the settings. */
export function useCamera(): boolean | null {
  const [allowed, setAllowed] = useState<boolean | null>(null)
  const look = useCallback((look: () => Promise<boolean>) => {
    look().then(setAllowed, () => setAllowed(false))
  }, [])
  useEffect(() => {
    look(askForCamera)
    const listening = AppState.addEventListener('change', (state) => {
      if (state === 'active') look(async () => (await Camera.getCameraPermissionsAsync()).granted)
    })
    return () => listening.remove()
  }, [look])
  return allowed
}
