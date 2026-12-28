import { Pressable, View } from 'react-native'
import { Button } from '../../components/Button'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { Going } from '../../pictures/Attached'
import { makeStyles, space } from '../../theme'
import { type Outbox, type Outgoing, troubleOf } from '../../../../core/src/chat/outbox'
import { Bubble, SAID_LINE } from './RowView'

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
      <Bubble
        pictures={
          item.pictures.length > 0 ? (
            <Going pictures={item.pictures} />
          ) : (
            // Sent from elsewhere, and not here to be shown until the chat has it.
            item.pictureCount > 0 && (
              <Text size="small" tone="fgMuted">
                {item.pictureCount === 1 ? '1 picture' : `${item.pictureCount} pictures`}
              </Text>
            )
          )
        }
      >
        {item.text !== '' && (
          <Text size="chat" selectable numberOfLines={8} style={styles.text}>
            {item.text}
          </Text>
        )}
      </Bubble>
      <Stands item={item} outbox={outbox} live={live} />
    </View>
  ))
}

function Stands({ item, outbox, live }: { item: Outgoing } & Omit<PendingProps, 'items'>) {
  const styles = useStyles()
  const { key, standing, behindTyping, canSendNow, cancelling } = item
  if (standing === 'uploading' || standing === 'sending' || standing === 'queued' || standing === 'sent') {
    const says =
      standing === 'sent' ? 'Sent' : standing === 'uploading' ? 'Sending' : behindTyping ? 'Queued behind typing in the terminal' : 'Queued'
    return (
      <View style={styles.line}>
        <Icon name={standing === 'sent' ? 'check' : 'clock'} size={14} tone="fgSubtle" />
        <Text size="small" tone="fgSubtle" accessibilityLiveRegion="polite">
          {says}
        </Text>
        {canSendNow && live && (
          <Pressable accessibilityRole="button" hitSlop={{ top: 14, bottom: 14, left: 8, right: 4 }} style={styles.now} onPress={() => outbox.sendNow(key)}>
            <Text size="label" tone="fgMuted">
              Send now
            </Text>
          </Pressable>
        )}
        {(standing === 'uploading' || (standing === 'queued' && live && !cancelling)) && (
          <Pressable accessibilityRole="button" hitSlop={{ top: 14, bottom: 14, left: 8, right: 16 }} onPress={() => outbox.cancel(key)}>
            <Text size="label" tone="fgMuted">
              Cancel
            </Text>
          </Pressable>
        )}
      </View>
    )
  }
  const { says, unsure } = troubleOf(item)
  return (
    <>
      <Text size="small" tone={unsure ? 'warn' : 'danger'} accessibilityLiveRegion="polite" style={styles.says}>
        {says}
      </Text>
      <View style={styles.choices}>
        <Button small label="Remove" onPress={() => outbox.dismiss(key)} />
        {item.again && <Button small label="Send again" disabled={!live} onPress={() => outbox.sendAgain(key)} />}
      </View>
    </>
  )
}

const useStyles = makeStyles(() => ({
  item: { alignItems: 'flex-end', gap: 6, paddingTop: 14 },
  text: { lineHeight: SAID_LINE },
  line: { minHeight: 18, flexDirection: 'row', alignItems: 'center', gap: 6 },
  now: { paddingRight: 10 },
  says: { textAlign: 'right' },
  choices: { flexDirection: 'row', gap: space.sm, paddingTop: 3 }
}))
