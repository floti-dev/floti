import { useState } from 'react'
import { View } from 'react-native'
import { downloadSize } from '../../../core/src/speech/size'
import { Button, Buttons } from '../components/Button'
import { Details } from '../components/Details'
import { Facts } from '../components/Facts'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useStore } from '../hosts'
import type { PageProps } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { talkingOf } from '../speech/useTalk'
import { space } from '../theme'

/** Offers to turn speech to text on, which its host downloads once. */
export function SpeechSheet({ navigation, route }: PageProps<'Speech'>) {
  const host = useHost(route.params.hostId)
  return host ? <Offer host={host} onGone={() => navigation.goBack()} /> : null
}

function Offer({ host, onGone }: { host: HostRuntime; onGone: () => void }) {
  const name = useHostDetails(host)?.name
  const { speech } = talkingOf(host)
  const { bytes = 0, here = 0 } = useStore(speech.state)?.speech ?? {}
  const [asking, setAsking] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const isHere = here >= bytes
  const turnOn = () => {
    setAsking(true)
    setFailure(null)
    speech
      .turnOn()
      .then(onGone, (error: unknown) => setFailure(error instanceof Error ? error.message : String(error)))
      .finally(() => setAsking(false))
  }
  return (
    <Sheet title="Speech to text">
      <Facts facts={[isHere ? null : downloadSize(bytes), name && `Runs on ${name}`]} size="secondary" />
      {failure !== null && (
        <View style={{ gap: space.sm }}>
          <Text tone="danger">Couldn’t turn it on</Text>
          <Details>{failure}</Details>
        </View>
      )}
      <Buttons>
        <Button kind="primary" label={isHere ? 'Turn on' : 'Download'} disabled={asking} onPress={turnOn} />
        <Button kind="quiet" label="Cancel" onPress={onGone} />
      </Buttons>
    </Sheet>
  )
}
