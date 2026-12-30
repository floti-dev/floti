import { describe, expect, it } from 'vitest'
import { isSpeechKey, speechKeyIn, speechKeyLabel } from './speechKey'

describe('the key to talk', () => {
  it.each(['ControlRight', 'AltRight', 'ShiftRight', 'MetaRight', 'F9', 'Ctrl+Shift+KeyB'])('can be %s', (key) => expect(isSpeechKey(key)).toBe(true))
  it.each(['ControlLeft', 'ShiftLeft', 'CapsLock', 'KeyB', 'Ctrl+KeyC', 'Escape', ''])('cannot be %s', (key) => expect(isSpeechKey(key)).toBe(false))

  it('is the OS’s own until another is chosen', () => {
    expect([speechKeyIn(null, false), speechKeyIn(null, true), speechKeyIn('F9', true)]).toEqual(['ControlRight', 'AltRight', 'F9'])
  })

  it('is named as the keyboard names it', () => {
    expect(speechKeyLabel('ControlRight', false)).toBe('Right Ctrl')
    expect(speechKeyLabel('AltRight', true)).toBe('Right Option')
    expect(speechKeyLabel('Ctrl+Shift+KeyB', false)).toBe('Ctrl+Shift+B')
  })
})
