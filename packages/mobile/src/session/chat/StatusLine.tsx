import { useEffect } from 'react'
import { View } from 'react-native'
import Animated, {
  cancelAnimation,
  Easing,
  type SharedValue,
  useAnimatedStyle,
  useSharedValue,
  withRepeat,
  withTiming
} from 'react-native-reanimated'
import { waitsOnLine } from '../../../../core/src/attention/waits'
import { Text } from '../../components/Text'
import { useNow } from '../../hosts'
import type { HostSession } from '../../runtime/types'
import { makeStyles, space, useReducedMotion } from '../../theme'

/** What the session is doing, under what was said: nothing while it is idle or does not say. */
export function StatusLine({ session }: { session: HostSession }) {
  const styles = useStyles()
  const { state, detail } = session
  if (state === 'working') return <Working since={session.since} />
  if (state !== 'waiting' && state !== 'error') return null
  return (
    <View style={styles.line} accessibilityLiveRegion="polite">
      <View style={[styles.dot, state === 'waiting' ? styles.waiting : styles.error]} />
      <Text size="small" tone={state === 'waiting' ? 'warn' : 'danger'} style={styles.text}>
        {state === 'waiting'
          ? detail === null
            ? 'Waiting for you'
            : waitsOnLine(detail)
          : ['Stopped on an error', detail].filter(Boolean).join(' · ')}
      </Text>
    </View>
  )
}

function Working({ since }: { since: number | null }) {
  const styles = useStyles()
  const now = useNow(1_000)
  return (
    <View style={styles.line} accessible accessibilityLabel="Working">
      <Dots />
      <Text size="small" tone="fgSubtle">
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

function Dots() {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const turn = useSharedValue(0)
  useEffect(() => {
    if (reduced) return
    turn.value = withRepeat(withTiming(1, { duration: 1_200, easing: Easing.linear }), -1)
    return () => {
      cancelAnimation(turn)
      turn.value = 0
    }
  }, [reduced, turn])
  return (
    <View style={styles.dots}>
      {[0, 1, 2].map((place) => (
        <Dot key={place} turn={turn} place={place} />
      ))}
    </View>
  )
}

function Dot({ turn, place }: { turn: SharedValue<number>; place: number }) {
  const styles = useStyles()
  const lit = useAnimatedStyle(() => {
    const at = (turn.value + 1 - place * 0.125) % 1
    return { opacity: at < 0.7 ? 0.25 + 0.75 * Math.sin((at / 0.7) * Math.PI) : 0.25 }
  })
  return <Animated.View style={[styles.beat, lit]} />
}

const useStyles = makeStyles(({ colors }) => ({
  line: { flexDirection: 'row', alignItems: 'center', gap: 10, minHeight: 22, paddingTop: 14 },
  text: { flexShrink: 1 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  waiting: { backgroundColor: colors.warn },
  error: { backgroundColor: colors.danger },
  dots: { flexDirection: 'row', gap: space.xs },
  beat: { width: 5, height: 5, borderRadius: 3, backgroundColor: colors.accent }
}))
