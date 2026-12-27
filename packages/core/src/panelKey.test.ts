import { describe, expect, it } from 'vitest'
import { DEFAULT_PANEL_KEY, isPanelKey, panelKeyLabel, panelKeyOf } from './panelKey'

const press = { key: ' ', code: 'Space', control: false, shift: false, alt: false, meta: false }

describe('the panels’ key', () => {
  it('is written by its physical key, the modifiers in one order', () => {
    expect(panelKeyOf({ ...press, key: 'Process', control: true })).toBe(DEFAULT_PANEL_KEY)
    expect(panelKeyOf({ key: 'B', code: 'KeyB', control: true, shift: true, alt: true, meta: true })).toBe('Ctrl+Alt+Shift+Meta+KeyB')
  })

  it('needs a modifier that types nothing, or is a function key', () => {
    for (const value of [DEFAULT_PANEL_KEY, 'Alt+Backquote', 'Shift+Meta+KeyK', 'F12']) {
      expect(isPanelKey(value), value).toBe(true)
    }
    for (const value of ['', 'Space', 'KeyB', 'Shift+KeyB', 'Shift+Ctrl+KeyB', 'Ctrl+', 'Ctrl+Escape', 'Ctrl+ShiftLeft', 'ctrl+Space', 'F25']) {
      expect(isPanelKey(value), value).toBe(false)
    }
  })

  it('reads as the keyboard has it', () => {
    expect(panelKeyLabel('Ctrl+Space', false)).toBe('Ctrl+Space')
    expect(panelKeyLabel('Ctrl+Shift+KeyB', false)).toBe('Ctrl+Shift+B')
    expect(panelKeyLabel('Alt+Backquote', true)).toBe('⌥`')
    expect(panelKeyLabel('F12', true)).toBe('F12')
  })
})
