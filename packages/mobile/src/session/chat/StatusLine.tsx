import { useEffect } from 'react'
import { View } from 'react-native'
import Animated, {
  cancelAnimation,
  Easing,
  useAnimatedStyle,
  useSharedValue,
  withRepeat,
  withTiming
} from 'react-native-reanimated'
import { Facts } from '../../components/Facts'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { useNow } from '../../hosts'
import type { HostSession } from '../../runtime/types'
import { control, makeStyles, useReducedMotion } from '../../theme'
import { doingSays, lasting } from '../../../../core/src/chat/summary'
import type { SessionDoing } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** What the session is doing, under what was said: nothing while it is idle or waits on its own work, does not say, or asks something, which is told over the message box. */
export function StatusLine({ session }: { session: HostSession }) {
  const styles = useStyles()
  const { state, detail } = session
  if (state === 'working') {
    return session.doing === undefined ? <Working since={session.since} /> : <Before doing={session.doing} progress={session.progress} />
  }
  if (state !== 'error') return null
  return (
    <View style={styles.line} accessibilityLiveRegion="polite">
      <View style={styles.lead}>
        <StateDot session={session} />
      </View>
      <Text size="secondary" tone="danger" style={styles.text}>
        {['Stopped on an error', detail].filter(Boolean).join(': ')}
      </Text>
    </View>
  )
}

function Working({ since }: { since: number | null }) {
  const styles = useStyles()
  const now = useNow(1_000)
  return (
    <View style={styles.line} accessible accessibilityLabel="Working">
      <View style={styles.lead}>
        <Turning />
      </View>
      <Facts size="secondary" facts={['Working', since === null ? null : lasting(now - since)]} />
    </View>
  )
}

/** What a local model does before it answers. */
function Before({ doing, progress }: { doing: SessionDoing; progress: number | undefined }) {
  const styles = useStyles()
  const says = doingSays(doing)
  const percent = doing.kind === 'readingMessage' && progress !== undefined ? `${progress}%` : null
  return (
    <View style={styles.line} accessible accessibilityLabel={percent === null ? says : `${says}, ${percent}`}>
      <View style={styles.lead}>
        <Turning />
      </View>
      <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.text}>
        {says}
      </Text>
      {percent !== null && (
        <Text size="small" tone="fgMuted" mono>
          {percent}
        </Text>
      )}
    </View>
  )
}

/** The mark of a session that works, turning. It stands still for a user who asked for less motion. */
function Turning() {
  const reduced = useReducedMotion()
  const turn = useSharedValue(0)
  useEffect(() => {
    if (reduced) return
    turn.value = withRepeat(withTiming(360, { duration: 1_200, easing: Easing.linear }), -1)
    return () => {
      cancelAnimation(turn)
      turn.value = 0
    }
  }, [reduced, turn])
  const turned = useAnimatedStyle(() => ({ transform: [{ rotate: `${turn.value}deg` }] }))
  return (
    <Animated.View style={turned}>
      <StateDot session={{ state: 'working' }} />
    </Animated.View>
  )
}

const useStyles = makeStyles(() => ({
  line: { flexDirection: 'row', alignItems: 'center', gap: control.leadGap, minHeight: 22, paddingTop: 14 },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flexShrink: 1 }
}))
