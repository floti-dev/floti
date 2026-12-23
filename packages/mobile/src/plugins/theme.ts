import { BUILTIN_THEMES, DEFAULT_THEME_ID, type ThemeKind, type ThemeToken } from '../../../core/src/theme/themes'
import { radius } from '../theme/tokens'

/** The theme as a plugin's page is told it (the SDK's `FlotiTheme`). */
export interface FlotiTheme {
  readonly kind: ThemeKind
  readonly tokens: Readonly<Record<ThemeToken, string>>
  readonly radius: number
  readonly density: 'comfortable' | 'compact'
}

export function pageTheme(kind: ThemeKind): FlotiTheme {
  const theme = BUILTIN_THEMES.find(({ id }) => id === DEFAULT_THEME_ID[kind])
  if (!theme) throw new Error(`Floti ships no ${kind} theme`)
  return { kind, tokens: theme.tokens, radius: radius.island, density: 'comfortable' }
}
