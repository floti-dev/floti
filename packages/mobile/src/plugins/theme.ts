import type { ThemeKind, ThemeToken } from '../../../core/src/theme/themes'
import { radius, type Theme } from '../theme/tokens'

/** The theme as a plugin's page is told it (the SDK's `FlotiTheme`). */
export interface FlotiTheme {
  readonly kind: ThemeKind
  readonly tokens: Readonly<Record<ThemeToken, string>>
  readonly radius: number
  readonly density: 'comfortable' | 'compact'
}

/** What the phone is drawn in, for a page to be drawn in too. */
export function pageTheme({ kind, roles }: Theme): FlotiTheme {
  return { kind, tokens: roles, radius: radius.island, density: 'comfortable' }
}
