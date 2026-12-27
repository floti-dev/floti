import { useState } from 'react'
import { View } from 'react-native'
import { pictures } from '../../modules/pictures/src'
import { CameraOff } from '../components/CameraOff'
import { MenuItem } from '../components/MenuItem'
import { Sheet } from '../components/Sheet'
import { useHost } from '../hosts'
import { askForCamera } from '../native/camera'
import { attachmentOf } from '../native/pictures'
import type { PageProps } from '../navigation/types'
import { outboxOf } from '../session/chat/outboxes'

/** Where the pictures of a session's next message come from. */
export function AddPicturesSheet({ navigation, route }: PageProps<'AddPictures'>) {
  const { hostId, sessionId } = route.params
  const host = useHost(hostId)
  const [pastes] = useState(() => pictures.canPaste())
  const add = (choose: (most: number) => Promise<readonly string[]>) => {
    navigation.goBack()
    if (!host) return
    const outbox = outboxOf(host, sessionId)
    choose(outbox.room).then(
      (addresses) => outbox.attach(addresses, attachmentOf),
      () => outbox.notAdded()
    )
  }
  const [refused, setRefused] = useState(false)
  // Once the app may use the camera, Android wants it asked for the camera's own app too.
  const take = () =>
    void askForCamera().then((allowed) => {
      if (allowed) add(async () => [await pictures.take()].filter((each) => each !== null))
      else setRefused(true)
    })
  if (refused) {
    return (
      <Sheet title="Add pictures" onBack={() => setRefused(false)}>
        <CameraOff />
      </Sheet>
    )
  }
  return (
    <Sheet title="Add pictures">
      <View>
        <MenuItem icon="picture" label="Photos" onPress={() => add((most) => pictures.choose(most))} />
        {pastes && <MenuItem icon="paste" label="Paste" onPress={() => add(() => pictures.pasted())} />}
        <MenuItem icon="camera" label="Camera" onPress={take} />
      </View>
    </Sheet>
  )
}
