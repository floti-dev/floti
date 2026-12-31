import { type ReactNode, useEffect } from 'react'
import { View } from 'react-native'
import Animated, {
  cancelAnimation,
  Easing,
  useAnimatedStyle,
  useSharedValue,
  withRepeat,
  withTiming
} from 'react-native-reanimated'
import Svg, { Circle } from 'react-native-svg'
import { Facts } from '../../components/Facts'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { useNow } from '../../hosts'
import type { HostSession } from '../../runtime/types'
import { control, makeStyles, useReducedMotion, useTheme } from '../../theme'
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
        <BeforeRing share={percent === null ? null : (progress ?? 0) / 100} />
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

const RING = 14
const LINE = 2

/** Filled as far as the message is read, and where that is not known a quarter of it, turning. */
function BeforeRing({ share }: { share: number | null }) {
  const { tones, fills } = useTheme()
  const r = (RING - LINE) / 2
  const round = 2 * Math.PI * r
  const ring = { cx: RING / 2, cy: RING / 2, r, fill: 'none', strokeWidth: LINE }
  const drawn = (
    <Svg width={RING} height={RING}>
      <Circle {...ring} stroke={fills.strong} />
      <Circle {...ring} stroke={tones.fg} strokeDasharray={[round * (share ?? 0.25), round]} transform={`rotate(-90 ${RING / 2} ${RING / 2})`} />
    </Svg>
  )
  return share === null ? <Spun>{drawn}</Spun> : drawn
}

/** The mark of a session that works, turning. */
function Turning() {
  return (
    <Spun>
      <StateDot session={{ state: 'working' }} />
    </Spun>
  )
}

/** Turns what is in it. It stands still for a user who asked for less motion. */
function Spun({ children }: { children: ReactNode }) {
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
    <Animated.View style={turned}>{children}</Animated.View>
  )
}

const useStyles = makeStyles(() => ({
  line: { flexDirection: 'row', alignItems: 'center', gap: control.leadGap, minHeight: 22, paddingTop: 14 },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flexShrink: 1 }
}))
