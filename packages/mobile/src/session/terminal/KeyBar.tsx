import { type ReactNode, useEffect, useRef, useState } from 'react'
import { type GestureResponderEvent, Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import Animated, { useAnimatedStyle, useSharedValue } from 'react-native-reanimated'
import { tick } from '../../../modules/terminal/src'
import { Icon } from '../../components/Icon'
import { OwnSwipe } from '../../components/OwnSwipe'
import { useStore } from '../../hosts'
import { useAppNavigation } from '../../navigation/types'
import { control, makeStyles, radius, space, type Tone } from '../../theme'
import { clock } from '../clock'
import { ANSWERS, type BarKey, heldBy, keysOf, pagesOf } from './bar'
import { KeyFace } from './KeyFace'
import type { Modifiers } from './modifiers'
import { type Direction, Stick } from './stick'
import type { Stroke } from './strokes'
import { barKeys } from './typing'

/** Over the first row. */
const TOP = 6
/** How high the row of dots is, and nothing where there is one page. */
const DOTS = 14

/** The keys of a full row. */
const COLUMNS = 8
/** Those of the user's own that are in sight at once. */
const PAGE = 6

/** How high the keys are, with these of the user's own. `low`: they are in one row. */
export const barHeight = (own: readonly string[], low: boolean) =>
  TOP + (low ? 1 : 2) * control.key.touch + (pagesOf(keysWith(own), PAGE).length > 1 ? DOTS : 0)

/** What opens the page they are arranged on comes after the last of them. */
const ARRANGE = { id: 'arrange', label: '', icon: 'arrange', name: 'Arrange keys', does: 'arrange' } as const satisfies BarKey
const keysWith = (own: readonly string[]): readonly BarKey[] => [...keysOf(own), ARRANGE]

interface KeyBarProps {
  /** Whether the session can be typed into now. */
  live: boolean
  modifiers: Modifiers
  /** Whether something of the sheet stands over them. */
  under: boolean
  /** The phone is on its side: all of them are in one row. */
  low: boolean
  onStroke: (stroke: Stroke) => void
  onPaste: () => void
  /** Opens the message box, where the session takes messages. */
  onMessage: (() => void) | null
}

/** The keys a terminal needs that a phone's keyboard has not: those that answer a prompt, and the user's own under them. */
export function KeyBar({ live, modifiers, under, low, onStroke, onPaste, onMessage }: KeyBarProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const own = useStore(barKeys)
  const standings = useStore(modifiers.standings)
  useEffect(() => modifiers.keep(heldBy(own)), [modifiers, own])
  const press = ({ does }: BarKey) => {
    if (does === 'paste') onPaste()
    else if (does === 'arrange') navigation.navigate('TerminalKeys')
    else if (does === 'message') onMessage?.()
    else if ('holds' in does) modifiers.tap(does.holds)
    else onStroke(does)
  }
  const drawn = (key: BarKey) => {
    const standing = typeof key.does === 'object' && 'holds' in key.does ? standings[key.does.holds] : null
    return (
      <Key
        key={key.id}
        of={key}
        // Its page is the app's own, and opens whatever the session does.
        live={live || key.does === 'arrange'}
        held={standing !== null && standing !== 'off'}
        locked={standing === 'locked'}
        onPress={press}
      />
    )
  }
  const answers = ANSWERS.map((key) => (
    <View key={key.id} style={key.id === 'enter' ? styles.double : styles.single}>
      {/* Between the numbers, the letters and esc. */}
      {(key.id === 'y' || key.id === 'escape') && <View style={styles.between} />}
      {drawn(key)}
    </View>
  ))
  const others = (
    <>
      <Pages key={low ? 'low' : 'high'} keys={keysWith(own)} draw={drawn} wide={onMessage ? PAGE : COLUMNS - 1} low={low} />
      <Arrows live={live} onStep={(key) => onStroke({ key })} />
      {onMessage && drawn(MESSAGE)}
    </>
  )
  return (
    <View style={styles.bar}>
      {under && <View style={styles.edge} />}
      {low ? (
        <View style={styles.row}>
          <View style={styles.half}>{answers}</View>
          <View style={styles.half}>{others}</View>
        </View>
      ) : (
        <>
          <View style={styles.row}>{answers}</View>
          <View style={styles.row}>{others}</View>
        </>
      )}
    </View>
  )
}

const MESSAGE: BarKey = { id: 'message', label: '', icon: 'pencil', name: 'Write a message', does: 'message' }

interface PagesProps {
  keys: readonly BarKey[]
  draw: (key: BarKey) => ReactNode
  /** How many of the row's columns they have. */
  wide: number
  low: boolean
}

/** The user's own keys, a page at a time, with a dot for each page where there are several. */
function Pages({ keys, draw, wide, low }: PagesProps) {
  const styles = useStyles()
  const { width: screen } = useWindowDimensions()
  const [measured, setMeasured] = useState<number | null>(null)
  const [at, setAt] = useState(0)
  const width = measured ?? ((screen - 2 * space.sm) * wide) / COLUMNS / (low ? 2 : 1)
  const pages = pagesOf(keys, PAGE)
  const last = pages.length - 1
  return (
    <View style={{ flex: wide }}>
      <OwnSwipe>
        <ScrollView
          horizontal
          pagingEnabled
          showsHorizontalScrollIndicator={false}
          overScrollMode="never"
          keyboardShouldPersistTaps="always"
          scrollEventThrottle={32}
          onLayout={({ nativeEvent }) => setMeasured(nativeEvent.layout.width)}
          onScroll={({ nativeEvent }) => setAt(Math.round(nativeEvent.contentOffset.x / width))}
        >
          {pages.map((page, index) => (
            <View key={index} style={[styles.page, { width }]}>
              {page.map(draw)}
              {/* The last page's keys are no wider for being few. */}
              {page.length < PAGE && <View style={{ flex: PAGE - page.length }} />}
            </View>
          ))}
        </ScrollView>
      </OwnSwipe>
      {last > 0 && (
        // In the middle of the whole row, and not of the pages, unless other keys share that.
        <View style={[styles.dots, low ? { width, marginLeft: 0 } : { width: screen }]} pointerEvents="none">
          {pages.map((_, index) => (
            <View key={index} style={[styles.dot, index === Math.min(at, last) && styles.here]} />
          ))}
        </View>
      )}
    </View>
  )
}

/** How long a key is held before it goes on, and how often it does then, in ms. */
const REPEATS_AFTER_MS = 350
const REPEATS_MS = 55

interface KeyProps {
  of: BarKey
  live: boolean
  held: boolean
  locked: boolean
  onPress: (key: BarKey) => void
}

function Key({ of, live, held, locked, onPress }: KeyProps) {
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
  const enters = of.id === 'enter'
  const answers = enters || ANSWERS.includes(of)
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={locked ? `${of.name}, locked` : of.name}
      accessibilityState={{ disabled: !live, selected: held }}
      disabled={!live}
      onPress={() => onPress(of)}
      onPressOut={stop}
      {...(of.repeats && { onLongPress: goOn, delayLongPress: REPEATS_AFTER_MS })}
      style={styles.key}
    >
      {({ pressed }) => {
        const tone = !live ? 'off' : held ? 'bg' : answers ? 'fg' : 'soft'
        const fill = held
          ? pressed
            ? 'heldPressed'
            : 'held'
          : enters
            ? !live
              ? 'enterOff'
              : pressed
                ? 'enterPressed'
                : 'enter'
            : pressed
              ? 'pressed'
              : 'none'
        return (
          <Cap fill={fill} wide={enters}>
            <KeyFace label={of.label} icon={of.icon} tone={tone} />
            {locked && <View style={styles.lock} />}
          </Cap>
        )
      }}
    </Pressable>
  )
}

type Fill = 'none' | 'pressed' | 'enter' | 'enterPressed' | 'enterOff' | 'held' | 'heldPressed'

function Cap({ fill, wide = false, children }: { fill: Fill; wide?: boolean; children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={[styles.cap, wide && styles.wide]}>
      {/* One of its own for each fill: Android drops the corners of a ground that changes. */}
      <View key={fill} style={[styles.ground, styles[fill]]} />
      {children}
    </View>
  )
}

/** How far its mark follows the finger, in dp. */
const REACH = 4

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
    // The finger is its own, and turns no page.
    return true
  }
  const move = ({ nativeEvent: { pageX, pageY } }: GestureResponderEvent) => {
    const [dx, dy] = [pageX - from.current.x, pageY - from.current.y]
    if (live) stick.move(dx, dy)
    const reach = Math.min(1, REACH / Math.max(1, Math.hypot(dx, dy)))
    x.set(dx * reach)
    y.set(dy * reach)
  }
  const tone: Tone = !live ? 'off' : held ? 'fg' : 'soft'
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
      style={styles.key}
    >
      <Cap fill={held ? 'pressed' : 'none'}>
        <Animated.View style={follows}>
          <Icon name="arrows" size={24} tone={tone} />
        </Animated.View>
      </Cap>
    </View>
  )
}

const ARROW_ACTIONS = [
  { name: 'up', label: 'Up' },
  { name: 'down', label: 'Down' },
  { name: 'left', label: 'Left' },
  { name: 'right', label: 'Right' }
]

const useStyles = makeStyles(({ colors, fills, tones }) => ({
  bar: { paddingTop: TOP, paddingHorizontal: space.sm },
  edge: { position: 'absolute', top: 0, left: space.xl, right: space.xl, height: 1, backgroundColor: colors.border },
  row: { flexDirection: 'row' },
  half: { flex: 1, flexDirection: 'row' },
  single: { flex: 1, flexDirection: 'row' },
  double: { flex: 2, flexDirection: 'row' },
  between: { position: 'absolute', left: 0, top: 15, width: 1, height: 18, backgroundColor: colors.border },
  page: { flexDirection: 'row' },
  dots: {
    height: DOTS,
    marginLeft: -space.sm,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 5
  },
  dot: { width: 4, height: 4, borderRadius: radius.pill, backgroundColor: tones.off },
  here: { backgroundColor: colors.fg },
  key: { flex: 1, height: control.key.touch, alignItems: 'center', justifyContent: 'center' },
  cap: { minWidth: control.key.height, height: control.key.height, alignItems: 'center', justifyContent: 'center' },
  wide: { alignSelf: 'stretch', marginHorizontal: 3 },
  ground: { position: 'absolute', top: 0, bottom: 0, left: 0, right: 0, borderRadius: radius.key },
  none: {},
  pressed: { backgroundColor: fills.plain },
  enter: { backgroundColor: fills.strong },
  enterPressed: { backgroundColor: fills.pressed },
  enterOff: { backgroundColor: fills.faint },
  held: { backgroundColor: fills.main },
  heldPressed: { backgroundColor: fills.mainPressed },
  lock: { position: 'absolute', bottom: 5, width: 14, height: 2, borderRadius: radius.pill, backgroundColor: colors.bg }
}))
