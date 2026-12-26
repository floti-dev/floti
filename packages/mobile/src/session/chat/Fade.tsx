import { StyleSheet } from 'react-native'
import Svg, { Defs, LinearGradient, Rect, Stop } from 'react-native-svg'
import { useTheme } from '../../theme'

/** How high it is, in dp. */
export const FADE = 30

/** What scrolls out at the top of the chat goes into the page. */
export function Fade() {
  const { bg } = useTheme().colors
  return (
    <Svg width="100%" height={FADE} pointerEvents="none" style={styles.fade}>
      <Defs>
        <LinearGradient id="fade" x1="0" y1="0" x2="0" y2="1">
          <Stop offset="0" stopColor={bg} stopOpacity={1} />
          <Stop offset="1" stopColor={bg} stopOpacity={0} />
        </LinearGradient>
      </Defs>
      <Rect width="100%" height={FADE} fill="url(#fade)" />
    </Svg>
  )
}

const styles = StyleSheet.create({ fade: { position: 'absolute', top: 0, left: 0, right: 0 } })
