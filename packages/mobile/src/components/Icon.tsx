import Svg, { Circle, Path } from 'react-native-svg'
import { BACKEND_MARKS } from '../../../ui/src/components/backendMarks'
import { flotiMarkAt } from '../../../ui/src/components/flotiMark'
import { type Tone, useTheme } from '../theme'
import { DOTS, GLYPHS, type IconName } from './glyphs'

export type { IconName }

const GRID = 20
const LINE = 1.5

interface MarkProps {
  size?: number
  tone?: Tone
}

/** A glyph. It says nothing to a screen reader: what it is on does. */
export function Icon({ name, size = 20, tone = 'fg' }: MarkProps & { name: IconName }) {
  const color = useTheme().tones[tone]
  return (
    <Svg
      width={size}
      height={size}
      viewBox={`0 0 ${GRID} ${GRID}`}
      fill="none"
      stroke={color}
      strokeWidth={(LINE * GRID) / size}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {GLYPHS[name] !== '' && <Path d={GLYPHS[name]} />}
      {DOTS[name]?.map(([x, y, r]) => (
        <Circle key={x} cx={x} cy={y} r={r} fill={color} stroke="none" />
      ))}
    </Svg>
  )
}

/** The mark of the program a session runs, in its own colour, or the plain agent's for one that has none. */
export function BackendMark({ backend, size = 16, tone }: MarkProps & { backend: string }) {
  const { marks, tones } = useTheme()
  const mark = BACKEND_MARKS.get(backend)
  if (!mark) return <Icon name="agent" size={size + 1} tone={tone ?? 'fgMuted'} />
  return (
    <Svg width={size} height={size} viewBox={mark.viewBox} fill={tone ? tones[tone] : (marks.get(backend) ?? tones.fg)}>
      <Path d={mark.path} />
    </Svg>
  )
}

/** Floti's own mark, the longship, in the cut for its size. */
export function FlotiMark({ size, tone = 'fg' }: MarkProps & { size: number }) {
  const { viewBox, path } = flotiMarkAt(size)
  return (
    <Svg width={size} height={size} viewBox={viewBox} fill={useTheme().tones[tone]}>
      <Path d={path} />
    </Svg>
  )
}
