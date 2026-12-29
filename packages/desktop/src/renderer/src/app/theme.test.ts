import { describe, expect, it } from 'vitest'
import { BUILTIN_THEMES, hueToken, PALETTE_HUES, type ThemeState } from '@floti/core/types'
import { applyShape, applyTheme } from './theme'

const stateOf = (id: string): ThemeState => {
  const theme = BUILTIN_THEMES.find((t) => t.id === id)
  if (!theme) throw new Error(`no built-in theme ${id}`)
  return {
    preference: theme.kind,
    resolved: theme.kind,
    applied: { id: theme.id, name: theme.name, kind: theme.kind, tokens: theme.tokens, shadow: '0 1px 2px black', fallback: false }
  }
}

describe('applyTheme', () => {
  it('paints a theme onto <html>: its id, its kind and every token the stylesheet reads', () => {
    const root = document.documentElement

    applyTheme(stateOf('graphite'))
    expect(root.dataset['theme']).toBe('graphite')
    expect(root.classList.contains('dark')).toBe(true)
    expect(root.style.colorScheme).toBe('dark')
    // The canvas the body is painted with, a card on it, and a glyph colour, from Graphite's palette.
    expect(root.style.getPropertyValue('--floti-canvas')).toBe('#1a1d23')
    expect(root.style.getPropertyValue('--floti-bg')).toBe('#25282e')
    expect(root.style.getPropertyValue('--floti-fg-muted')).toBe('#a0a6b0')
    expect(root.style.getPropertyValue('--floti-shadow')).toBe('0 1px 2px black')

    applyTheme(stateOf('daylight'))
    expect(root.dataset['theme']).toBe('daylight')
    expect(root.classList.contains('dark')).toBe(false)
    expect(root.style.colorScheme).toBe('light')
    expect(root.style.getPropertyValue('--floti-bg')).toBe('#e6e8ee')
    expect(root.style.getPropertyValue('--floti-canvas')).toBe('#dbdde3')
  })

  it('paints the programs’ colours as the theme on screen has them', () => {
    const root = document.documentElement
    applyTheme(stateOf('floti-black'))
    expect(root.style.getPropertyValue('--floti-mark-claude-code')).toBe('#d97757')
    const own = stateOf('floti-black')
    applyTheme({ ...own, applied: { ...own.applied, tokens: { ...own.applied.tokens, bg: '#d97757', fg: '#000000' } } })
    expect(root.style.getPropertyValue('--floti-mark-claude-code')).not.toBe('#d97757')
  })

  it('grounds a terminal on a dark theme, and leaves it the stylesheet’s own ground on a light one', () => {
    const root = document.documentElement
    applyTheme(stateOf('floti-black'))
    expect(root.style.getPropertyValue('--floti-terminal')).toBe('#0b0b0b')
    applyTheme(stateOf('daylight'))
    expect(root.style.getPropertyValue('--floti-terminal')).toBe('')
  })
})

describe('applyTheme: the categorical palette', () => {
  it.each(BUILTIN_THEMES.map((t) => [t.id] as const))('paints every palette hue in %s’s own shade', (id) => {
    const state = stateOf(id)
    applyTheme(state)
    const root = document.documentElement
    for (const hue of PALETTE_HUES) {
      expect(root.style.getPropertyValue(`--floti-hue-${hue}`), hue).toBe(state.applied.tokens[hueToken(hue)])
    }
  })
})

describe('applyShape', () => {
  it('puts the gap, the corner radius and the density on <html>', () => {
    applyShape({ paneGap: 9, cornerRadius: 5, density: 'compact' })
    const root = document.documentElement
    expect(root.style.getPropertyValue('--floti-gap')).toBe('9px')
    expect(root.style.getPropertyValue('--floti-radius')).toBe('5px')
    expect(root.dataset['density']).toBe('compact')

    expect(root.dataset['panes']).toBe('apart')

    applyShape({ paneGap: 0, cornerRadius: 0, density: 'comfortable' })
    expect(root.style.getPropertyValue('--floti-gap')).toBe('0px')
    expect(root.dataset['panes']).toBe('joined')
    expect(root.style.getPropertyValue('--floti-radius')).toBe('0px')
    expect(root.dataset['density']).toBe('comfortable')
  })
})
