import { useEffect } from 'react'
import Animated, {
  cancelAnimation,
  Easing,
  useAnimatedStyle,
  useSharedValue,
  withRepeat,
  withTiming
} from 'react-native-reanimated'
import Svg, { Path } from 'react-native-svg'
import { useReducedMotion, useTheme } from '../theme'

/** Something is under way. It stands still for a user who asked for less motion. */
export function Spinner({ size = 18 }: { size?: number }) {
  const { colors } = useTheme()
  const reduced = useReducedMotion()
  const turn = useSharedValue(0)
  useEffect(() => {
    if (reduced) return
    turn.value = withRepeat(withTiming(360, { duration: 900, easing: Easing.linear }), -1)
    return () => {
      cancelAnimation(turn)
      turn.value = 0
    }
  }, [reduced, turn])
  const turned = useAnimatedStyle(() => ({ transform: [{ rotate: `${turn.value}deg` }] }))
  return (
    <Animated.View style={[{ width: size, height: size }, turned]}>
      <Svg width={size} height={size} viewBox="0 0 20 20" fill="none" stroke={colors.accent} strokeWidth={(1.5 * 20) / size}>
        <Path d="M10 3a7 7 0 1 1-7 7" strokeLinecap="round" />
      </Svg>
    </Animated.View>
  )
}
