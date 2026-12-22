import * as Clipboard from 'expo-clipboard'
import { useEffect, useState } from 'react'
import { Share, View } from 'react-native'
import { makeStyles, radius, space } from '../theme'
import { Button } from './Button'
import { Text } from './Text'

/** How long a button says "Copied". */
const SAID = 2_000

/** A line to take somewhere else: a key, or a command. `what` names it for a screen reader. */
export function CopyBlock({ text, what, share = false }: { text: string; what: string; share?: boolean }) {
  const styles = useStyles()
  const [copied, setCopied] = useState(0)
  useEffect(() => {
    if (copied === 0) return
    const timer = setTimeout(() => setCopied(0), SAID)
    return () => clearTimeout(timer)
  }, [copied])
  const copy = async () => {
    await Clipboard.setStringAsync(text)
    setCopied((times) => times + 1)
  }
  return (
    <View style={styles.group}>
      <View style={styles.block}>
        <Text size="meta" mono selectable accessibilityLabel={`${what}: ${text}`}>
          {text}
        </Text>
      </View>
      <View style={styles.buttons}>
        <Button
          small
          icon={copied ? 'check' : 'copy'}
          label={copied ? 'Copied' : 'Copy'}
          onPress={() => void copy()}
        />
        {share && (
          // A share sheet the user closes is no failure, and its error has nothing for them to do.
          <Button small icon="share" label="Share" onPress={() => void Share.share({ message: text }).catch(() => {})} />
        )}
      </View>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  group: { gap: space.md },
  block: {
    paddingHorizontal: 14,
    paddingVertical: space.md,
    backgroundColor: colors.surfaceSunken,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.well
  },
  buttons: { flexDirection: 'row', gap: 10 }
}))
