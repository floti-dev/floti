import { useState } from 'react'
import { useWindowDimensions, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Button } from '../components/Button'
import { OnSheet } from '../components/ground'
import { Icon, type IconName } from '../components/Icon'
import { StateDot } from '../components/Marks'
import { Text } from '../components/Text'
import { gridFor } from '../launch/draft'
import { whyNotStarted } from '../launch/reasons'
import type { Host, HostRuntime, Resumable, Resumed } from '../runtime/types'
import { control, makeStyles, radius, space } from '../theme'
import type { Ended } from './ending'
import { type Strip, StripOver } from './Strip'

interface EndedSheetProps {
  runtime: HostRuntime
  host: Host
  ended: Ended
  /** Before what it says of one that did not crash. */
  icon?: IconName
  /** What it is resumed by, or null where nothing can be. */
  resumable: Resumable | null
  /** Whether the host can be asked now. */
  live: boolean
  /** What stands over it, or null for one that is the only page. */
  strip: Strip | null
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
  /** Its conversation goes on in the session `id`. */
  onResumed: (id: number) => void
  /** Puts the session away. Null for one that is in no list. */
  onDismiss: (() => void) | null
}

/** At the foot of a session that has ended, in the message box's place: how it ended, and the way to go on with it. */
export function EndedSheet({ runtime, host, ended, icon, resumable, live, strip, showing, onResumed, onDismiss }: EndedSheetProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  const { width, height } = useWindowDimensions()
  const [resuming, setResuming] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const [resumed, setResumed] = useState<Resumed | null>(null)
  const resume = (session: Resumable) => {
    setResuming(true)
    setRefusal(null)
    runtime.resume(session, gridFor(width, height)).then(
      (now) => (now.warnings.length > 0 ? setResumed(now) : onResumed(now.id)),
      (error: unknown) => {
        setResuming(false)
        setRefusal(whyNotStarted(error, host))
      }
    )
  }
  if (resumed) {
    return (
      <OnSheet value={true}>
        <View style={[styles.sheet, { paddingBottom: bottom }]}>
          <View style={styles.column}>
            <Text size="secondary" style={styles.refusal}>
              Session resumed
            </Text>
            {resumed.warnings.map((warning) => (
              <Text key={warning} size="small" tone="warn" style={styles.refusal}>
                {warning}
              </Text>
            ))}
            <View style={styles.buttons}>
              <Button wide kind="primary" label="Open session" onPress={() => onResumed(resumed.id)} />
            </View>
          </View>
        </View>
      </OnSheet>
    )
  }
  return (
    <OnSheet value={true}>
      <View style={[styles.sheet, { paddingBottom: bottom }]}>
        <StripOver strip={strip} showing={showing} />
        <View style={styles.column}>
          <View accessible style={styles.says}>
            {(ended.crashed || icon) && (
              <View style={styles.lead}>
                {ended.crashed ? <StateDot session={{ state: 'crashed' }} /> : icon && <Icon name={icon} size={18} tone="fgMuted" />}
              </View>
            )}
            <Text size="secondary" style={styles.title}>
              {ended.title}
            </Text>
            {ended.detail !== null && (
              <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.detail}>
                {ended.detail}
              </Text>
            )}
          </View>
          {refusal !== null && (
            <Text size="small" tone="danger" accessibilityLiveRegion="polite" style={styles.refusal}>
              {refusal}
            </Text>
          )}
          {(resumable || onDismiss) && (
            <View style={styles.buttons}>
              {resumable && (
                <Button
                  wide
                  kind="primary"
                  label={resuming ? 'Resuming…' : 'Resume'}
                  disabled={!live || resuming}
                  onPress={() => resume(resumable)}
                />
              )}
              {onDismiss && <Button wide label="Dismiss" disabled={resuming} onPress={onDismiss} />}
            </View>
          )}
        </View>
      </View>
    </OnSheet>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  sheet: { backgroundColor: colors.surface, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
  column: {
    width: '100%',
    maxWidth: 640,
    alignSelf: 'center',
    gap: space.md,
    paddingHorizontal: space.lg,
    paddingTop: space.lg,
    paddingBottom: space.md
  },
  says: { flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingHorizontal: space.xs },
  lead: { width: control.lead, alignItems: 'center' },
  title: { flexShrink: 1 },
  detail: { flex: 1, minWidth: 0 },
  refusal: { marginHorizontal: space.xs },
  buttons: { flexDirection: 'row', gap: space.sm }
}))
