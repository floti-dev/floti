import { formatColor, parseColor, withAlpha } from '../../../core/src/theme/color'
import {
  BUILTIN_THEMES,
  DEFAULT_THEME_ID,
  type ThemeKind,
  type ThemeToken
} from '../../../core/src/theme/themes'

type CamelCase<T extends string> = T extends `${infer Head}-${infer Tail}` ? `${Head}${Capitalize<CamelCase<Tail>>}` : T

/** DESIGN.md's colour roles, `surface-raised` as `surfaceRaised`. */
export type Colors = Readonly<Record<CamelCase<ThemeToken>, string>>

/** Colour roles at part of their strength. */
export interface Tints {
  /** Behind a diff's added and removed lines. */
  readonly added: string
  readonly removed: string
  /** Around the tick of a to-do that is done. */
  readonly done: string
}

export interface Theme {
  readonly kind: ThemeKind
  readonly colors: Colors
  readonly tints: Tints
}

/** Floti's own dark and light themes, as the desktop has them. */
export const THEMES: Readonly<Record<ThemeKind, Theme>> = { dark: themeOf('dark'), light: themeOf('light') }

function themeOf(kind: ThemeKind): Theme {
  const theme = BUILTIN_THEMES.find(({ id }) => id === DEFAULT_THEME_ID[kind])
  if (!theme) throw new Error(`Floti ships no ${kind} theme`)
  const colors = Object.entries(theme.tokens).map(([token, color]) => [
    token.replace(/-([a-z])/g, (_, letter: string) => letter.toUpperCase()),
    color
  ])
  const { success, danger } = theme.tokens
  const tints = { added: tint(success, 0.11), removed: tint(danger, 0.11), done: tint(success, 0.7) }
  return { kind, colors: Object.fromEntries(colors) as Colors, tints }
}

function tint(color: string, strength: number): string {
  const parsed = parseColor(color)
  if (!parsed) throw new Error(`Floti's theme has no colour ${color}`)
  return formatColor(withAlpha(parsed, strength))
}

const SANS = { fontFamily: 'Inter', fontVariant: ['tabular-nums' as const] }

/** The phone's type (DESIGN.md, "The phone"). Nothing is heavier than 500 but `label`. */
export const type = {
  /** The name on the first run's page. */
  hero: { ...SANS, fontSize: 28, lineHeight: 34, fontWeight: 500, letterSpacing: -0.28 },
  /** A tab's title. */
  large: { ...SANS, fontSize: 26, lineHeight: 32, fontWeight: 500, letterSpacing: -0.26 },
  title: { ...SANS, fontSize: 22, lineHeight: 28, fontWeight: 500, letterSpacing: -0.22 },
  /** A pushed page's title, and a sheet's. */
  heading: { ...SANS, fontSize: 17, lineHeight: 22, fontWeight: 500 },
  body: { ...SANS, fontSize: 15, lineHeight: 22, fontWeight: 400 },
  /** A name, or a button that is the page's one action. */
  strong: { ...SANS, fontSize: 15, lineHeight: 22, fontWeight: 500 },
  secondary: { ...SANS, fontSize: 14, lineHeight: 20, fontWeight: 400 },
  small: { ...SANS, fontSize: 13, lineHeight: 18, fontWeight: 400 },
  meta: { ...SANS, fontSize: 12, lineHeight: 17, fontWeight: 400 },
  /** Over a group, in capitals. */
  label: { ...SANS, fontSize: 11, lineHeight: 16, fontWeight: 600, letterSpacing: 0.77, textTransform: 'uppercase' }
} as const

export type TypeSize = keyof typeof type

/** Machine data: a path, a branch, a key, a command. */
export const MONO = 'Cascadia Mono'

/** Spacing, in dp. */
export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 20, xxl: 24 } as const

/** Corners: an island and what is in it, and one more for a control or a sheet. */
export const radius = { island: 8, well: 9, pill: 999 } as const

/** The least a control is to the touch, whatever size it is drawn at. */
export const TOUCH = 48

/** How long things move, in ms, and how: transform and opacity only. */
export const motion = {
  /** Something appears or changes in place. */
  quick: 180,
  /** A page or a sheet comes or goes. */
  page: 320,
  /** The control points of the one curve, as `Easing.bezier` takes them. */
  curve: [0.2, 0.8, 0.2, 1]
} as const
