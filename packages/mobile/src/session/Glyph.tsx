import Svg, { Path } from 'react-native-svg'
import { Icon, type IconName } from '../components/Icon'
import { useTheme } from '../theme'

/** The chat's own glyphs, on the grid and with the stroke of the app's (`components/Icon`). */
const PATHS = {
  layers: ['M8 2 14 5.25 8 8.5 2 5.25z', 'M2 8.25 8 11.5l6-3.25', 'M2 11 8 14.25 14 11'],
  spark: ['M8 2.25 9.5 6.5 13.75 8 9.5 9.5 8 13.75 6.5 9.5 2.25 8 6.5 6.5z'],
  tool: ['M10.25 2.5a3.5 3.5 0 0 0-3.1 4.85L2.5 12a1.06 1.06 0 0 0 1.5 1.5l4.65-4.65a3.5 3.5 0 0 0 4.6-4.35l-2 2-1.75-1.75 2-2a3.5 3.5 0 0 0-1.25-.25z']
} as const

export type GlyphName = keyof typeof PATHS | IconName

export function Glyph({ name, size = 16 }: { name: GlyphName; size?: number }) {
  const { colors } = useTheme()
  if (!(name in PATHS)) return <Icon name={name as IconName} size={size} tone="fgSubtle" />
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke={colors.fgSubtle}
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {PATHS[name as keyof typeof PATHS].map((path) => (
        <Path key={path} d={path} />
      ))}
    </Svg>
  )
}
