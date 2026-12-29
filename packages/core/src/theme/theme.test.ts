import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { colorDistance, contrastRatio, formatColor, mix, parseColor } from './color'
import { DEFAULT_SETTINGS } from '../types'
import { readUserThemes, seedThemesDir, THEMES_README, writeThemeCopy } from './load'
import {
  ACCENT_SWATCHES,
  BUILTIN_THEMES,
  canvasOf,
  deriveAccent,
  deriveMessage,
  fitMark,
  fitWords,
  GREY_MESSAGES,
  HUE_TINT_ALPHA,
  hueForText,
  hueToken,
  PALETTE_HUES,
  PALETTE_MIN_DISTANCE,
  parseThemeFile,
  programMarks,
  resolveTheme,
  terminalLook,
  THEME_TOKENS,
  themeIdFromFileName,
  TRANSLUCENT_TOKENS,
  type ThemeChoice,
  type ThemeDefinition
} from './themes'

const must = <T>(value: T | null | undefined): T => {
  if (value === null || value === undefined) throw new Error('expected a value')
  return value
}

describe('parseColor', () => {
  it.each([
    ['#abc', '#aabbcc'],
    ['#ABCDEF', '#abcdef'],
    ['#11121a', '#11121a'],
    ['#ffffff80', 'rgb(255 255 255 / 0.502)'],
    ['#fff8', 'rgb(255 255 255 / 0.533)'],
    ['rgb(1 2 3)', '#010203'],
    ['rgb(1, 2, 3)', '#010203'],
    ['rgba(233, 233, 237, 0.08)', 'rgb(233 233 237 / 0.08)'],
    ['rgb(233 233 237 / 8%)', 'rgb(233 233 237 / 0.08)'],
    ['  rgb( 10 20 30 / .5 )  ', 'rgb(10 20 30 / 0.5)'],
    ['rgb(10 20 30 / 1)', '#0a141e']
  ])('reads %s as %s', (input, canonical) => {
    expect(formatColor(must(parseColor(input)))).toBe(canonical)
  })

  it.each([
    'red',
    'transparent',
    'hsl(10 20% 30%)',
    '#abcd1',
    '#ggg',
    'rgb(256 0 0)',
    'rgb(1 2)',
    'rgb(1 2 3 4 5)',
    'rgb(1 2 3 / 1.5)',
    'rgb(-1 2 3)',
    '#fff; } body { display: none',
    'rgb(1 2 3)) url(x',
    'var(--floti-bg)',
    ''
  ])('refuses %j', (input) => {
    expect(parseColor(input)).toBeNull()
  })
})

describe('built-in themes', () => {
  it.each(BUILTIN_THEMES.map((t) => [t.id, t] as const))('%s spells every token canonically', (_id, theme) => {
    for (const token of THEME_TOKENS) {
      const parsed = must(parseColor(theme.tokens[token]))
      expect(formatColor(parsed), token).toBe(theme.tokens[token])
      if (!TRANSLUCENT_TOKENS.has(token)) expect(parsed.a, `${token} is opaque`).toBe(1)
    }
  })

  /**
   * The floors the palettes were tuned to. Body text and the 11px chip text on
   * every ground they sit on; the accent as a mark (3:1, non-text) and as a
   * label (4.5:1).
   */
  it.each(BUILTIN_THEMES.map((t) => [t.id, t] as const))('%s holds its contrast floors', (_id, theme) => {
    const c = (token: keyof ThemeDefinition['tokens']) => must(parseColor(theme.tokens[token]))
    for (const ground of ['surface', 'surface-raised'] as const) {
      expect(contrastRatio(c('fg'), c(ground)), `fg on ${ground}`).toBeGreaterThanOrEqual(7)
      expect(contrastRatio(c('fg-muted'), c(ground)), `fg-muted on ${ground}`).toBeGreaterThanOrEqual(4.5)
      expect(contrastRatio(c('accent-text'), c(ground)), `accent-text on ${ground}`).toBeGreaterThanOrEqual(4.5)
    }
    expect(contrastRatio(c('fg-subtle'), c('surface')), 'fg-subtle on surface').toBeGreaterThanOrEqual(
      theme.kind === 'light' ? 4.5 : 3.5
    )
    expect(contrastRatio(c('accent'), c('surface')), 'accent mark').toBeGreaterThanOrEqual(3)
  })

  it.each(BUILTIN_THEMES.map((t) => [t.id, t] as const))(
    '%s gives every palette hue its own shade, readable as tag text on the island, the raised ground and its tint',
    (_id, theme) => {
      const c = (token: keyof ThemeDefinition['tokens']) => must(parseColor(theme.tokens[token]))
      const surface = c('surface')
      for (const hue of PALETTE_HUES) {
        const shade = c(hueToken(hue))
        const tint = mix(surface, shade, HUE_TINT_ALPHA[theme.kind])
        expect(contrastRatio(shade, surface), `${hue} on surface`).toBeGreaterThanOrEqual(4.5)
        expect(contrastRatio(shade, c('surface-raised')), `${hue} on surface-raised`).toBeGreaterThanOrEqual(4.5)
        expect(contrastRatio(shade, tint), `${hue} on its tag tint`).toBeGreaterThanOrEqual(4.5)
      }
      const shades = PALETTE_HUES.map((hue) => theme.tokens[hueToken(hue)])
      expect(new Set(shades).size, 'one shade per hue').toBe(PALETTE_HUES.length)
    }
  )

  it.each(BUILTIN_THEMES.map((t) => [t.id, t] as const))('%s keeps every two palette hues apart', (_id, theme) => {
    for (const [i, first] of PALETTE_HUES.entries()) {
      for (const second of PALETTE_HUES.slice(i + 1)) {
        const distance = colorDistance(
          must(parseColor(theme.tokens[hueToken(first)])),
          must(parseColor(theme.tokens[hueToken(second)]))
        )
        expect(distance, `${first} and ${second}`).toBeGreaterThanOrEqual(PALETTE_MIN_DISTANCE)
      }
    }
  })

  it('gives each built-in its own palette', () => {
    const palettes = BUILTIN_THEMES.map((t) => PALETTE_HUES.map((hue) => t.tokens[hueToken(hue)]).join())
    expect(new Set(palettes).size).toBe(BUILTIN_THEMES.length)
  })

  it('keeps Nocturne on the v1 dark values', () => {
    const nocturne = must(BUILTIN_THEMES.find((t) => t.id === 'nocturne'))
    expect(nocturne.tokens).toMatchObject({
      bg: '#12131f',
      surface: '#1a1c2b',
      hover: '#242639',
      fg: '#e9e9ed',
      accent: '#9184d9',
      'accent-text': '#d2cefd'
    })
  })

  it('opens in Black where nobody has chosen, whatever the system is in', () => {
    const { theme: preference, themeDark, themeLight, accentColor, messageColor } = DEFAULT_SETTINGS
    for (const systemDark of [true, false]) {
      const applied = resolveTheme({ preference, systemDark, themeDark, themeLight, accentColor, messageColor }, [])
      expect(applied).toMatchObject({ id: 'floti-black', kind: 'dark', fallback: false })
    }
  })
})

const tokensOf = (id: string) => must(BUILTIN_THEMES.find((t) => t.id === id)).tokens

describe('canvasOf', () => {
  it.each([
    ['floti-black', '#000000'],
    ['nocturne', '#070814'],
    ['graphite', '#1a1d23'],
    ['daylight', '#dbdde3']
  ])('is a step darker than a card in %s', (id, canvas) => {
    expect(canvasOf(tokensOf(id))).toBe(canvas)
  })

  it('stops at black for a card with no step left under it', () => {
    expect(canvasOf({ ...tokensOf('nocturne'), bg: '#000000' })).toBe('#000000')
  })
})

describe('fitWords', () => {
  it.each([
    ['floti-black', {}],
    ['nocturne', { 'fg-subtle': '#868a9b' }],
    ['graphite', { 'fg-subtle': '#9196a0' }],
    ['daylight', { 'fg-subtle': '#5b5e6e', 'accent-text': '#54489c', success: '#2c6c40', warn: '#7b5819', danger: '#a83737' }]
  ])('moves in %s only what cannot be read on every ground', (id, moved) => {
    expect(fitWords(tokensOf(id))).toEqual({ ...tokensOf(id), ...moved })
  })

  it('goes as far as the text colour for a word that never holds it, and no further', () => {
    const tokens = { ...tokensOf('floti-black'), 'surface-raised': '#777777', fg: '#999999' }
    expect(fitWords(tokens)['fg-subtle']).toBe('#999999')
  })
})

describe('fitMark', () => {
  it.each([
    ['floti-black', '#d97757', '#d97757'],
    ['graphite', '#7ea6e8', '#7ea6e8'],
    ['daylight', '#d97757', '#b3654f'],
    ['daylight', '#7ea6e8', '#617eb0']
  ])('in %s draws %s as %s', (id, own, drawn) => {
    expect(fitMark(tokensOf(id), own)).toBe(drawn)
  })
})

describe('programMarks', () => {
  it.each(BUILTIN_THEMES.map(({ id }) => id))('holds every program’s colour at 3:1 on every ground of %s', (id) => {
    const tokens = tokensOf(id)
    const marks = programMarks(tokens)
    expect([...marks.keys()]).toEqual(['claude-code', 'antigravity'])
    for (const color of [...marks.values(), tokens.fg]) {
      for (const ground of [canvasOf(tokens), tokens.bg, tokens.surface, tokens['surface-raised']]) {
        expect(contrastRatio(must(parseColor(color)), must(parseColor(ground)))).toBeGreaterThanOrEqual(3)
      }
    }
  })
})

describe('terminalLook', () => {
  it.each([
    ['floti-black', '#0b0b0b'],
    ['nocturne', '#12131f'],
    ['graphite', '#16181c']
  ])('stands on a ground of %s that its dimmest colour can be read on', (id, ground) => {
    const tokens = tokensOf(id)
    expect(terminalLook(tokens, 'dark')).toEqual({
      ground,
      fg: formatColor(mix(must(parseColor(ground)), must(parseColor(tokens.fg)), 0.82)),
      cursor: tokens.accent,
      selection: tokens['accent-soft-hover']
    })
  })

  it('keeps its own look in a light theme, and in a dark one with no ground for it', () => {
    expect(terminalLook(tokensOf('daylight'), 'light')).toBeNull()
    expect(terminalLook({ ...tokensOf('graphite'), 'surface-sunken': '#25282e' }, 'dark')).toBeNull()
  })
})

describe('themeIdFromFileName', () => {
  it.each([
    ['My Theme.json', 'my-theme'],
    ['solarized_light.JSON', 'solarized-light'],
    ['--odd--.json', 'odd'],
    ['é.json', null],
    ['.json', null]
  ])('%s is %s', (file, id) => {
    expect(themeIdFromFileName(file)).toBe(id)
  })
})

describe('parseThemeFile', () => {
  it('reads a theme that only says what it changes', () => {
    const parsed = parseThemeFile(
      'Warm.json',
      JSON.stringify({ name: 'Warm', extends: 'nocturne', colors: { bg: '#16131A', accent: 'rgb(217 160 102)' } })
    )
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) return
    const nocturne = must(BUILTIN_THEMES.find((t) => t.id === 'nocturne'))
    expect(parsed.theme).toMatchObject({ id: 'warm', name: 'Warm', kind: 'dark', builtin: false, file: 'Warm.json' })
    expect(parsed.theme.tokens.bg).toBe('#16131a')
    expect(parsed.theme.tokens.accent).toBe('#d9a066')
    expect(parsed.theme.tokens.surface).toBe(nocturne.tokens.surface)
    expect(parsed.theme.problems).toEqual([])
  })

  it('inherits from the built-in of its kind when it extends nothing', () => {
    const parsed = parseThemeFile('paper.json', JSON.stringify({ kind: 'light', colors: {} }))
    const daylight = must(BUILTIN_THEMES.find((t) => t.id === 'daylight'))
    expect(parsed.ok && parsed.theme.tokens).toEqual(daylight.tokens)
    expect(parsed.ok && parsed.theme.name).toBe('paper')
  })

  it('keeps the theme and names the problem when one value is wrong', () => {
    const parsed = parseThemeFile(
      'half.json',
      JSON.stringify({
        kind: 'dark',
        colours: {},
        colors: { bg: 'midnight', surface: 'rgb(0 0 0 / 0.5)', border: 'rgb(0 0 0 / 0.5)', sidebar: '#000000', fg: '#ffffff' }
      })
    )
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) return
    const nocturne = must(BUILTIN_THEMES.find((t) => t.id === 'nocturne'))
    expect(parsed.theme.tokens.bg).toBe(nocturne.tokens.bg)
    expect(parsed.theme.tokens.surface).toBe(nocturne.tokens.surface)
    expect(parsed.theme.tokens.border).toBe('rgb(0 0 0 / 0.5)')
    expect(parsed.theme.tokens.fg).toBe('#ffffff')
    expect(parsed.theme.problems).toHaveLength(4)
    expect(parsed.theme.problems.join('\n')).toMatch(/colours.*not a theme field/)
    expect(parsed.theme.problems.join('\n')).toMatch(/bg: "midnight" is not a colour/)
    expect(parsed.theme.problems.join('\n')).toMatch(/surface must be opaque/)
    expect(parsed.theme.problems.join('\n')).toMatch(/sidebar.*not a colour Floti uses/)
  })

  it('inherits every palette hue it does not set, and shows the one it does', () => {
    const graphite = must(BUILTIN_THEMES.find((t) => t.id === 'graphite'))
    const plain = parseThemeFile('slate.json', JSON.stringify({ extends: 'graphite', colors: { bg: '#202020' } }))
    const tinted = parseThemeFile('moss.json', JSON.stringify({ extends: 'graphite', colors: { 'hue-green': '#9AD48F' } }))
    if (!plain.ok || !tinted.ok) throw new Error('both files should load')
    for (const hue of PALETTE_HUES) expect(plain.theme.tokens[hueToken(hue)]).toBe(graphite.tokens[hueToken(hue)])
    expect(tinted.theme.tokens['hue-green']).toBe('#9ad48f')
    expect(tinted.theme.tokens['hue-blue']).toBe(graphite.tokens['hue-blue'])
    expect(tinted.theme.problems).toEqual([])

    const light = parseThemeFile('paper.json', JSON.stringify({ kind: 'light' }))
    const daylight = must(BUILTIN_THEMES.find((t) => t.id === 'daylight'))
    expect(light.ok && light.theme.tokens['hue-pink']).toBe(daylight.tokens['hue-pink'])
  })

  it('falls back to the extended theme for a translucent or unreadable palette hue, and names it', () => {
    const parsed = parseThemeFile(
      'faded.json',
      JSON.stringify({ extends: 'daylight', colors: { 'hue-blue': 'rgb(22 105 196 / 0.4)', 'hue-red': 'crimson' } })
    )
    if (!parsed.ok) throw new Error(parsed.message)
    const daylight = must(BUILTIN_THEMES.find((t) => t.id === 'daylight'))
    expect(parsed.theme.tokens['hue-blue']).toBe(daylight.tokens['hue-blue'])
    expect(parsed.theme.tokens['hue-red']).toBe(daylight.tokens['hue-red'])
    expect(parsed.theme.problems).toEqual([
      "hue-blue must be opaque; Daylight's was used",
      `hue-red: "crimson" is not a colour; Daylight's was used`
    ])
  })

  it.each([
    ['not JSON', 'x.json', '{ "kind": "dark", }', /not valid JSON/],
    ['an array', 'x.json', '[]', /JSON object/],
    ['no kind', 'x.json', '{ "colors": {} }', /dark or a light/],
    ['a bad kind', 'x.json', '{ "kind": "dusk" }', /"dark" or "light"/],
    ['extending a file', 'x.json', '{ "extends": "warm" }', /built-in theme/],
    ['a built-in id', 'Graphite.json', '{ "kind": "dark" }', /built-in theme’s name/],
    ['no id', '___.json', '{ "kind": "dark" }', /no letters or digits/]
  ])('skips a file with %s', (_what, file, text, message) => {
    const parsed = parseThemeFile(file, text)
    expect(parsed.ok).toBe(false)
    if (!parsed.ok) expect(parsed.message).toMatch(message)
  })
})

describe('hueForText', () => {
  it('gives the same text the same hue every time, whatever its case or spacing', () => {
    for (const tag of ['floti', 'notes', 'journal', 'design']) {
      expect(hueForText(tag)).toBe(hueForText(tag))
      expect(hueForText(` ${tag.toUpperCase()} `)).toBe(hueForText(tag))
    }
  })

  it('is fixed across releases for a known tag, so a tag keeps its colour after a restart or an update', () => {
    // Pinned: changing the hash recolours every tag a user has.
    expect(['floti', 'notes', 'reference', 'journal', 'task'].map(hueForText)).toMatchInlineSnapshot(`
      [
        "amber",
        "red",
        "blue",
        "green",
        "orange",
      ]
    `)
  })

  it('spreads different tags across the whole palette', () => {
    const tags = Array.from({ length: 800 }, (_, i) => `tag-${String(i)}`)
    const counts = new Map<string, number>()
    for (const tag of tags) {
      const hue = hueForText(tag)
      counts.set(hue, (counts.get(hue) ?? 0) + 1)
    }
    const share = tags.length / PALETTE_HUES.length
    for (const hue of PALETTE_HUES) {
      expect(counts.get(hue) ?? 0, hue).toBeGreaterThan(share * 0.7)
      expect(counts.get(hue) ?? 0, hue).toBeLessThan(share * 1.3)
    }
  })

  it('tells apart tags that differ by one character', () => {
    const hues = new Set(['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l'].map((x) => hueForText(`proj-${x}`)))
    expect(hues.size).toBeGreaterThanOrEqual(5)
  })
})

describe('deriveAccent', () => {
  /** Every swatch on every theme meets the floors the built-in accents were tuned to. */
  for (const theme of BUILTIN_THEMES) {
    it.each(ACCENT_SWATCHES.map((s) => [s.name, s.hex] as const))(`%s on ${theme.id}`, (_name, hex) => {
      const derived = deriveAccent(theme.tokens, theme.kind, hex)
      const surface = must(parseColor(theme.tokens.surface))
      expect(contrastRatio(must(parseColor(derived.accent)), surface)).toBeGreaterThanOrEqual(3)
      expect(contrastRatio(must(parseColor(derived['accent-text'])), surface)).toBeGreaterThanOrEqual(4.5)
      // The tints keep the theme's own alpha, on the derived accent.
      const soft = must(parseColor(derived['accent-soft']))
      expect(soft.a).toBe(must(parseColor(theme.tokens['accent-soft'])).a)
      expect(formatColor({ ...soft, a: 1 })).toBe(derived.accent)
    })
  }

  it('leaves an accent that already reads alone', () => {
    const nocturne = must(BUILTIN_THEMES.find((t) => t.id === 'nocturne'))
    expect(deriveAccent(nocturne.tokens, 'dark', '#d9a066').accent).toBe('#d9a066')
  })

  it('darkens one that does not, on a light theme', () => {
    const daylight = must(BUILTIN_THEMES.find((t) => t.id === 'daylight'))
    const accent = deriveAccent(daylight.tokens, 'light', '#d9a066').accent
    expect(accent).not.toBe('#d9a066')
    expect(must(parseColor(accent)).r).toBeLessThan(0xd9)
  })
})

describe('what the user’s messages stand on', () => {
  const accents = [null, ...ACCENT_SWATCHES.map(({ hex }) => hex)]

  it.each(BUILTIN_THEMES.map((t) => [t.id, t] as const))('is coloured on %s, and holds its words, links and code in every accent and choice', (id, theme) => {
    for (const accentColor of accents) {
      for (const messageColor of [...accents, GREY_MESSAGES]) {
        const { tokens } = resolveTheme(
          { preference: theme.kind, systemDark: true, themeDark: id, themeLight: id, accentColor, messageColor },
          []
        )
        const ground = must(parseColor(tokens.message))
        const fg = must(parseColor(tokens.fg))
        const said = `${String(messageColor)} with accent ${String(accentColor)}`
        const grey = deriveMessage(theme.tokens, theme.kind, GREY_MESSAGES)
        if (messageColor === GREY_MESSAGES) expect(tokens.message, said).toBe(grey)
        else expect(colorDistance(ground, must(parseColor(grey))), said).toBeGreaterThan(0.02)
        expect(contrastRatio(fg, ground), `text, ${said}`).toBeGreaterThanOrEqual(4.5)
        expect(contrastRatio(must(parseColor(tokens['accent-text'])), ground), `link, ${said}`).toBeGreaterThanOrEqual(4.5)
        expect(contrastRatio(mix(ground, fg, 0.82), ground), `code, ${said}`).toBeGreaterThanOrEqual(4.5)
      }
    }
  })

  it('is from a theme file’s own accent, or the palette’s blue where that is a grey, unless the file names it', () => {
    const messageOf = (colors: Record<string, string>): string => {
      const parsed = parseThemeFile('mine.json', JSON.stringify({ extends: 'floti-black', colors }))
      if (!parsed.ok) throw new Error(parsed.message)
      return parsed.theme.tokens.message
    }
    expect(messageOf({})).toBe(tokensOf('floti-black').message)
    expect(messageOf({ accent: '#dddddd' })).toBe(tokensOf('floti-black').message)
    expect(messageOf({ accent: '#4fc3b4' })).toBe(deriveAccent(tokensOf('floti-black'), 'dark', '#4fc3b4').message)
    expect(messageOf({ accent: '#4fc3b4', message: '#402030' })).toBe('#402030')
  })
})

describe('resolveTheme', () => {
  const choice = (over: Partial<ThemeChoice>): ThemeChoice => ({
    preference: 'system',
    systemDark: true,
    themeDark: 'nocturne',
    themeLight: 'daylight',
    accentColor: null,
    messageColor: null,
    ...over
  })
  const user = (): ThemeDefinition => {
    const parsed = parseThemeFile('ink.json', JSON.stringify({ kind: 'dark', colors: { bg: '#000000' } }))
    if (!parsed.ok) throw new Error(parsed.message)
    return parsed.theme
  }

  it('asks Windows only when the preference is system', () => {
    expect(resolveTheme(choice({ systemDark: true }), []).id).toBe('nocturne')
    expect(resolveTheme(choice({ systemDark: false }), []).id).toBe('daylight')
    expect(resolveTheme(choice({ preference: 'dark', systemDark: false }), []).id).toBe('nocturne')
    expect(resolveTheme(choice({ preference: 'light', systemDark: true }), []).id).toBe('daylight')
  })

  it('shows what each slot names, built-in or not', () => {
    expect(resolveTheme(choice({ themeDark: 'graphite' }), []).id).toBe('graphite')
    const applied = resolveTheme(choice({ themeDark: 'ink' }), [user()])
    expect(applied).toMatchObject({ id: 'ink', kind: 'dark', fallback: false })
    expect(applied.tokens.bg).toBe('#000000')
  })

  it('falls back to the built-in of the slot, not to the other slot, when a theme is gone', () => {
    const applied = resolveTheme(choice({ themeDark: 'ink' }), [])
    expect(applied).toMatchObject({ id: 'floti-black', kind: 'dark', fallback: true })
  })

  it('moves the words of a theme file that cannot be read on its canvas, and nothing else', () => {
    const dim: ThemeDefinition = { ...user(), tokens: { ...user().tokens, 'fg-subtle': '#555555' } }
    const { tokens } = resolveTheme(choice({ themeDark: 'ink' }), [dim])
    expect(tokens['fg-subtle']).not.toBe('#555555')
    expect(tokens).toEqual(fitWords(dim.tokens))
  })

  it('folds a chosen accent in, and only the accent', () => {
    const plain = resolveTheme(choice({}), [])
    const teal = resolveTheme(choice({ accentColor: '#4fc3b4' }), [])
    expect(teal.tokens.accent).toBe('#4fc3b4')
    expect(teal.tokens.bg).toBe(plain.tokens.bg)
    expect(teal.tokens['accent-fg']).toBe(plain.tokens['accent-fg'])
  })
})

describe('user themes on disk', () => {
  let dir: string
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'floti-themes-'))
  })
  afterEach(() => {
    rmSync(dir, { recursive: true, force: true })
  })

  it('reads every .json file and says why it skipped the rest', () => {
    // Two spellings of one id. Not `Ink` and `ink`: NTFS would make those one file.
    writeFileSync(join(dir, 'My Ink.json'), JSON.stringify({ kind: 'dark' }))
    writeFileSync(join(dir, 'my_ink.json'), JSON.stringify({ kind: 'light' }))
    writeFileSync(join(dir, 'broken.json'), '{')
    writeFileSync(join(dir, 'bom.json'), `\uFEFF${JSON.stringify({ kind: 'light' })}`)
    writeFileSync(join(dir, 'huge.json'), `{"kind":"dark","pad":"${'x'.repeat(70 * 1024)}"}`)
    writeFileSync(join(dir, 'README.md'), '# not a theme')
    mkdirSync(join(dir, 'folder.json'))

    const read = readUserThemes(dir)
    expect(read.themes.map((t) => t.id)).toEqual(['bom', 'my-ink'])
    expect(read.errors.map((e) => e.file).sort()).toEqual(['broken.json', 'huge.json', 'my_ink.json'])
    expect(read.errors.find((e) => e.file === 'my_ink.json')?.message).toMatch(/same id as My Ink.json/)
  })

  it('leaves a person their own black.json, beside the built-in Black', () => {
    writeFileSync(join(dir, 'black.json'), JSON.stringify({ name: 'Black', kind: 'dark', colors: { bg: '#000000' } }))
    const { themes, errors } = readUserThemes(dir)
    expect(errors).toEqual([])
    expect(themes.map((t) => t.id)).toEqual(['black'])
    const choice = { preference: 'dark', systemDark: true, themeDark: 'black', themeLight: 'daylight', accentColor: null, messageColor: null } as const
    expect(resolveTheme(choice, themes).tokens.bg).toBe('#000000')
    expect(resolveTheme({ ...choice, themeDark: 'floti-black' }, themes).tokens.bg).toBe('#0b0b0b')
  })

  it('has every built-in added since the first three under an id that is plainly Floti’s', () => {
    const added = BUILTIN_THEMES.map((t) => t.id).filter((id) => !['nocturne', 'graphite', 'daylight'].includes(id))
    expect(added.filter((id) => !id.startsWith('floti-'))).toEqual([])
  })

  it('is no themes, not an error, when the directory is absent', () => {
    expect(readUserThemes(join(dir, 'nope'))).toEqual({ themes: [], errors: [] })
  })

  it('seeds the README once, and never into a directory that exists', () => {
    const fresh = join(dir, 'themes')
    expect(seedThemesDir(fresh)).toEqual({ seeded: true, problem: null })
    expect(readFileSync(join(fresh, 'README.md'), 'utf8')).toBe(THEMES_README)
    writeFileSync(join(fresh, 'README.md'), 'edited')
    expect(seedThemesDir(fresh)).toEqual({ seeded: false, problem: null })
    expect(readFileSync(join(fresh, 'README.md'), 'utf8')).toBe('edited')
  })

  it('writes a duplicate that reads back as the same palette, without overwriting', () => {
    const graphite = must(BUILTIN_THEMES.find((t) => t.id === 'graphite'))
    const first = writeThemeCopy(dir, graphite)
    const second = writeThemeCopy(dir, graphite)
    expect(first.endsWith('graphite-copy.json')).toBe(true)
    expect(second.endsWith('graphite-copy-2.json')).toBe(true)
    expect(existsSync(first) && existsSync(second)).toBe(true)

    const read = readUserThemes(dir)
    expect(read.errors).toEqual([])
    const copy = must(read.themes.find((t) => t.id === 'graphite-copy'))
    expect(copy).toMatchObject({ name: 'Graphite copy', kind: 'dark', problems: [] })
    expect(copy.tokens).toEqual(graphite.tokens)
  })

  it('writes every palette hue into a duplicate, with the shades on screen', () => {
    const nocturne = must(BUILTIN_THEMES.find((t) => t.id === 'nocturne'))
    const written = JSON.parse(readFileSync(writeThemeCopy(dir, nocturne), 'utf8')) as { colors: Record<string, string> }
    for (const hue of PALETTE_HUES) expect(written.colors[hueToken(hue)], hue).toBe(nocturne.tokens[hueToken(hue)])
    const copy = must(readUserThemes(dir).themes.find((t) => t.id === 'nocturne-copy'))
    expect(copy.tokens).toEqual(nocturne.tokens)
    expect(copy.problems).toEqual([])
  })

  it('names the palette in the README it seeds', () => {
    for (const hue of PALETTE_HUES) expect(THEMES_README).toContain(`\`hue-${hue}\``)
  })
})
