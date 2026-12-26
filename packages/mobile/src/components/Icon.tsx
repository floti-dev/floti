import type { ReactNode } from 'react'
import Svg, { Circle, G, Path, Rect } from 'react-native-svg'
import { BACKEND_MARKS } from '../../../ui/src/components/backendMarks'
import { FLOTI_MARK_PATH, FLOTI_MARK_VIEWBOX } from '../../../ui/src/components/flotiMark'
import { type Colors, useTheme } from '../theme'

/** The glyphs, each drawn on a 16-unit grid with a 1.5 stroke, as the desktop's are. */
const GLYPHS = {
  back: () => <Path d="M9.75 3.5 5.25 8l4.5 4.5" />,
  chevron: () => <Path d="M6.25 3.5 10.75 8l-4.5 4.5" />,
  plus: () => <Path d="M8 3.5v9M3.5 8h9" />,
  more: (color) => (
    <>
      <Circle cx="3.75" cy="8" r="0.6" fill={color} />
      <Circle cx="8" cy="8" r="0.6" fill={color} />
      <Circle cx="12.25" cy="8" r="0.6" fill={color} />
    </>
  ),
  check: () => <Path d="m3.25 8.5 3 3 6.5-7" />,
  copy: () => (
    <>
      <Rect x="5.5" y="5.5" width="8" height="8" rx="1.25" />
      <Path d="M10.5 5.5V3.75a1.25 1.25 0 0 0-1.25-1.25h-5.5A1.25 1.25 0 0 0 2.5 3.75v5.5a1.25 1.25 0 0 0 1.25 1.25H5.5" />
    </>
  ),
  share: () => (
    <>
      <Path d="M3.25 8.5v4a1 1 0 0 0 1 1h7.5a1 1 0 0 0 1-1v-4" />
      <Path d="M8 2.5v7.25" />
      <Path d="M5.5 5 8 2.5 10.5 5" />
    </>
  ),
  send: () => (
    <>
      <Path d="M8 13V3.5" />
      <Path d="M4 7.25 8 3.25l4 4" />
    </>
  ),
  search: () => (
    <>
      <Circle cx="7" cy="7" r="4.25" />
      <Path d="m10.25 10.25 3.25 3.25" />
    </>
  ),
  stop: () => <Rect x="3.5" y="3.5" width="9" height="9" rx="1.5" />,
  phone: () => (
    <>
      <Rect x="4.25" y="1.75" width="7.5" height="12.5" rx="1.5" />
      <Path d="M7 11.75h2" />
    </>
  ),
  key: () => (
    <>
      <Circle cx="5.25" cy="10.75" r="2.75" />
      <Path d="M7.25 8.75 13 3" />
      <Path d="m11.25 4.75 1.5 1.5" />
      <Path d="m9.75 6.25 1 1" />
    </>
  ),
  eye: () => (
    <>
      <Path d="M1.75 8S4 3.75 8 3.75 14.25 8 14.25 8 12 12.25 8 12.25 1.75 8 1.75 8Z" />
      <Circle cx="8" cy="8" r="1.75" />
    </>
  ),
  eyeOff: () => (
    <>
      <Path d="M6.25 4A5.9 5.9 0 0 1 8 3.75C12 3.75 14.25 8 14.25 8a11 11 0 0 1-1.6 2.1" />
      <Path d="M10.5 11.6a5.6 5.6 0 0 1-2.5.65C4 12.25 1.75 8 1.75 8a11 11 0 0 1 2.6-3" />
      <Path d="M2.75 2.75l10.5 10.5" />
    </>
  ),
  bell: () => (
    <>
      <Path d="M4 11.25V7a4 4 0 0 1 8 0v4.25z" />
      <Path d="M2.75 11.25h10.5" />
      <Path d="M6.75 13.5h2.5" />
    </>
  ),
  bellOff: () => (
    <>
      <Path d="M5.5 3.9A4 4 0 0 1 12 7v2.5" />
      <Path d="M4 6.5v4.75h7.25" />
      <Path d="M6.75 13.5h2.5" />
      <Path d="M2.5 2.5l11 11" />
    </>
  ),
  terminal: () => (
    <>
      <Rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" />
      <Path d="M4.75 6.5 6.75 8.25l-2 1.75" />
      <Path d="M8.75 10.25h3" />
    </>
  ),
  plug: () => (
    <>
      <Path d="M6 2.25v3.5M10 2.25v3.5" />
      <Path d="M3.75 5.75h8.5v2a4.25 4.25 0 0 1-8.5 0z" />
      <Path d="M8 12v1.75" />
    </>
  ),
  agent: (color) => (
    <>
      <Rect x="3" y="5" width="10" height="7.5" rx="2" />
      <Path d="M8 2.5V5" />
      <Circle cx="6.25" cy="8.5" r="0.75" fill={color} stroke="none" />
      <Circle cx="9.75" cy="8.5" r="0.75" fill={color} stroke="none" />
    </>
  ),
  offline: () => (
    <>
      <Path d="M2 6.25a9 9 0 0 1 12 0" />
      <Path d="M4.25 8.75a5.75 5.75 0 0 1 7.5 0" />
      <Path d="M6.5 11.25a2.5 2.5 0 0 1 3 0" />
      <Path d="M2.5 2.5l11 11" />
    </>
  ),
  refresh: () => (
    <>
      <Path d="M13.25 8a5.25 5.25 0 1 1-1.62-3.79" />
      <Path d="M13.5 2.75v3h-3" />
    </>
  ),
  list: () => (
    <>
      <Path d="M5.75 4.25h7.5M5.75 8h7.5M5.75 11.75h7.5" />
      <Path d="M2.9 4.25h.01M2.9 8h.01M2.9 11.75h.01" />
    </>
  ),
  external: () => (
    <>
      <Path d="M9.5 3h3.5v3.5" />
      <Path d="M13 3 7.75 8.25" />
      <Path d="M11.5 9.5v2.75a1 1 0 0 1-1 1h-6.75a1 1 0 0 1-1-1V5.5a1 1 0 0 1 1-1H6.5" />
    </>
  ),
  pin: () => (
    <>
      <Path d="M6 2.25h4l-.5 3.5 2 2.25H4.5l2-2.25z" />
      <Path d="M8 8v5.75" />
    </>
  ),
  trash: () => (
    <>
      <Path d="M2.75 4.25h10.5" />
      <Path d="M6.25 4.25V2.75h3.5v1.5" />
      <Path d="M4.25 4.25 5 13.25h6l.75-9" />
    </>
  ),
  link: () => (
    <>
      <Path d="M6.75 9.25a2.5 2.5 0 0 0 3.5 0l2-2a2.475 2.475 0 0 0-3.5-3.5l-.75.75" />
      <Path d="M9.25 6.75a2.5 2.5 0 0 0-3.5 0l-2 2a2.475 2.475 0 0 0 3.5 3.5l.75-.75" />
    </>
  ),
  picture: () => (
    <>
      <Rect x="2" y="2.75" width="12" height="10.5" rx="1.5" />
      <Circle cx="5.5" cy="6.25" r="1" />
      <Path d="m2.5 11.75 3.25-3 2.25 2 2.75-3 3 3" />
    </>
  ),
  camera: () => (
    <>
      <Path d="M3.25 4.75h1.9l1-1.75h3.7l1 1.75h1.9a1.25 1.25 0 0 1 1.25 1.25v5.75A1.25 1.25 0 0 1 12.75 13h-9.5A1.25 1.25 0 0 1 2 11.75V6a1.25 1.25 0 0 1 1.25-1.25z" />
      <Circle cx="8" cy="8.75" r="2.25" />
    </>
  ),
  paste: () => (
    <>
      <Rect x="3" y="3" width="10" height="11" rx="1.25" />
      <Path d="M6 3.75v-2h4v2z" />
    </>
  ),
  close: () => <Path d="M4.75 4.75l6.5 6.5M11.25 4.75l-6.5 6.5" />,
  file: () => (
    <>
      <Path d="M4 1.75h5l3 3v9.5H4z" />
      <Path d="M8.75 1.75V5H12" />
    </>
  ),
  pencil: () => (
    <>
      <Path d="M10.5 2.75 13.25 5.5 6 12.75H3.25V10z" />
      <Path d="m9 4.25 2.75 2.75" />
    </>
  ),
  clock: () => (
    <>
      <Circle cx="8" cy="8" r="5.75" />
      <Path d="M8 5v3.25l2 1.25" />
    </>
  ),
  ask: (color) => (
    <>
      <Circle cx="8" cy="8" r="5.75" />
      <Path d="M8 5v3.5" />
      <Circle cx="8" cy="10.9" r="0.6" fill={color} stroke="none" />
    </>
  ),
  arrows: () => (
    <>
      <Path d="M6 4.25 8 2.25l2 2" />
      <Path d="M6 11.75l2 2 2-2" />
      <Path d="M4.25 6l-2 2 2 2" />
      <Path d="M11.75 6l2 2-2 2" />
    </>
  ),
  up: () => (
    <>
      <Path d="M8 13V3.5" />
      <Path d="M4 7.25 8 3.25l4 4" />
    </>
  ),
  down: () => (
    <>
      <Path d="M8 3v9.5" />
      <Path d="M4 8.75 8 12.75l4-4" />
    </>
  ),
  gear: () => (
    <G transform="scale(0.6667)" strokeWidth={2.25}>
      <Path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
      <Circle cx="12" cy="12" r="3" />
    </G>
  )
} satisfies Record<string, (color: string) => ReactNode>

export type IconName = keyof typeof GLYPHS

interface MarkProps {
  size?: number
  tone?: keyof Colors
}

/** A glyph. It says nothing to a screen reader: what it is on does. */
export function Icon({ name, size = 20, tone = 'fg' }: MarkProps & { name: IconName }) {
  const color = useTheme().colors[tone]
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke={color}
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {GLYPHS[name](color)}
    </Svg>
  )
}

/** The mark of the program a session runs, or the plain agent's for one that has none. */
export function BackendMark({ backend, size = 16, tone = 'fgMuted' }: MarkProps & { backend: string }) {
  const color = useTheme().colors[tone]
  const mark = BACKEND_MARKS.get(backend)
  if (!mark) return <Icon name="agent" size={size + 1} tone={tone} />
  return (
    <Svg width={size} height={size} viewBox={mark.viewBox} fill={color}>
      <Path d={mark.path} />
    </Svg>
  )
}

/** Floti's own mark, the longship. */
export function FlotiMark({ size, tone = 'accent' }: MarkProps & { size: number }) {
  return (
    <Svg width={size} height={size} viewBox={FLOTI_MARK_VIEWBOX} fill={useTheme().colors[tone]}>
      <Path d={FLOTI_MARK_PATH} />
    </Svg>
  )
}
