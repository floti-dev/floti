import { Pressable, View } from 'react-native'
import { Button } from '../../components/Button'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { makeStyles, space } from '../../theme'
import type { Outbox, Outgoing } from './outbox'
import { Bubble } from './RowView'

interface PendingProps {
  items: readonly Outgoing[]
  outbox: Outbox
  /** Whether the host is there to be asked. */
  live: boolean
}

/** The texts on their way to the session, after what was said in it. */
export function Pending({ items, outbox, live }: PendingProps) {
  const styles = useStyles()
  return items.map((item) => (
    <View key={item.key} style={styles.item}>
      <Bubble>
        <Text selectable numberOfLines={8} style={styles.text}>
          {item.text}
        </Text>
      </Bubble>
      <Stands item={item} outbox={outbox} live={live} />
    </View>
  ))
}

function Stands({ item: { key, standing, behindTyping, cancelling, reason }, outbox, live }: { item: Outgoing } & Omit<PendingProps, 'items'>) {
  const styles = useStyles()
  if (standing === 'sending' || standing === 'queued' || standing === 'sent') {
    const says = standing === 'sent' ? 'Sent' : behindTyping ? 'Queued behind typing in the terminal' : 'Queued'
    return (
      <View style={styles.line}>
        <Icon name={standing === 'sent' ? 'check' : 'clock'} size={13} tone="fgSubtle" />
        <Text size="meta" tone="fgSubtle" accessibilityLiveRegion="polite">
          {says}
        </Text>
        {standing === 'queued' && live && !cancelling && (
          <Pressable accessibilityRole="button" hitSlop={{ top: 14, bottom: 14, left: 8, right: 16 }} onPress={() => outbox.cancel(key)}>
            <Text size="meta" tone="fgMuted" style={styles.link}>
              Cancel
            </Text>
          </Pressable>
        )}
      </View>
    )
  }
  const says = { unknown: 'It may not have been sent.', failed: reason ?? 'Not sent.', dropped: 'Not sent. The session ended.' }
  return (
    <>
      <Text size="small" tone={standing === 'unknown' ? 'warn' : 'danger'} accessibilityLiveRegion="polite" style={styles.says}>
        {says[standing]}
      </Text>
      <View style={styles.choices}>
        <Button small label="Remove" onPress={() => outbox.dismiss(key)} />
        {standing !== 'dropped' && <Button small label="Send again" disabled={!live} onPress={() => outbox.sendAgain(key)} />}
      </View>
    </>
  )
}

const useStyles = makeStyles(() => ({
  item: { alignItems: 'flex-end', gap: 5, paddingTop: space.lg },
  text: { lineHeight: 22 },
  line: { minHeight: 18, flexDirection: 'row', alignItems: 'center', gap: 5 },
  link: { textDecorationLine: 'underline' },
  says: { textAlign: 'right' },
  choices: { flexDirection: 'row', gap: space.sm, paddingTop: 3 }
}))
