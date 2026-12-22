import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { type InstallWay, installWays } from '../hosts/install'
import { usePhoneKey } from '../hosts/usePhoneKey'
import type { PhoneKey } from '../native/keys'
import { makeStyles, radius, space, TOUCH } from '../theme'
import { CopyBlock } from './CopyBlock'
import { Details } from './Details'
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
      <View style={styles.choices} accessibilityRole="tablist">
        {ways.map(({ id, label }) => (
          <Pressable
            key={id}
            accessibilityRole="tab"
            accessibilityState={{ selected: id === chosen }}
            onPress={() => onChoose(id)}
            style={[styles.choice, id === chosen && styles.chosen]}
          >
            <Text size="small" tone={id === chosen ? 'fg' : 'fgSubtle'} style={styles.label}>
              {label}
            </Text>
          </Pressable>
        ))}
      </View>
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

const useStyles = makeStyles(({ colors }) => ({
  group: { gap: space.lg },
  choices: {
    flexDirection: 'row',
    padding: 3,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceSunken
  },
  choice: {
    flex: 1,
    minHeight: TOUCH,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: space.xs,
    borderRadius: radius.island
  },
  chosen: { backgroundColor: colors.surfaceRaised },
  label: { textAlign: 'center' }
}))
