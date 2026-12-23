import { useIsFocused } from '@react-navigation/native'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { type LayoutChangeEvent, Pressable, ScrollView, type ScrollViewInstance, View } from 'react-native'
import { Icon } from '../components/Icon'
import { STATE_TONES, STATE_WORDS } from '../components/Marks'
import { Text } from '../components/Text'
import { useStore } from '../hosts'
import { familyOf } from '../hosts/family'
import { calledOf } from '../hosts/home'
import { useOpenInFamily } from '../navigation/family'
import type { HostRuntime, HostSession } from '../runtime/types'
import { makeStyles, radius, space, TOUCH, useReducedMotion, useTheme } from '../theme'

interface FamilyStripProps {
  runtime: HostRuntime
  sessionId: number
  /** Whether what the sessions are doing is known as it is now. */
  live: boolean
}

/** The session's running parent and children, each a tap away, or nothing for a session with none. */
export function FamilyStrip({ runtime, sessionId, live }: FamilyStripProps) {
  const styles = useStyles()
  const { list } = useStore(runtime.sessions)
  const known = useLastWith(list, sessionId)
  const family = useMemo(() => familyOf(list, sessionId, known), [list, sessionId, known])
  const open = useOpenInFamily(runtime)
  const { strip, onStrip, onScroll, onCurrent } = useInView()
  if (family.length === 0) return null
  return (
    <ScrollView
      ref={strip}
      horizontal
      showsHorizontalScrollIndicator={false}
      onLayout={onStrip}
      onScroll={onScroll}
      scrollEventThrottle={32}
      style={[styles.strip, !live && styles.away]}
      contentContainerStyle={styles.chips}
    >
      {family.map((session) => {
        const current = session.id === sessionId
        return (
          <View key={session.id} onLayout={current ? onCurrent : undefined}>
            <Chip session={session} current={current} live={live} onPress={() => open(session.id)} />
          </View>
        )
      })}
    </ScrollView>
  )
}

interface ChipProps {
  session: HostSession
  current: boolean
  live: boolean
  onPress: () => void
}

function Chip({ session, current, live, onPress }: ChipProps) {
  const styles = useStyles()
  const { colors } = useTheme()
  const isCommand = session.command !== null
  const name = calledOf(session)
  const tone = STATE_TONES[session.state]
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={live ? `${name}, ${STATE_WORDS[session.state]}` : name}
      accessibilityState={{ selected: current }}
      onPress={onPress}
      style={styles.touch}
    >
      {({ pressed }) => (
        <View style={[styles.chip, current && styles.current, pressed && !current && styles.pressed]}>
          {isCommand ? (
            <Icon name="terminal" size={14} tone="fgMuted" />
          ) : (
            tone && <View style={[styles.dot, { backgroundColor: colors[tone] }]} />
          )}
          <Text size="small" tone={current ? 'fg' : 'fgMuted'} mono={isCommand} numberOfLines={1} style={styles.name}>
            {name}
          </Text>
        </View>
      )}
    </Pressable>
  )
}

/** The last list `sessionId` was in, which says who is over it once it has ended. */
function useLastWith(list: readonly HostSession[], sessionId: number): readonly HostSession[] {
  const [last, setLast] = useState(list)
  const newer = list !== last && list.some(({ id }) => id === sessionId)
  if (newer) setLast(list)
  return newer ? list : last
}

/** Scrolls the strip as far as shows the current chip: when either is laid out, and when its page is come back to. */
function useInView() {
  const strip = useRef<ScrollViewInstance>(null)
  const at = useRef({ offset: 0, width: 0, chip: null as { x: number; width: number } | null })
  const reduced = useReducedMotion()
  const focused = useIsFocused()
  const show = useCallback((animated: boolean) => {
    const { offset, width, chip } = at.current
    if (chip === null || width === 0) return
    const [first, last] = [chip.x + chip.width + space.lg - width, chip.x - space.lg]
    const x = Math.max(0, Math.min(Math.max(offset, first), last))
    if (Math.abs(x - offset) >= 1) strip.current?.scrollTo({ x, animated })
  }, [])
  useEffect(() => {
    if (focused) show(!reduced)
  }, [focused, reduced, show])
  return {
    strip,
    onStrip: ({ nativeEvent }: LayoutChangeEvent) => {
      at.current.width = nativeEvent.layout.width
      show(false)
    },
    onScroll: ({ nativeEvent }: { nativeEvent: { contentOffset: { x: number } } }) => {
      at.current.offset = nativeEvent.contentOffset.x
    },
    onCurrent: ({ nativeEvent }: LayoutChangeEvent) => {
      at.current.chip = nativeEvent.layout
      show(false)
    }
  }
}

const useStyles = makeStyles(({ colors }) => ({
  // It is as high as its chips are to the touch: a list cuts off a touch area that reaches past it.
  strip: { flexGrow: 0, height: TOUCH, opacity: 1 },
  away: { opacity: 0.5 },
  chips: { paddingHorizontal: space.lg, gap: space.sm },
  touch: { height: TOUCH, minWidth: TOUCH, justifyContent: 'center' },
  chip: {
    height: 32,
    maxWidth: 200,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 6,
    paddingHorizontal: space.md,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.pill,
    backgroundColor: colors.bg
  },
  current: { borderColor: colors.borderStrong, backgroundColor: colors.surfaceRaised },
  pressed: { backgroundColor: colors.hover },
  dot: { width: 6, height: 6, borderRadius: 3 },
  name: { flexShrink: 1 }
}))
