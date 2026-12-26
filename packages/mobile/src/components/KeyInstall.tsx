import type { ReactNode } from 'react'
import { View } from 'react-native'
import { type InstallWay, installWays } from '../hosts/install'
import { usePhoneKey } from '../hosts/usePhoneKey'
import type { PhoneKey } from '../native/keys'
import { makeStyles, space } from '../theme'
import { CopyBlock } from './CopyBlock'
import { Details } from './Details'
import { Segments } from './Segments'
import { Text } from './Text'

interface KeyInstallProps {
  /** What the computer is called in the text. */
  on: string
  chosen: InstallWay['id']
  onChoose: (way: InstallWay['id']) => void
  /** What stands under the command, given the phone's key. */
  children?: (key: PhoneKey) => ReactNode
}

/** The command that has a computer let this phone in, for each kind of computer. */
export function KeyInstall({ on, chosen, onChoose, children }: KeyInstallProps) {
  const styles = useStyles()
  const { key, failure } = usePhoneKey()
  if (failure !== null) {
    return (
      <View style={styles.group}>
        <Text tone="danger">This phone couldn’t read its key</Text>
        <Text size="secondary" tone="fgMuted">
          Unlock it, then open this page again.
        </Text>
        <Details>{failure}</Details>
      </View>
    )
  }
  if (!key) return null
  const ways = installWays(key.line, on)
  const way = ways.find(({ id }) => id === chosen)
  return (
    <View style={styles.group}>
      <Segments
        label="Computer"
        options={ways.map(({ id, label }) => ({ id, name: label }))}
        chosen={chosen}
        onChoose={(id) => {
          const next = ways.find((each) => each.id === id)
          if (next) onChoose(next.id)
        }}
      />
      {way && (
        <>
          <Text size="secondary" tone="fgMuted">
            {way.where}
          </Text>
          <CopyBlock text={way.command} what="Command" share oneLine />
        </>
      )}
      {children?.(key)}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  group: { gap: space.lg }
}))
