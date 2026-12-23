import { Linking } from 'react-native'
import { Button } from './Button'
import { Empty } from './Empty'

/** In place of the camera, which the user keeps from the app. */
export function CameraOff() {
  return (
    <Empty
      title="Camera access is off"
      action={<Button small label="Open settings" onPress={() => void Linking.openSettings()} />}
    />
  )
}
