import { canvasOf, programMarks, terminalLook, THEME_TOKENS, type AppSettings, type ThemeState } from '@floti/core/types'
import { PANES_MOVED_EVENT } from '@floti/ui'
import type { BrowserLayerLook } from '../../../shared/ipc'

/**
 * Paints a theme onto the document: every token as a `--floti-*` custom
 * property on `<html>`, which is what `theme.css` maps the Tailwind colours
 * onto, plus the `.dark` class and `color-scheme` for the few things keyed on
 * the kind rather than a colour (Chromium's own form controls, shiki's two
 * palettes).
 *
 * Inline on `<html>` rather than a stylesheet of `[data-theme]` blocks: a user
 * theme is data that arrives at runtime, and the built-ins arriving the same
 * way means there is one path, not one for the desktop's themes and another for
 * everybody else's. Every value was parsed and re-spelled by core
 * (`formatColor`), so nothing here is text a theme file typed.
 */
export function applyTheme(state: ThemeState): void {
  const root = document.documentElement
  for (const token of THEME_TOKENS) {
    root.style.setProperty(`--floti-${token}`, state.applied.tokens[token])
  }
  root.style.setProperty('--floti-canvas', canvasOf(state.applied.tokens))
  root.style.setProperty('--floti-shadow', state.applied.shadow)
  // What `BackendIcon` fills a program's mark with.
  for (const [backend, color] of programMarks(state.applied.tokens)) root.style.setProperty(`--floti-mark-${backend}`, color)
  // The page round a terminal's grid is the grid's own ground, so there is no seam.
  const look = terminalLook(state.applied.tokens, state.applied.kind)
  for (const [name, value] of [
    ['--floti-terminal', look?.ground],
    ['--floti-terminal-fg', look?.fg]
  ] as const) {
    if (value === undefined) root.style.removeProperty(name)
    else root.style.setProperty(name, value)
  }
  root.classList.toggle('dark', state.applied.kind === 'dark')
  root.style.colorScheme = state.applied.kind
  root.dataset['theme'] = state.applied.id
}

/**
 * The shape settings, as what every gutter, corner and dense row in the app
 * reads (`theme.css`, "Shape"), and whether the panes stand on one plane
 * (`joined:`) or are cards apart on the canvas (`apart:`). Separate from the theme
 * because they are not part of one: a person's corners survive a change of
 * colours.
 */
export function applyShape(
  settings: Pick<AppSettings, 'paneGap' | 'cornerRadius' | 'density'>
): void {
  const root = document.documentElement
  root.style.setProperty('--floti-gap', `${String(settings.paneGap)}px`)
  root.style.setProperty('--floti-radius', `${String(settings.cornerRadius)}px`)
  root.dataset['density'] = settings.density
  root.dataset['panes'] = settings.paneGap === 0 ? 'joined' : 'apart'
  // A web page's view takes the corner its panel has now.
  window.dispatchEvent(new Event(PANES_MOVED_EVENT))
}

/**
 * The theme and shape as the window has painted them, for the browser's menu
 * layer (`layer/main.tsx`) to paint the same: every custom property on
 * `<html>` - the theme's tokens and shadow, the shape's gap and corner - its
 * kind, and its data attributes (the theme's id, the density). Read off the
 * document rather than rebuilt from settings, so the layer matches whatever
 * `applyTheme` and `applyShape` last did, by construction.
 */
export function lookOfDocument(root: HTMLElement = document.documentElement): BrowserLayerLook {
  const vars: Record<string, string> = {}
  for (let i = 0; i < root.style.length; i += 1) {
    const name = root.style.item(i)
    if (name.startsWith('--')) vars[name] = root.style.getPropertyValue(name)
  }
  return {
    vars,
    kind: root.classList.contains('dark') ? 'dark' : 'light',
    data: { ...root.dataset } as Record<string, string>
  }
}

/** Paints a look read by `lookOfDocument` onto this document. */
export function applyLook(look: BrowserLayerLook, root: HTMLElement = document.documentElement): void {
  for (const [name, value] of Object.entries(look.vars)) root.style.setProperty(name, value)
  root.classList.toggle('dark', look.kind === 'dark')
  root.style.colorScheme = look.kind
  for (const [key, value] of Object.entries(look.data)) root.dataset[key] = value
}
