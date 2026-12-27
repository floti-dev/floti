import { describe, expect, it } from 'vitest'
import { DEFAULT_PANEL_KEY, isPanelKey, MAC_PANEL_KEY, panelKeyIn, panelKeyLabel, panelKeyOf, placeOf } from './panelKey'

const press = { key: ' ', code: 'Space', control: false, shift: false, alt: false, meta: false }

describe('the panels’ key', () => {
  it('is written by its physical key, the modifiers in one order', () => {
    expect(panelKeyOf({ ...press, key: 'Process', control: true })).toBe(DEFAULT_PANEL_KEY)
    expect(panelKeyOf({ key: 'B', code: 'KeyB', control: true, shift: true, alt: true, meta: true })).toBe('Ctrl+Alt+Shift+Meta+KeyB')
  })

  it('is told from what it types when a program passed it on without its place', () => {
    const sent = [' ', 'v', 'V', '7', '`', 'Escape', 'ArrowLeft', 'Control', 'ф', 'Unidentified', 'Process']
    expect(sent.map((key) => placeOf({ key, code: '' }))).toEqual(['Space', 'KeyV', 'KeyV', 'Digit7', 'Backquote', 'Escape', 'ArrowLeft', 'Control', '', '', ''])
    expect(placeOf({ key: 'z', code: 'KeyY' })).toBe('KeyY')
  })

  it('needs a modifier that types nothing, or is a function key', () => {
    for (const value of [DEFAULT_PANEL_KEY, MAC_PANEL_KEY, 'Ctrl+Alt+KeyC', 'Alt+Backquote', 'Shift+Meta+KeyK', 'F12']) {
      expect(isPanelKey(value), value).toBe(true)
    }
    for (const value of ['', 'Space', 'KeyB', 'Shift+KeyB', 'Shift+Ctrl+KeyB', 'Ctrl+', 'Ctrl+Escape', 'Ctrl+ShiftLeft', 'ctrl+Space', 'F25']) {
      expect(isPanelKey(value), value).toBe(false)
    }
  })

  it('is no arrow and nothing a terminal needs', () => {
    for (const value of ['Ctrl+ArrowLeft', 'Alt+ArrowRight', 'Ctrl+KeyC', 'Ctrl+KeyD', 'Ctrl+KeyZ', 'Ctrl+KeyV', 'Ctrl+Shift+KeyV', 'Meta+KeyC', 'Ctrl+Tab', 'Ctrl+Shift+Tab']) {
      expect(isPanelKey(value), value).toBe(false)
    }
  })

  it('is the OS’s standard one until it is set', () => {
    expect([panelKeyIn(null, false), panelKeyIn(null, true), panelKeyIn('F9', true)]).toEqual(['Ctrl+Space', 'Ctrl+Shift+Space', 'F9'])
  })

  it('reads as the keyboard has it', () => {
    expect(panelKeyLabel('Ctrl+Space', false)).toBe('Ctrl+Space')
    expect(panelKeyLabel('Ctrl+Shift+KeyB', false)).toBe('Ctrl+Shift+B')
    expect(panelKeyLabel('Alt+Backquote', true)).toBe('⌥`')
    expect(panelKeyLabel('F12', true)).toBe('F12')
  })
})
