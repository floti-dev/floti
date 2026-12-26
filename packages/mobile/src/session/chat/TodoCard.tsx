import { useEffect, useRef } from 'react'
import { useWindowDimensions, View } from 'react-native'
import Animated, { Easing, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import type { TodoItem, TodoState } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Icon } from '../../components/Icon'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { type Colors, control, makeStyles, motion, space, useReducedMotion } from '../../theme'

/** The agent's to-do list as it stands. */
export function TodoCard({ todos }: { todos: readonly TodoItem[] }) {
  const styles = useStyles()
  const done = todos.filter(({ state }) => state === 'done').length
  return (
    <View>
      <View style={styles.head}>
        <Text size="label" tone="fgMuted" accessibilityRole="header">
          To-dos
        </Text>
        <Text size="small" tone="fgSubtle">{`${done} of ${todos.length} done`}</Text>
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
const MARK = 14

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
      <View style={[styles.mark, { marginTop: (LINE * fontScale - MARK) / 2 }]}>
        <TodoMark state={state} />
      </View>
      <Text size="secondary" tone={TONES[state]} style={[styles.text, state === 'done' && styles.struck]}>
        {text}
      </Text>
    </Animated.View>
  )
}

/** Where a to-do stands, as the marks of the sessions say it: a tick, an open ring under way, and a thin closed one. */
export function TodoMark({ state }: { state: TodoState }) {
  if (state === 'done') return <Icon name="check" size={MARK} tone="fgMuted" />
  return <StateDot session={{ state: state === 'now' ? 'working' : 'idle' }} size={MARK} />
}

const useStyles = makeStyles(() => ({
  head: { flexDirection: 'row', alignItems: 'center', gap: space.sm, marginBottom: 2 },
  todo: { flexDirection: 'row', alignItems: 'flex-start', gap: control.leadGap, paddingVertical: 5 },
  mark: { width: control.lead, alignItems: 'center' },
  text: { flex: 1, minWidth: 0 },
  struck: { textDecorationLine: 'line-through' }
}))
