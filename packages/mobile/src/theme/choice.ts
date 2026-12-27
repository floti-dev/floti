import { ACCENT_SWATCHES, DEFAULT_THEME_ID, GREY_MESSAGES, type MessageColor, type ThemeKind } from '../../../core/src/theme/themes'
import { PHONE_THEME, type Theme, themeBy, THEMES } from './tokens'

/** What the user has the app drawn in. */
export interface Choice {
  /** A built-in theme's id, or null to match the phone's own light and dark. */
  readonly theme: string | null
  /** One of the accents core offers, or null for the theme's own. */
  readonly accent: string | null
  /** What the user's messages stand on: one of those accents, grey, or null for the theme's own. */
  readonly message: MessageColor
}

export const AS_IT_COMES: Choice = { theme: PHONE_THEME, accent: null, message: null }

/** The themes for a phone in dark and in light, where the app matches it. */
export const MATCHING: Readonly<Record<ThemeKind, string>> = { dark: PHONE_THEME, light: DEFAULT_THEME_ID.light }

/** A choice as it was kept, by this version of the app or another. What it names and is no longer there falls back. */
export function readChoice(kept: unknown): Choice {
  if (typeof kept !== 'object' || kept === null) return AS_IT_COMES
  const { theme, accent, message } = kept as Partial<Record<keyof Choice, unknown>>
  return {
    theme: theme === null || (typeof theme === 'string' && THEMES.has(theme)) ? theme : AS_IT_COMES.theme,
    accent: swatch(accent),
    message: message === GREY_MESSAGES ? message : swatch(message)
  }
}

const swatch = (kept: unknown): string | null => ACCENT_SWATCHES.find(({ hex }) => hex === kept)?.hex ?? null

/** The theme on screen, with the phone in `phone`. */
export function themeOf({ theme, accent, message }: Choice, phone: ThemeKind): Theme {
  return themeBy(theme ?? MATCHING[phone], accent, message)
}
