import { useFocusEffect, useIsFocused } from '@react-navigation/native'
import { CameraView } from 'expo-camera'
import * as Clipboard from 'expo-clipboard'
import { useCallback, useRef, useState } from 'react'
import { View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Button } from '../components/Button'
import { CameraOff } from '../components/CameraOff'
import { Empty } from '../components/Empty'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHosts } from '../hosts'
import { whatToDo } from '../hosts/code'
import { useCamera } from '../native/camera'
import { readCode } from '../native/core'
import type { PageProps } from '../navigation/types'
import { makeStyles, radius, space } from '../theme'

/** Adds a host by the code its computer shows. */
export function AddHostScreen({ navigation }: PageProps<'AddHost'>) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  const hosts = useHosts()
  const [said, setSaid] = useState<string | null>(null)
  // The camera reads a code many times before the page has gone.
  const going = useRef(false)
  useFocusEffect(
    useCallback(() => {
      going.current = false
      setSaid(null)
    }, [])
  )
  const read = (text: string) => {
    if (going.current) return
    const next = whatToDo(readCode(text), hosts)
    if ('says' in next) {
      setSaid(next.says)
      return
    }
    going.current = true
    setSaid(null)
    if ('add' in next) {
      navigation.navigate('Connecting', { code: next.add })
      return
    }
    hosts.renew(next.renew, next.code)
    navigation.popTo('Host', { hostId: next.renew })
  }
  const paste = () => void Clipboard.getStringAsync().then(read, () => setSaid('Couldn’t paste'))
  return (
    <>
      <PageHeader title="Add a host" />
      <View style={[styles.page, { paddingBottom: Math.max(space.lg, bottom + space.sm) }]}>
        <Scanner onRead={read} />
        <Text size="secondary" tone="warn" style={styles.said} accessibilityLiveRegion="polite">
          {said ?? ''}
        </Text>
        <View style={styles.actions}>
          <Button label="Paste code" onPress={paste} />
          <Button label="Advanced options" onPress={() => navigation.navigate('AddHostByAddress')} />
        </View>
      </View>
    </>
  )
}

/** What the camera sees, while the page is in front. */
function Scanner({ onRead }: { onRead: (text: string) => void }) {
  const styles = useStyles()
  const allowed = useCamera()
  const focused = useIsFocused()
  const [broken, setBroken] = useState(false)
  return (
    <View style={styles.camera}>
      {allowed === false && <CameraOff />}
      {allowed && broken && <Empty title="The camera didn’t open" />}
      {allowed && !broken && focused && (
        <CameraView
          style={styles.fill}
          accessibilityLabel="Camera"
          barcodeScannerSettings={{ barcodeTypes: ['qr'] }}
          onBarcodeScanned={({ data }) => onRead(data)}
          onMountError={() => setBroken(true)}
        />
      )}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  page: { flex: 1, width: '100%', maxWidth: 640, alignSelf: 'center', paddingHorizontal: space.lg, paddingTop: space.md },
  camera: {
    flex: 1,
    justifyContent: 'center',
    overflow: 'hidden',
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceSunken
  },
  fill: { flex: 1 },
  said: { textAlign: 'center', paddingVertical: space.md },
  actions: { gap: 10 }
}))
