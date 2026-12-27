import { createContext, type ReactNode, use, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Keyboard, type StyleProp, StyleSheet, useWindowDimensions, View, type ViewStyle } from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import Animated, { Easing, type SharedValue, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import { scheduleOnRN } from 'react-native-worklets'
import { makeStyles, motion, useReducedMotion } from '../theme'
import { beside, type Walk } from './walk'

const TIMING = { duration: motion.page, easing: Easing.bezier(...motion.curve) }

const putKeyboardAway = () => Keyboard.dismiss()

/** What is left to the phone's own back at each edge of the screen, in dp. */
const EDGE = 24
/** How far a finger goes sideways before it moves the page. What scrolls sideways has taken it by then. */
const SLOP = 14
/** How much of a page it is moved by to go to the next. */
const ENOUGH = 0.3
/** How fast a shorter move does, in dp a second. */
const FLING = 450

interface Paged {
  /** Where the row of pages is, in pages. */
  readonly at: SharedValue<number>
  readonly slot: number
  readonly width: number
}

const PagedContext = createContext<Paged | null>(null)

const RestsContext = createContext(true)

/** Whether the row of pages rests, as it does where there is none. */
export const useRests = (): boolean => use(RestsContext)

interface PagerProps {
  walk: Walk
  /** The user went to the page beside the one on show. */
  onTurn: (key: string) => void
  /** The row rests, and pages may be mounted. */
  onRest: () => void
  children: (key: string) => ReactNode
}

/**
 * The pages side by side, one on show. A swipe goes to the next, but what
 * scrolls sideways in a page keeps the finger: a native view that takes it
 * cancels this gesture, which is why it is made with `Gesture` and not a hook,
 * whose gesture no native view cancels.
 */
export function Pager({ walk, onTurn, onRest, children }: PagerProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const window = useWindowDimensions()
  const [width, setWidth] = useState(window.width)
  const { slot } = walk
  const at = useSharedValue(slot)
  const from = useSharedValue(0)
  const [before, after] = [beside(walk, -1), beside(walk, 1)]
  /** The slot a swipe has already set out for. */
  const swiped = useRef(slot)
  const turned = (key: string, to: number) => {
    swiped.current = to
    onTurn(key)
  }
  const rest = () => {
    // The page it was swiped to went meanwhile.
    if (swiped.current !== slot) {
      swiped.current = slot
      at.set(reduced ? slot : withTiming(slot, TIMING))
    }
    onRest()
  }
  const restNow = useRef(rest)
  useLayoutEffect(() => {
    restNow.current = rest
  })
  const [rested] = useState(() => () => restNow.current())
  useEffect(() => {
    if (swiped.current === slot) {
      if (reduced) rested()
      return
    }
    swiped.current = slot
    if (reduced) {
      at.set(slot)
      rested()
      return
    }
    at.set(
      withTiming(slot, TIMING, (finished) => {
        if (finished) scheduleOnRN(rested)
      })
    )
  }, [slot, at, reduced, rested])

  const pan = Gesture.Pan()
    .activeOffsetX([-SLOP, SLOP])
    .failOffsetY([-SLOP, SLOP])
    .maxPointers(1)
    .hitSlop({ left: -EDGE, right: -EDGE })
    .enabled(before !== null || after !== null)
    .onStart(({ translationX }) => {
      'worklet'
      from.set(at.get() + translationX / width)
      scheduleOnRN(putKeyboardAway)
    })
    .onUpdate(({ translationX }) => {
      'worklet'
      const to = from.get() - translationX / width
      const [first, last] = [before === null ? slot : slot - 1, after === null ? slot : slot + 1]
      const kept = Math.min(last, Math.max(first, to))
      // It gives a little where there is no more.
      at.set(kept + (to - kept) / (kept === slot ? 4 : Infinity))
    })
    .onEnd(({ velocityX }, whole) => {
      'worklet'
      const moved = at.get() - slot
      const flung = Math.abs(velocityX) > FLING && velocityX * moved < 0
      const back = Math.abs(velocityX) > FLING && velocityX * moved > 0
      const goes = whole && !back && (flung || Math.abs(moved) > ENOUGH)
      const key = goes ? (moved < 0 ? before : after) : null
      const to = key === null ? slot : slot + Math.sign(moved)
      if (reduced) at.set(to)
      else {
        at.set(
          withTiming(to, TIMING, (finished) => {
            if (finished) scheduleOnRN(rested)
          })
        )
      }
      if (key !== null) scheduleOnRN(turned, key, to)
    })

  return (
    <GestureDetector gesture={pan}>
      <View style={styles.pager} onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
        {walk.places.map((place) => (
          <Slot key={place.key} at={at} slot={place.slot} width={width} on={place.key === walk.on}>
            <RestsContext value={walk.rests}>{children(place.key)}</RestsContext>
          </Slot>
        ))}
      </View>
    </GestureDetector>
  )
}

function Slot({ at, slot, width, on, children }: Paged & { on: boolean; children: ReactNode }) {
  const styles = useStyles()
  const paged = useMemo(() => ({ at, slot, width }), [at, slot, width])
  const placed = useAnimatedStyle(() => ({
    transform: [{ translateX: (slot - at.get()) * width }],
    // What is pinned of the nearest lies over the other page.
    zIndex: Math.abs(slot - at.get()) <= 0.5 ? 1 : 0
  }))
  return (
    <Animated.View
      style={[styles.slot, placed]}
      accessibilityElementsHidden={!on}
      importantForAccessibility={on ? 'auto' : 'no-hide-descendants'}
    >
      <View pointerEvents="none" style={[styles.line, styles.before]} />
      <View pointerEvents="none" style={[styles.line, styles.after]} />
      <PagedContext value={paged}>{children}</PagedContext>
    </Animated.View>
  )
}

/**
 * What stays in its place while the pages under it move: a page's header and
 * what is at its foot. The nearest page's is the one seen. Outside a pager it
 * is a view as any other.
 */
export function Pinned({ style, children }: { style?: StyleProp<ViewStyle>; children: ReactNode }) {
  const paged = use(PagedContext)
  return paged ? (
    <InPager {...paged} style={style}>
      {children}
    </InPager>
  ) : (
    <View style={style}>{children}</View>
  )
}

function InPager({ at, slot, width, style, children }: Paged & { style?: StyleProp<ViewStyle>; children: ReactNode }) {
  const held = useAnimatedStyle(() => {
    const off = slot - at.get()
    return { opacity: Math.abs(off) <= 0.5 ? 1 : 0, transform: [{ translateX: -off * width }] }
  })
  return <Animated.View style={[style, held]}>{children}</Animated.View>
}

/** What goes dim as its page leaves its place, such as the message box. */
export function Dimmed({ style, children }: { style?: StyleProp<ViewStyle>; children: ReactNode }) {
  const paged = use(PagedContext)
  return paged ? (
    <Dimming {...paged} style={style}>
      {children}
    </Dimming>
  ) : (
    <View style={style}>{children}</View>
  )
}

function Dimming({ at, slot, style, children }: Paged & { style?: StyleProp<ViewStyle>; children: ReactNode }) {
  const dimmed = useAnimatedStyle(() => ({ opacity: 1 - Math.min(0.5, Math.abs(slot - at.get())) }))
  return <Animated.View style={[style, dimmed]}>{children}</Animated.View>
}

const useStyles = makeStyles(({ colors }) => ({
  pager: { flex: 1, overflow: 'hidden' },
  slot: { ...StyleSheet.absoluteFill, backgroundColor: colors.bg },
  // Between two pages, at both: the one that lies over the other draws it.
  line: { position: 'absolute', top: 0, bottom: 0, width: 1, backgroundColor: colors.border },
  before: { left: -1 },
  after: { right: -1 }
}))
