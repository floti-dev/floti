import { PAGE_TOKENS, type PageToken, type ThemeKind } from '../../../core/src/theme/themes'
import { radius, type Theme } from '../theme/tokens'

/** The theme as a plugin's page is told it (the SDK's `FlotiTheme`). */
export interface FlotiTheme {
  readonly kind: ThemeKind
  readonly tokens: Readonly<Record<PageToken, string>>
  readonly radius: number
  readonly density: 'comfortable' | 'compact'
}

/** What the phone is drawn in, for a page to be drawn in too. */
export function pageTheme({ kind, roles }: Theme): FlotiTheme {
  const tokens = Object.fromEntries(PAGE_TOKENS.map((token) => [token, roles[token]])) as Record<PageToken, string>
  return { kind, tokens, radius: radius.island, density: 'comfortable' }
}
