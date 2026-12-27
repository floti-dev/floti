import { formatColor, parseColor, withAlpha } from '../../../core/src/theme/color'
import {
  BUILTIN_THEMES,
  deriveAccent,
  deriveMessage,
  fitMark,
  fitWords,
  type MessageColor,
  type ThemeDefinition,
  type ThemeKind,
  type ThemeToken,
  type ThemeTokens
} from '../../../core/src/theme/themes'

type CamelCase<T extends string> = T extends `${infer Head}-${infer Tail}` ? `${Head}${Capitalize<CamelCase<Tail>>}` : T

/** DESIGN.md's colour roles, `surface-raised` as `surfaceRaised`. */
export type Colors = Readonly<Record<CamelCase<ThemeToken>, string>>

/** Colour roles at part of their strength. */
export interface Tints {
  /** Behind a diff's added and removed lines. */
  readonly added: string
  readonly removed: string
}

/**
 * What a control is filled with, laid over whatever it stands on (DESIGN.md,
 * "The phone"). At rest most have none: a fill says main, chosen, held or
 * pressed.
 */
export interface Fills {
  /** A field on the page itself, and a disabled button that has a fill. */
  readonly faint: string
  /** An ordinary button, and anything without a fill while it is pressed. */
  readonly plain: string
  /** The Enter key, and the track of a switch that is off. */
  readonly strong: string
  /** An ordinary button or Enter while it is pressed. */
  readonly pressed: string
  /** The chosen view, tab, session or segment. */
  readonly chosen: string
  readonly chosenPressed: string
  /** The one main action, and a key that is held. Its letters are `bg`. */
  readonly main: string
  readonly mainPressed: string
  /** A field on a sheet. */
  readonly sunken: string
}

/** Every colour letters and glyphs are drawn in: a role, or a share of `fg`. */
export type Tones = Colors & {
  /** The user's own keys, and code. */
  readonly soft: string
  /** What is disabled. */
  readonly off: string
}
export type Tone = keyof Tones

export interface Theme {
  readonly id: string
  readonly name: string
  readonly kind: ThemeKind
  /** The roles by the names a plugin's page knows them by. */
  readonly roles: ThemeTokens
  readonly colors: Colors
  readonly tones: Tones
  readonly tints: Tints
  readonly fills: Fills
  /** Under what floats over a page. */
  readonly shadow: { readonly offsetX: number; readonly offsetY: number; readonly blurRadius: number; readonly color: string }
  /** The colour of a program's own mark, by its backend's id. One that is not here takes `fg`. */
  readonly marks: ReadonlyMap<string, string>
}

/** What the phone is drawn in until the user chooses, whether it is in its own light or dark. */
export const PHONE_THEME = 'floti-black'

/** The programs' own colours, before a theme moves them to where they can be seen on it. */
const MARKS = [
  ['claude-code', '#d97757'],
  ['antigravity', '#7ea6e8']
] as const

/** What floats is darkest around on the dark, where little else tells it from the page. */
const SHADOWS: Record<ThemeKind, string> = { dark: 'rgba(0, 0, 0, 0.55)', light: 'rgba(16, 20, 30, 0.18)' }

/** Floti's built-in themes by their ids, as the phone draws them. */
export const THEMES: ReadonlyMap<string, Theme> = new Map(
  BUILTIN_THEMES.map((theme) => [theme.id, drawn(theme)])
)

/** Those with an accent or a ground for messages the user chose, each made once: styles are kept by the theme they were made from. */
const accented = new Map<string, Theme>()

/** The theme of that id, or Black where there is none, in its own accent and ground for messages or in others. */
export function themeBy(id: string, accent: string | null = null, message: MessageColor = null): Theme {
  const builtin = BUILTIN_THEMES.find((each) => each.id === id) ?? BUILTIN_THEMES.find((each) => each.id === PHONE_THEME)
  const plain = builtin && THEMES.get(builtin.id)
  if (!plain) throw new Error(`Floti ships no theme ${PHONE_THEME}`)
  if (accent === null && message === null) return plain
  const key = `${builtin.id} ${accent} ${message}`
  const known = accented.get(key)
  if (known) return known
  const { kind } = builtin
  const tokens = accent === null ? builtin.tokens : { ...builtin.tokens, ...deriveAccent(builtin.tokens, kind, accent) }
  const theme = drawn({ ...builtin, tokens: { ...tokens, message: deriveMessage(tokens, kind, message) } })
  accented.set(key, theme)
  return theme
}

function drawn({ id, name, kind, tokens }: Pick<ThemeDefinition, 'id' | 'name' | 'kind' | 'tokens'>): Theme {
  // Words stand on the page itself here, and not only on an island.
  const roles = fitWords(tokens)
  const colors = Object.fromEntries(
    Object.entries(roles).map(([token, color]) => [
      token.replace(/-([a-z])/g, (_, letter: string) => letter.toUpperCase()),
      color
    ])
  ) as Colors
  const { fg, success, danger } = colors
  return {
    id,
    name,
    kind,
    roles,
    colors,
    tones: { ...colors, soft: tint(fg, 0.82), off: tint(fg, 0.38) },
    tints: { added: tint(success, 0.11), removed: tint(danger, 0.11) },
    fills: {
      faint: tint(fg, 0.055),
      plain: tint(fg, 0.085),
      strong: tint(fg, 0.15),
      pressed: tint(fg, 0.22),
      chosen: colors.accentSoft,
      chosenPressed: colors.accentSoftHover,
      main: fg,
      mainPressed: tint(fg, 0.82),
      sunken: colors.surfaceSunken
    },
    shadow: { offsetX: 0, offsetY: 10, blurRadius: 28, color: SHADOWS[kind] },
    marks: new Map(MARKS.map(([backend, color]) => [backend, fitMark(roles, color)]))
  }
}

function tint(color: string, strength: number): string {
  const parsed = parseColor(color)
  if (!parsed) throw new Error(`Floti's theme has no colour ${color}`)
  return formatColor(withAlpha(parsed, strength))
}

const SANS = { fontFamily: 'Geist' }

/** The phone's type (DESIGN.md, "The phone"). Only a title, and a name over an answer, is heavier than 500. */
export const type = {
  /** The name on the first run's page. */
  hero: { ...SANS, fontSize: 28, lineHeight: 34, fontWeight: 600, letterSpacing: -0.67 },
  /** A tab's title. */
  large: { ...SANS, fontSize: 25, lineHeight: 32, fontWeight: 600, letterSpacing: -0.6 },
  /** A sheet's title. */
  title: { ...SANS, fontSize: 18, lineHeight: 24, fontWeight: 600, letterSpacing: -0.29 },
  /** A pushed page's title. */
  heading: { ...SANS, fontSize: 16, lineHeight: 20, fontWeight: 600, letterSpacing: -0.19 },
  body: { ...SANS, fontSize: 16, lineHeight: 21, fontWeight: 400, letterSpacing: -0.13 },
  /** What is said in a session's chat. */
  chat: { ...SANS, fontSize: 16, lineHeight: 24, fontWeight: 400, letterSpacing: -0.1 },
  /** A name. */
  strong: { ...SANS, fontSize: 16, lineHeight: 22, fontWeight: 500, letterSpacing: -0.16 },
  button: { ...SANS, fontSize: 15.5, lineHeight: 20, fontWeight: 500, letterSpacing: -0.09 },
  /** What a row's setting is now, at its right. */
  value: { ...SANS, fontSize: 15, lineHeight: 20, fontWeight: 400, letterSpacing: -0.06 },
  secondary: { ...SANS, fontSize: 14.5, lineHeight: 20, fontWeight: 400, letterSpacing: -0.06 },
  small: { ...SANS, fontSize: 13.5, lineHeight: 18, fontWeight: 400, letterSpacing: -0.04 },
  meta: { ...SANS, fontSize: 12.5, lineHeight: 16, fontWeight: 400 },
  /** Over a group. */
  label: { ...SANS, fontSize: 13.5, lineHeight: 18, fontWeight: 500, letterSpacing: -0.04 },
  /** On a key: a letter, and a word. */
  key: { ...SANS, fontSize: 19, lineHeight: 24, fontWeight: 400 },
  word: { ...SANS, fontSize: 15, lineHeight: 20, fontWeight: 500 },
  /** Under a tab's glyph. */
  tab: { ...SANS, fontSize: 11.5, lineHeight: 13, fontWeight: 500 }
} as const

export type TypeSize = keyof typeof type

/** Machine data: a path, a branch, a key, a command. The terminal has a font of its own. */
export const MONO = 'Geist Mono'

/** Spacing, in dp. `xl` is where a page's text begins, from its edge. */
export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 20, xxl: 24 } as const

/** Corners. */
export const radius = {
  /** The fill of a segment, and of a glyph to press. */
  segment: 10,
  /** A key, and the press on a line of the chat. */
  key: 11,
  /** A small button, and what a page sets apart. */
  island: 12,
  /** A button. */
  well: 13,
  /** A field, a block of text to copy, and a chosen tab. */
  field: 16,
  /** The user's own message. */
  bubble: 18,
  /** The top of a sheet, the tab bar, and New session beside it. */
  sheet: 22,
  pill: 999
} as const

/** The least a control that stands alone is to the touch, whatever size it is drawn at. */
export const TOUCH = 48

/** How large controls are drawn, in dp. */
export const control = {
  /** The least anything is to the touch: a glyph in a header, a key, a row of a list. */
  touch: 44,
  button: 46,
  smallButton: 40,
  /** The fill of a glyph to press, and a segment's height. */
  glyph: { width: 40, height: 34 },
  /** A key to the touch, and its fill. */
  key: { touch: TOUCH, height: 40 },
  /** The strip of a session's pages, folded. */
  strip: 46,
  field: 52,
  row: 52,
  header: 52,
  /** A row of a form: a name, and what is chosen for it. */
  formRow: 50,
  /** A round to choose a colour by, and the ring around the chosen one. */
  swatch: { size: 26, ring: 36 },
  /** What shows a theme before its name. */
  sample: { width: 44, height: 30 },
  /** A row of two lines. */
  tallRow: 58,
  /** The tab bar, and New session beside it. */
  bar: 60,
  /** From the bar's edge to its tabs. */
  barInset: 6,
  track: { width: 46, height: 28 },
  knob: 20,
  /** The column of a row's mark: with the gap after it, names begin at 48. */
  lead: 18,
  leadGap: 10,
  /** Around a field while it is written in. */
  line: 1.5
} as const

/** How long things move, in ms, and how: transform and opacity only. */
export const motion = {
  /** Something appears or changes in place. */
  quick: 180,
  /** A page or a sheet comes or goes. */
  page: 320,
  /** The control points of the one curve, as `Easing.bezier` takes them. */
  curve: [0.2, 0.8, 0.2, 1]
} as const
