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
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { useNow } from '../../hosts'
import type { HostSession } from '../../runtime/types'
import { control, makeStyles, useReducedMotion } from '../../theme'

/** What the session is doing, under what was said: nothing while it is idle or waits on its own work, does not say, or asks something, which is told over the message box. */
export function StatusLine({ session }: { session: HostSession }) {
  const styles = useStyles()
  const { state, detail } = session
  if (state === 'working') return <Working since={session.since} />
  if (state !== 'error') return null
  return (
    <View style={styles.line} accessibilityLiveRegion="polite">
      <View style={styles.lead}>
        <StateDot session={session} />
      </View>
      <Text size="secondary" tone="danger" style={styles.text}>
        {['Stopped on an error', detail].filter(Boolean).join(' · ')}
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
      <Text size="secondary" tone="fgMuted">
        {since === null ? 'Working' : `Working · ${lasting(now - since)}`}
      </Text>
    </View>
  )
}

/** `ms` as `42s`, `3m 05s` or `1h 12m`. */
function lasting(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1_000))
  const two = (n: number) => String(n).padStart(2, '0')
  if (seconds < 60) return `${seconds}s`
  if (seconds < 3_600) return `${Math.floor(seconds / 60)}m ${two(seconds % 60)}s`
  return `${Math.floor(seconds / 3_600)}h ${two(Math.floor(seconds / 60) % 60)}m`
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
