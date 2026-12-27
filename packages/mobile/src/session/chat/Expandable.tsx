import { createContext, type ReactNode, use, useEffect, useRef, useState } from 'react'
import { type LayoutChangeEvent, Pressable, View } from 'react-native'
import Animated, { Easing, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import { scheduleOnRN } from 'react-native-worklets'
import { Icon } from '../../components/Icon'
import { useStore } from '../../hosts'
import { control, makeStyles, motion, radius, space, useReducedMotion } from '../../theme'
import { Glyph, type GlyphName } from '../Glyph'
import { Opening } from '../../../../core/src/chat/opening'

/** Which rows the user opened or closed, kept while a row is scrolled away. */
export interface OpenRows {
  readonly rows: Map<string, boolean>
  /** Told when a row begins to change its height, and when it has: once each, in turns. */
  changing(): void
  changed(): void
}

export const OpenRowsContext = createContext<OpenRows>({ rows: new Map(), changing() {}, changed() {} })

/** Calls `then` once what was just drawn has its place. */
export function afterLayout(then: () => void): void {
  requestAnimationFrame(() => requestAnimationFrame(then))
}

/** How far a press reaches past the text at each side. */
const REACH = 10

const TIMING = { duration: motion.quick, easing: Easing.bezier(...motion.curve) }

interface ExpandableProps {
  /** Names it among the chat's rows. */
  id: string
  /** What it says to a screen reader. */
  label: string
  /** Whether it stands open until the user says. */
  initially?: boolean
  glyph: GlyphName
  head: ReactNode
  /** Made when it is first opened. */
  children: () => ReactNode
}

/** A line that opens onto what is under it. */
export function Expandable({ id, label, initially = false, glyph, head, children }: ExpandableProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { rows, changing, changed } = use(OpenRowsContext)
  const [height, shown] = [useSharedValue(0), useSharedValue((rows.get(id) ?? initially) ? 1 : 0)]
  const [opening] = useState(() => {
    const arrived = (at: 0 | 1) => line.arrived(at)
    const line = new Opening(rows.get(id) ?? initially, {
      move: (to, atOnce) => {
        shown.value = atOnce
          ? to
          : withTiming(to, TIMING, (finished) => {
              if (finished) scheduleOnRN(arrived, to)
            })
      },
      moving: (on) => (on ? changing() : afterLayout(changed))
    })
    return line
  })
  const { open, there, body } = useStore(opening.view)
  useEffect(() => () => opening.gone(), [opening])

  const toggle = () => {
    opening.press(reduced)
    rows.set(id, opening.view.get().open)
  }
  const whole = useRef(0)
  const measured = ({ nativeEvent }: LayoutChangeEvent) => {
    whole.current = nativeEvent.layout.height
    height.value = whole.current
    opening.measured()
  }
  const grown = ({ nativeEvent }: LayoutChangeEvent) => {
    if (whole.current > 0 && nativeEvent.layout.height >= whole.current - 1) opening.grown()
  }
  const bodyStyle = useAnimatedStyle(() =>
    // Once open it is as high as what is in it, which may open too.
    shown.value === 1 ? { height: 'auto', opacity: 1 } : { height: height.value * shown.value, opacity: shown.value }
  )
  const turned = useAnimatedStyle(() => ({ transform: [{ rotate: `${shown.value * 90}deg` }] }))
  return (
    <>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={label}
        accessibilityState={{ expanded: open }}
        onPress={toggle}
        style={styles.line}
      >
        {({ pressed }) => (
          <>
            <View style={[styles.ground, pressed && styles.pressed]} />
            <View style={styles.lead}>
              <Glyph name={glyph} />
            </View>
            <View style={styles.head}>{head}</View>
            <Animated.View style={[styles.chevron, turned]}>
              <Icon name="chevron" size={16} tone={pressed ? 'fgMuted' : 'fgSubtle'} />
            </Animated.View>
          </>
        )}
      </Pressable>
      {there && (
        <Animated.View key={body} onLayout={grown} style={[styles.body, bodyStyle]}>
          <View onLayout={measured} style={styles.inner}>
            {children()}
          </View>
        </Animated.View>
      )}
    </>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  line: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: control.leadGap },
  // Always there: Android drops the corners of a ground given only at the press.
  ground: {
    position: 'absolute',
    top: 0,
    bottom: 0,
    left: -REACH,
    right: -REACH,
    borderRadius: radius.key,
    backgroundColor: fills.plain,
    opacity: 0
  },
  pressed: { opacity: 1 },
  lead: { width: control.lead, alignItems: 'center' },
  head: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: 5 },
  // Its point ends where the text does.
  chevron: { marginRight: -3 },
  // As wide as a press on a line in it.
  body: { overflow: 'hidden', marginHorizontal: -REACH, paddingHorizontal: REACH },
  inner: { flexShrink: 0, paddingBottom: space.xs / 4 }
}))
