import { createContext, type ReactNode, use, useState } from 'react'
import { type LayoutChangeEvent, Pressable, View } from 'react-native'
import Animated, { Easing, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import { scheduleOnRN } from 'react-native-worklets'
import { Icon } from '../../components/Icon'
import { makeStyles, motion, space, useReducedMotion } from '../../theme'

/** Which rows the user opened or closed, kept while a row is scrolled away. */
export interface OpenRows {
  readonly rows: Map<string, boolean>
  /** Told when a row begins to change its height, and when it has. */
  changing(): void
  changed(): void
}

export const OpenRowsContext = createContext<OpenRows>({ rows: new Map(), changing() {}, changed() {} })

const TIMING = { duration: motion.quick, easing: Easing.bezier(...motion.curve) }

interface ExpandableProps {
  /** Names it among the chat's rows. */
  id: string
  /** What it says to a screen reader. */
  label: string
  /** Whether it stands open until the user says. */
  initially?: boolean
  head: ReactNode
  headStyle?: object
  /** Made when it is first opened. */
  children: () => ReactNode
}

/** A line that opens onto what is under it. */
export function Expandable({ id, label, initially = false, head, headStyle, children }: ExpandableProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { rows, changing, changed } = use(OpenRowsContext)
  const [open, setOpen] = useState(() => rows.get(id) ?? initially)
  // What is under it stays until it has closed.
  const [there, setThere] = useState(open)
  const height = useSharedValue(0)
  const shown = useSharedValue(open ? 1 : 0)

  const settled = (nowOpen: boolean) => {
    if (!nowOpen) setThere(false)
    changed()
  }
  const move = (to: 0 | 1) => {
    shown.value = withTiming(to, TIMING, (finished) => {
      if (finished) scheduleOnRN(settled, to === 1)
    })
  }
  const toggle = () => {
    const next = !open
    rows.set(id, next)
    setOpen(next)
    changing()
    if (reduced) {
      shown.value = next ? 1 : 0
      setThere(next)
      requestAnimationFrame(changed)
    } else if (!next) move(0)
    else if (there) move(1)
    // Otherwise it opens once its height is known.
    else setThere(true)
  }
  const measured = ({ nativeEvent }: LayoutChangeEvent) => {
    const first = height.value === 0
    height.value = nativeEvent.layout.height
    if (first && open && shown.value === 0) move(1)
  }
  const body = useAnimatedStyle(() =>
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
        hitSlop={{ top: 3, bottom: 3 }}
        style={({ pressed }) => [styles.head, headStyle, pressed && styles.pressed]}
      >
        {head}
        <Animated.View style={turned}>
          <Icon name="chevron" size={14} tone="fgSubtle" />
        </Animated.View>
      </Pressable>
      {there && (
        <Animated.View style={[styles.body, body]}>
          <View onLayout={measured} style={styles.inner}>
            {children()}
          </View>
        </Animated.View>
      )}
    </>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  head: { minHeight: 42, flexDirection: 'row', alignItems: 'center', gap: 9, paddingLeft: 11, paddingRight: 10 },
  pressed: { backgroundColor: colors.hover },
  body: { overflow: 'hidden' },
  inner: { flexShrink: 0, paddingBottom: space.xs / 4 }
}))
