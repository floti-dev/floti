import { useState } from 'react'
import { View } from 'react-native'
import { pictures } from '../../modules/pictures/src'
import { MenuItem } from '../components/MenuItem'
import { Sheet } from '../components/Sheet'
import { useHost } from '../hosts'
import { attachmentOf } from '../native/pictures'
import type { PageProps } from '../navigation/types'
import { outboxOf } from '../session/chat/outbox'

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
  return (
    <Sheet title="Add pictures">
      <View>
        <MenuItem icon="picture" label="Photos" onPress={() => add((most) => pictures.choose(most))} />
        <MenuItem icon="camera" label="Camera" onPress={() => add(async () => [await pictures.take()].filter((each) => each !== null))} />
        {pastes && <MenuItem icon="paste" label="Paste" onPress={() => add(() => pictures.pasted())} />}
      </View>
    </Sheet>
  )
}
