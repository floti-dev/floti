import { describe, expect, it } from 'vitest'
import { ACCENT_SWATCHES, BUILTIN_THEMES, deriveAccent } from '../../../core/src/theme/themes'
import { AS_IT_COMES, type Choice, readChoice, themeOf } from './choice'

const [blue] = ACCENT_SWATCHES
if (!blue) throw new Error('Floti offers no accent')

describe('what the phone is drawn in', () => {
  it('is Black until the user chooses, on a phone in light too', () => {
    expect(readChoice(null)).toEqual(AS_IT_COMES)
    expect(themeOf(AS_IT_COMES, 'light').id).toBe('floti-black')
    expect(themeOf(AS_IT_COMES, 'dark').id).toBe('floti-black')
  })

  it('is the theme the user chose, whatever the phone is in', () => {
    for (const { id } of BUILTIN_THEMES) {
      expect(themeOf({ theme: id, accent: null, message: null }, 'light').id).toBe(id)
      expect(themeOf({ theme: id, accent: null, message: null }, 'dark').id).toBe(id)
    }
  })

  it('is Black in dark and Daylight in light where it matches the phone', () => {
    expect(themeOf({ theme: null, accent: null, message: null }, 'dark').id).toBe('floti-black')
    expect(themeOf({ theme: null, accent: null, message: null }, 'light').id).toBe('daylight')
  })

  it('has the accent as each theme makes it, and the same object for the same choice', () => {
    const choice = { theme: 'daylight', accent: blue.hex, message: null }
    const daylight = BUILTIN_THEMES.find(({ id }) => id === 'daylight')
    const theme = themeOf(choice, 'dark')
    expect(theme.roles.accent).toBe(daylight && deriveAccent(daylight.tokens, 'light', blue.hex).accent)
    expect(theme.roles.accent).not.toBe(themeOf({ ...choice, accent: null, message: null }, 'dark').roles.accent)
    expect(themeOf({ ...choice }, 'light')).toBe(theme)
  })

  it('has the user’s messages follow the accent, or stand on what was chosen for them', () => {
    const ground = (accent: string | null, message: string | null) => themeOf({ theme: 'nocturne', accent, message }, 'dark').colors.message
    const own = ground(null, null)
    expect(new Set([own, ground(blue.hex, null), ground(null, 'grey')]).size).toBe(3)
    expect(ground(null, blue.hex)).toBe(ground(blue.hex, null))
  })
})

describe('a kept choice', () => {
  it.each<Choice>([AS_IT_COMES, { theme: null, accent: null, message: null }, { theme: 'graphite', accent: blue.hex, message: 'grey' }, { theme: 'graphite', accent: null, message: blue.hex }])('is read back: %j', (choice) => {
    expect(readChoice(JSON.parse(JSON.stringify(choice)))).toEqual(choice)
  })

  it('falls back to Black, and to the theme’s own accent, where what it names is gone', () => {
    expect(readChoice({ theme: 'gone', accent: blue.hex })).toEqual({ theme: 'floti-black', accent: blue.hex, message: null })
    expect(readChoice({ theme: 'nocturne', accent: '#123456', message: '#123456' })).toEqual({ theme: 'nocturne', accent: null, message: null })
  })

  it.each([['text'], [7], [[]], [{}], [{ theme: 7, accent: {} }]])('is as it comes where it cannot be read: %j', (kept) => {
    expect(readChoice(kept)).toEqual(AS_IT_COMES)
  })
})
