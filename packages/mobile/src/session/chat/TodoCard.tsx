import { useEffect, useRef } from 'react'
import { useWindowDimensions, View } from 'react-native'
import Animated, { Easing, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import type { TodoItem, TodoState } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { type Colors, makeStyles, motion, radius, space, useReducedMotion } from '../../theme'

/** The agent's to-do list as it stands. */
export function TodoCard({ todos }: { todos: readonly TodoItem[] }) {
  const styles = useStyles()
  const done = todos.filter(({ state }) => state === 'done').length
  return (
    <View style={styles.card}>
      <View style={styles.head}>
        <Text size="label" tone="fgSubtle" accessibilityRole="header">
          To-dos
        </Text>
        <Text size="meta" tone="fgSubtle">{`${done} of ${todos.length} done`}</Text>
      </View>
      {todos.map((todo, index) => (
        // By its place: two may say the same.
        <Todo key={index} todo={todo} />
      ))}
    </View>
  )
}

const TONES: Record<TodoState, keyof Colors> = { pending: 'fgMuted', now: 'fg', done: 'fgSubtle' }
const SPOKEN: Record<TodoState, string> = { pending: 'to do', now: 'now', done: 'done' }

/** The height of a to-do's line at the usual text size, whose middle its mark sits at. */
const LINE = 20
const TICK = 16

/** One to-do, which fades in again when its state changes. */
function Todo({ todo: { text, state } }: { todo: TodoItem }) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { fontScale } = useWindowDimensions()
  const shown = useSharedValue(1)
  const before = useRef(state)
  useEffect(() => {
    if (before.current === state) return
    before.current = state
    if (reduced) return
    shown.value = 0.3
    shown.value = withTiming(1, { duration: motion.quick, easing: Easing.bezier(...motion.curve) })
  }, [state, reduced, shown])
  const fading = useAnimatedStyle(() => ({ opacity: shown.value }))
  return (
    <Animated.View accessible accessibilityLabel={`${text}, ${SPOKEN[state]}`} style={[styles.todo, fading]}>
      <View style={[styles.tick, styles[state], { marginTop: (LINE * fontScale - TICK) / 2 }]}>
        {state === 'done' && <Icon name="check" size={11} tone="success" />}
        {state === 'now' && <View style={styles.dot} />}
      </View>
      <Text size="secondary" tone={TONES[state]} style={[styles.text, state === 'done' && styles.struck]}>
        {text}
      </Text>
    </Animated.View>
  )
}

const useStyles = makeStyles(({ colors, tints }) => ({
  card: {
    paddingTop: 10,
    paddingHorizontal: space.md,
    paddingBottom: space.sm,
    backgroundColor: colors.surface,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island
  },
  head: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', marginBottom: space.xs },
  todo: { flexDirection: 'row', alignItems: 'flex-start', gap: 10, paddingVertical: space.xs },
  tick: {
    width: TICK,
    height: TICK,
    alignItems: 'center',
    justifyContent: 'center',
    borderWidth: 1.5,
    borderRadius: TICK / 2
  },
  pending: { borderColor: colors.fgSubtle },
  now: { borderColor: colors.accent },
  done: { borderColor: tints.done },
  dot: { width: 6, height: 6, borderRadius: 3, backgroundColor: colors.accent },
  text: { flex: 1, minWidth: 0 },
  struck: { textDecorationLine: 'line-through', textDecorationColor: colors.borderStrong }
}))
