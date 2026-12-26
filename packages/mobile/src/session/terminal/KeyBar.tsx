import { useEffect, useRef, useState } from 'react'
import { type GestureResponderEvent, Pressable, ScrollView, View } from 'react-native'
import Animated, { useAnimatedStyle, useSharedValue } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { tick } from '../../../modules/terminal/src'
import { Icon, type IconName } from '../../components/Icon'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { useAppNavigation } from '../../navigation/types'
import { makeStyles, radius, space, TOUCH } from '../../theme'
import { clock } from '../clock'
import { ANSWERS, type BarKey, heldBy, keysOf } from './bar'
import type { Modifiers } from './modifiers'
import { type Direction, Stick } from './stick'
import type { Stroke } from './strokes'
import { barKeys } from './typing'

const GAP = 6

/** How high the bar is, over what the phone keeps for itself at its foot. */
export const BAR_HEIGHT = 2 * TOUCH + 3 * GAP + 1

interface KeyBarProps {
  /** Whether the session can be typed into now. */
  live: boolean
  modifiers: Modifiers
  onStroke: (stroke: Stroke) => void
  onPaste: () => void
  /** Opens the message box, where the session takes messages. */
  onMessage: (() => void) | null
}

/** The keys a terminal needs that a phone's keyboard has not: those that answer a prompt, and the user's own under them. */
export function KeyBar({ live, modifiers, onStroke, onPaste, onMessage }: KeyBarProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { bottom } = useSafeAreaInsets()
  const own = useStore(barKeys)
  const standings = useStore(modifiers.standings)
  useEffect(() => modifiers.keep(heldBy(own)), [modifiers, own])
  const press = ({ does }: BarKey) => {
    if (does === 'paste') onPaste()
    else if ('holds' in does) modifiers.tap(does.holds)
    else onStroke(does)
  }
  const drawn = (key: BarKey, fills = false) => {
    const standing = typeof key.does === 'object' && 'holds' in key.does ? standings[key.does.holds] : null
    return (
      <Key key={key.id} of={key} fills={fills} live={live} held={standing !== null && standing !== 'off'} locked={standing === 'locked'} onPress={press} />
    )
  }
  return (
    <View style={[styles.bar, { paddingBottom: bottom + GAP }]}>
      <View style={styles.row}>{ANSWERS.map((key) => drawn(key, true))}</View>
      <View style={styles.row}>
        <ScrollView
          horizontal
          showsHorizontalScrollIndicator={false}
          keyboardShouldPersistTaps="always"
          style={styles.own}
          contentContainerStyle={styles.keys}
        >
          {keysOf(own).map((key) => drawn(key))}
          <IconKey icon="gear" label="Arrange keys" onPress={() => navigation.navigate('TerminalKeys')} />
        </ScrollView>
        <Arrows live={live} onStep={(key) => onStroke({ key })} />
        {onMessage && <IconKey icon="pencil" label="Write a message" live={live} onPress={onMessage} />}
      </View>
    </View>
  )
}

/** How long a key is held before it goes on, and how often it does then, in ms. */
const REPEATS_AFTER_MS = 350
const REPEATS_MS = 55

interface KeyProps {
  of: BarKey
  /** Whether it shares its row's width. */
  fills: boolean
  live: boolean
  held: boolean
  locked: boolean
  onPress: (key: BarKey) => void
}

function Key({ of, fills, live, held, locked, onPress }: KeyProps) {
  const styles = useStyles()
  const callOff = useRef<(() => void) | null>(null)
  const press = useRef(onPress)
  useEffect(() => {
    press.current = onPress
  })
  const stop = () => {
    callOff.current?.()
    callOff.current = null
  }
  useEffect(() => stop, [])
  useEffect(() => {
    if (!live) stop()
  }, [live])
  const goOn = () => {
    press.current(of)
    callOff.current = clock.after(REPEATS_MS, goOn)
  }
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={of.name}
      accessibilityState={{ disabled: !live, selected: held }}
      disabled={!live}
      onPress={() => onPress(of)}
      onPressOut={stop}
      {...(of.repeats && { onLongPress: goOn, delayLongPress: REPEATS_AFTER_MS })}
      style={({ pressed }) => [
        styles.key,
        fills && styles.fills,
        held && styles.held,
        pressed && styles.pressed,
        !live && styles.off
      ]}
    >
      <Text mono size="secondary" tone={held ? 'accentText' : 'fg'} style={locked && styles.locked}>
        {of.label}
      </Text>
    </Pressable>
  )
}

interface IconKeyProps {
  icon: IconName
  label: string
  live?: boolean
  onPress: () => void
}

function IconKey({ icon, label, live = true, onPress }: IconKeyProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: !live }}
      disabled={!live}
      onPress={onPress}
      style={({ pressed }) => [styles.key, pressed && styles.pressed, !live && styles.off]}
    >
      <Icon name={icon} size={18} tone="fgMuted" />
    </Pressable>
  )
}

/** How far its mark follows the finger, in dp. */
const REACH = 9

/** One key for the four arrows, to hold and slide. */
function Arrows({ live, onStep }: { live: boolean; onStep: (direction: Direction) => void }) {
  const styles = useStyles()
  const step = useRef(onStep)
  useEffect(() => {
    step.current = onStep
  })
  const [stick] = useState(
    () =>
      new Stick(clock, (direction) => {
        step.current(direction)
        tick()
      })
  )
  const [held, setHeld] = useState(false)
  const from = useRef({ x: 0, y: 0 })
  const [x, y] = [useSharedValue(0), useSharedValue(0)]
  const follows = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }, { translateY: y.value }] }))
  useEffect(() => () => stick.end(), [stick])
  useEffect(() => {
    if (!live) stick.end()
  }, [live, stick])
  const end = () => {
    stick.end()
    setHeld(false)
    x.set(0)
    y.set(0)
  }
  const start = ({ nativeEvent: { pageX, pageY } }: GestureResponderEvent) => {
    from.current = { x: pageX, y: pageY }
    setHeld(true)
  }
  const move = ({ nativeEvent: { pageX, pageY } }: GestureResponderEvent) => {
    const [dx, dy] = [pageX - from.current.x, pageY - from.current.y]
    if (live) stick.move(dx, dy)
    const reach = Math.min(1, REACH / Math.max(1, Math.hypot(dx, dy)))
    x.set(dx * reach)
    y.set(dy * reach)
  }
  return (
    <View
      accessible
      accessibilityLabel="Arrows"
      accessibilityHint="Hold and slide"
      accessibilityState={{ disabled: !live }}
      accessibilityActions={ARROW_ACTIONS}
      onAccessibilityAction={({ nativeEvent }) => {
        if (live) onStep(nativeEvent.actionName as Direction)
      }}
      onStartShouldSetResponder={() => live}
      onResponderGrant={start}
      onResponderMove={move}
      onResponderRelease={end}
      onResponderTerminate={end}
      onResponderTerminationRequest={() => false}
      style={[styles.key, held && styles.held, !live && styles.off]}
    >
      <Animated.View style={follows}>
        <Icon name="arrows" size={20} tone={held ? 'accentText' : 'fg'} />
      </Animated.View>
    </View>
  )
}

const ARROW_ACTIONS = [
  { name: 'up', label: 'Up' },
  { name: 'down', label: 'Down' },
  { name: 'left', label: 'Left' },
  { name: 'right', label: 'Right' }
]

const useStyles = makeStyles(({ colors }) => ({
  bar: { gap: GAP, paddingTop: GAP, backgroundColor: colors.bg, borderTopWidth: 1, borderTopColor: colors.border },
  row: { flexDirection: 'row', gap: GAP, paddingHorizontal: space.sm },
  own: { flex: 1 },
  keys: { gap: GAP },
  key: {
    minWidth: TOUCH,
    height: TOUCH,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: 10,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceRaised
  },
  fills: { flex: 1, minWidth: 0, paddingHorizontal: 0 },
  held: { borderColor: colors.accent, backgroundColor: colors.accentSoft },
  locked: { textDecorationLine: 'underline' },
  pressed: { backgroundColor: colors.hover },
  off: { opacity: 0.4 }
}))
