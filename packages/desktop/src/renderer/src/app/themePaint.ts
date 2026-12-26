import { terminalLook, type ThemeState } from '@floti/core/types'
import { setTerminalLook } from '../terminal'
import { applyTheme } from './theme'

/**
 * The theme on the whole window: the document, and the terminals, which draw
 * on a canvas no stylesheet reaches. Apart from `applyTheme` so that the
 * browser's menu layer, which has no terminal, does not load one.
 */
export function paintTheme(state: ThemeState): void {
  applyTheme(state)
  setTerminalLook(terminalLook(state.applied.tokens, state.applied.kind))
}
