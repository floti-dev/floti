import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { contrastRatio, mix, parseColor, type Rgba } from '../../../core/src/theme/color'
import { ACCENT_SWATCHES, BUILTIN_THEMES, THEME_TOKENS } from '../../../core/src/theme/themes'
import { pageTheme } from '../plugins/theme'
import { control, PHONE_THEME, type Theme, themeBy, THEMES, TOUCH } from './tokens'

const color = (value: string): Rgba => {
  const parsed = parseColor(value)
  if (!parsed) throw new Error(`${value} is not a colour`)
  return parsed
}

/** What a colour that may be see-through looks like on an opaque one. */
const over = (ground: Rgba, value: string): Rgba => {
  const top = color(value)
  return mix(ground, { ...top, a: 1 }, top.a)
}

const themes: Theme[] = [...THEMES.values()]

describe('the phone’s themes', () => {
  it('are the built-in ones, Black where none is named or known', () => {
    expect(themes.map(({ id, kind }) => ({ id, kind }))).toEqual(BUILTIN_THEMES.map(({ id, kind }) => ({ id, kind })))
    expect(themeBy(PHONE_THEME).colors).toMatchObject({ bg: '#0b0b0b', surfaceRaised: '#222222', fgMuted: '#a8a8a8' })
    expect(themeBy('no-such-theme').id).toBe('floti-black')
  })

  it.each(themes)('$id draws words that can be read on the page and on a sheet', ({ colors }) => {
    expect(contrastRatio(color(colors.fgMuted), color(colors.surfaceRaised))).toBeGreaterThanOrEqual(4.5)
    for (const ground of [colors.bg, colors.surface]) {
      for (const word of [colors.fg, colors.fgMuted, colors.fgSubtle, colors.warn, colors.danger, colors.success]) {
        expect(contrastRatio(color(word), color(ground))).toBeGreaterThanOrEqual(4.5)
      }
    }
  })

  const accents = [null, ...ACCENT_SWATCHES.map(({ hex }) => hex)]
  it.each(themes)('$id has every label read on the fill it stands on, in every accent', ({ id }) => {
    for (const { colors, tones, fills } of accents.map((accent) => themeBy(id, accent))) {
      for (const ground of [color(colors.bg), color(colors.surface), color(colors.surfaceRaised)]) {
        const on = (fill: string, label: string) => contrastRatio(over(ground, label), over(ground, fill))
        expect(on(fills.main, colors.bg)).toBeGreaterThanOrEqual(4.5)
        expect(on(fills.mainPressed, colors.bg)).toBeGreaterThanOrEqual(4.5)
        for (const fill of [fills.faint, fills.plain, fills.pressed, fills.chosen, fills.chosenPressed]) {
          expect(on(fill, colors.fg)).toBeGreaterThanOrEqual(4.5)
        }
        expect(on(fills.plain, tones.soft)).toBeGreaterThanOrEqual(4.5)
      }
    }
  })

  it('draws a program’s mark in its own colour, moved only where the theme hides it', () => {
    expect([...themeBy('floti-black').marks]).toEqual([
      ['claude-code', '#d97757'],
      ['antigravity', '#7ea6e8']
    ])
    expect(themeBy('daylight').marks.get('claude-code')).toBe('#bd6a51')
  })
})

describe('pageTheme', () => {
  it.each(themes)('gives a plugin’s page every role of $id', (theme) => {
    const { kind, tokens } = pageTheme(theme)
    expect(kind).toBe(theme.kind)
    expect(Object.keys(tokens).sort()).toEqual([...THEME_TOKENS].sort())
    expect(Object.values(tokens).every((value) => parseColor(value) !== null)).toBe(true)
  })
})

describe('the controls and the screens', () => {
  const src = fileURLToPath(new URL('..', import.meta.url))
  const files = [
    ...readdirSync(`${src}/components`)
      .filter((name) => name.endsWith('.tsx'))
      .map((name) => `components/${name}`),
    ...['screens', 'artifacts', 'launch', 'notify', 'plugins', 'pictures'].flatMap((folder) =>
      readdirSync(`${src}/${folder}`)
        .filter((name) => name.endsWith('.tsx'))
        .map((name) => `${folder}/${name}`)
    ),
    ...['ArtifactPage', 'Pager', 'SessionPage', 'SessionScreen', 'Strip', 'ViewSwitch', 'terminal/KeyBar', 'terminal/KeyFace', 'terminal/KeysRow', 'terminal/Terminal', 'terminal/parts'].map(
      (name) => `session/${name}.tsx`
    ),
    'navigation/TabBar.tsx'
  ]

  it.each(files)('%s writes no colour, text size or corner of its own', (file) => {
    const source = readFileSync(`${src}/${file}`, 'utf8')
    expect(source.match(/#[0-9a-f]{3,8}\b|rgba?\(|(?:fontSize|lineHeight|border\w*Radius): *[\d.]+/gi)).toBeNull()
  })

  it('are no smaller to the touch than the least a control may be', () => {
    for (const size of [control.field, control.row, control.tallRow, control.bar]) {
      expect(size).toBeGreaterThanOrEqual(TOUCH)
    }
    expect(control.touch).toBeGreaterThanOrEqual(44)
  })
})
