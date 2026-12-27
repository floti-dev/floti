import type { FlotiTheme, PaletteHue as SdkPaletteHue, ThemeTokenName } from '@floti-dev/plugin-sdk'
import type { AppSettings } from '../types'
import { PAGE_TOKENS, type AppliedTheme, type PageToken, type PaletteHue } from '../theme/themes'

/**
 * The SDK's names for the theme's colours and palette are the ones core
 * gives a page, no more and no fewer: a plugin author reads `ThemeTokenName`, and a
 * name there Floti never writes would be a variable that is always unset.
 */
type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false
const sdkNamesTheTokens: Same<PageToken, ThemeTokenName> = true
const sdkNamesTheHues: Same<PaletteHue, SdkPaletteHue> = true
void sdkNamesTheTokens
void sdkNamesTheHues

/**
 * The theme as a plugin page sees it: the colours on screen and the two shape
 * settings its controls follow.
 *
 * One function for both places a plugin gets it - main, which bakes it into
 * the bridge a page loads with so its first paint is already right, and the
 * window, which sends it again on every change. Pure and browser-safe.
 */
export function pluginThemeOf(
  applied: AppliedTheme,
  settings: Pick<AppSettings, 'cornerRadius' | 'density'>
): FlotiTheme {
  const tokens = {} as FlotiTheme['tokens']
  for (const token of PAGE_TOKENS) tokens[token] = applied.tokens[token]
  return { kind: applied.kind, tokens, radius: settings.cornerRadius, density: settings.density }
}
