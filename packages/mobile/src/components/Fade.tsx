import { StyleSheet } from 'react-native'
import Svg, { Defs, LinearGradient, Rect, Stop } from 'react-native-svg'
import { useTheme } from '../theme'

/** How high the one under a header is, in dp. */
export const FADE = 30

interface FadeProps {
  /** `up` is under a header, and `down` over what stands at the foot. */
  toward: 'up' | 'down'
  /** All it covers, in dp. */
  height?: number
  /** How much of that it takes to be the page's own colour, which the rest is. */
  over?: number
}

/** What scrolls out at an end goes into the page. It lies at the top of what it is in, and takes no touch. */
export function Fade({ toward, height = FADE, over = height }: FadeProps) {
  const { bg } = useTheme().colors
  const up = toward === 'up'
  return (
    <Svg width="100%" height={height} pointerEvents="none" style={styles.fade}>
      <Defs>
        <LinearGradient id="melt" x1="0" y1={up ? '1' : '0'} x2="0" y2={up ? '0' : '1'}>
          <Stop offset="0" stopColor={bg} stopOpacity={0} />
          <Stop offset={over / height} stopColor={bg} stopOpacity={1} />
        </LinearGradient>
      </Defs>
      <Rect width="100%" height={height} fill="url(#melt)" />
    </Svg>
  )
}

const styles = StyleSheet.create({ fade: { position: 'absolute', top: 0, left: 0, right: 0 } })
