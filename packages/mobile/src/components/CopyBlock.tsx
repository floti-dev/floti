import { Share, View } from 'react-native'
import { makeStyles, radius, space } from '../theme'
import { Button } from './Button'
import { useWellFill } from './ground'
import { Text } from './Text'
import { useCopy } from './useCopy'

interface CopyBlockProps {
  text: string
  /** Names the text for a screen reader. */
  what: string
  share?: boolean
  /** Shows only its first line, cut at the end. The buttons take all of it. */
  oneLine?: boolean
}

/** A line to take somewhere else, such as a command. */
export function CopyBlock({ text, what, share = false, oneLine = false }: CopyBlockProps) {
  const styles = useStyles()
  return (
    <View style={styles.group}>
      <View style={[styles.block, { backgroundColor: useWellFill() }]}>
        <Text
          size="meta"
          mono
          // Android does not cut text that can be selected.
          selectable={!oneLine}
          numberOfLines={oneLine ? 1 : undefined}
          accessibilityLabel={`${what}: ${text}`}
        >
          {text}
        </Text>
      </View>
      <View style={styles.buttons}>
        <CopyButton text={text} />
        {share && (
          // A share sheet the user closes is no failure, and its error has nothing for them to do.
          <Button small icon="share" label="Share" onPress={() => void Share.share({ message: text }).catch(() => {})} />
        )}
      </View>
    </View>
  )
}

/** `main` is for a page that is there to copy it. */
export function CopyButton({ text, label = 'Copy', main = false }: { text: string; label?: string; main?: boolean }) {
  const { copied, copy } = useCopy(text)
  return <Button small={!main} kind={main ? 'primary' : 'plain'} icon={copied ? 'check' : 'copy'} label={copied ? 'Copied' : label} onPress={copy} />
}

const useStyles = makeStyles(() => ({
  group: { gap: space.md },
  block: {
    paddingHorizontal: space.lg,
    paddingVertical: 14,
    borderRadius: radius.field
  },
  buttons: { flexDirection: 'row', gap: 10 }
}))
