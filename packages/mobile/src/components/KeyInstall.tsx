import { useState } from 'react'
import { Pressable, View } from 'react-native'
import { installWays } from '../hosts/install'
import { usePhoneKey } from '../hosts/usePhoneKey'
import { makeStyles, radius, space, TOUCH } from '../theme'
import { CopyBlock } from './CopyBlock'
import { Section } from './Island'
import { Text } from './Text'

/** The phone's public key, and how to have a computer let it in. */
export function KeyInstall() {
  const styles = useStyles()
  const { key, failure } = usePhoneKey()
  const [chosen, setChosen] = useState(0)
  if (failure !== null) {
    return (
      <Section title="This phone's key">
        <Text size="secondary" tone="danger">
          The phone did not give its key. Unlock it and open this page again.
        </Text>
        <Text size="meta" tone="fgMuted" mono>
          {failure}
        </Text>
      </Section>
    )
  }
  if (!key) return null
  const ways = installWays(key.line)
  const way = ways[chosen]
  return (
    <>
      <Section title="This phone's key">
        <Text size="secondary" tone="fgMuted">
          The computer lets this phone in once it has this line. The private key never leaves this phone.
        </Text>
        <CopyBlock text={key.line} what="Public key" share />
        <View>
          <Text size="small" tone="fgSubtle">
            Fingerprint
          </Text>
          <Text size="meta" tone="fgMuted" mono selectable>
            {key.fingerprint}
          </Text>
        </View>
      </Section>
      <Section title="Add it to the computer">
        <View style={styles.choices} accessibilityRole="tablist">
          {ways.map(({ id, label }, index) => (
            <Pressable
              key={id}
              accessibilityRole="tab"
              accessibilityState={{ selected: index === chosen }}
              onPress={() => setChosen(index)}
              style={[styles.choice, index === chosen && styles.chosen]}
            >
              <Text size="small" tone={index === chosen ? 'fg' : 'fgSubtle'} style={styles.label}>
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
            <CopyBlock text={way.command} what="Command" share />
          </>
        )}
      </Section>
    </>
  )
}

const useStyles = makeStyles(({ colors }) => ({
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
