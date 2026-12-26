import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { HUE_TINT_ALPHA, PALETTE_HUES } from '@floti/core/types'

/**
 * The primitives stylesheet a plugin page is served (`/__floti/floti.css`), read
 * as text: what it declares for the categorical palette. jsdom has no cascade
 * layers or `color-mix`, so the rules are checked as written; the shades they
 * reach are the theme's, which `bridge.test.ts` shows arrive on `<html>`.
 */
const css = readFileSync(join(import.meta.dirname, 'floti.css'), 'utf8')

/** The declarations of every rule with exactly this selector, together. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const found = [...css.matchAll(new RegExp(`(?:^|\\n)\\s*${escaped}\\s*\\{([^}]*)\\}`, 'g'))]
  if (found.length === 0) throw new Error(`floti.css has no rule for ${selector}`)
  return found.map((match) => match[1] ?? '').join('\n')
}

describe('floti.css: a tag, chip or dot marked with a palette hue by name', () => {
  it.each(PALETTE_HUES.map((hue) => [hue] as const))('data-hue="%s" draws in that hue’s theme token', (hue) => {
    expect(rule(`[data-hue='${hue}']`)).toMatch(new RegExp(`--floti-hue:\\s*var\\(--floti-hue-${hue}\\);`))
  })

  it('names the hues Trackr stores a project colour as', () => {
    for (const hue of ['blue', 'orange', 'green', 'amber', 'pink']) expect(() => rule(`[data-hue='${hue}']`)).not.toThrow()
  })

  it('gives a chip its hue as text and a dot its hue as a fill', () => {
    expect(rule(':is(.floti-chip, .floti-dot)[data-hue]')).toMatch(/--floti-tone:\s*var\(--floti-hue\);/)
  })

  it('draws a palette tag as the hue’s tint behind the hue’s text, with no border', () => {
    const tag = rule('.floti-tag[data-hue]')
    expect(tag).toMatch(/border-color:\s*transparent;/)
    expect(tag).toMatch(/background:\s*color-mix\(in srgb, var\(--floti-hue\) var\(--floti-hue-tint\), transparent\);/)
    expect(tag).toMatch(/color:\s*var\(--floti-hue\);/)
  })

  it('mixes the tint at the weights the palette’s floors are measured at', () => {
    const weight = (selector: string): number => {
      const found = /--floti-hue-tint:\s*(\d+)%;/.exec(rule(selector))
      if (found === null) throw new Error(`${selector} sets no tint`)
      return Number(found[1]) / 100
    }
    expect(weight(':root')).toBe(HUE_TINT_ALPHA.light)
    expect(weight(':root.dark')).toBe(HUE_TINT_ALPHA.dark)
  })
})

describe('floti.css: what a page stands on', () => {
  it('is the plane on a computer and the sheet on a phone', () => {
    expect(rule(':where(body)')).toMatch(/background:\s*var\(--floti-ground\);/)
    expect(rule(':root')).toMatch(/--floti-ground:\s*var\(--floti-bg\);/)
    expect(rule(':root[data-touch]')).toMatch(/--floti-ground:\s*var\(--floti-surface\);/)
  })
})

describe('floti.css: a page on a phone, where <html> has data-touch', () => {
  /** What a `:root` rule sets a variable to. */
  function size(selector: string, name: string): string | undefined {
    return new RegExp(`${name}:\\s*([^;]+);`).exec(rule(selector))?.[1]
  }

  it.each(['--floti-control', '--floti-icon-control', '--floti-row-min', '--floti-line'])('%s is a finger’s 48px', (name) => {
    expect(size(':root[data-touch]', name)).toBe('48px')
  })

  it('sizes every control, row and option by those variables', () => {
    expect(rule('.floti-button')).toMatch(/[^-]height:\s*var\(--floti-control\);/)
    expect(rule(':root[data-touch] .floti-button')).toMatch(/min-height:\s*var\(--floti-control\);/)
    expect(rule('.floti-icon-button')).toMatch(/[^-]height:\s*var\(--floti-icon-control\);/)
    expect(rule('.floti-row')).toMatch(/min-height:\s*var\(--floti-row-min\);/)
    expect(css).toMatch(/\.floti-input,\s*\.floti-select \{\s*height:\s*var\(--floti-control\);/)
    expect(rule(':where(select) option')).toMatch(/min-block-size:\s*var\(--floti-control\);/)
  })

  it('writes a field at 16px, under which iOS zooms the page into it, and the body at 15px', () => {
    expect(size(':root[data-touch]', '--floti-text-field')).toBe('16px')
    expect(size(':root[data-touch]', '--floti-text-body')).toBe('15px')
  })

  it('keeps the desktop’s sizes without it', () => {
    const desktop = {
      '--floti-control': '28px',
      '--floti-icon-control': '24px',
      '--floti-glyph': '14px',
      '--floti-row-min': 'auto',
      '--floti-text-body': '13px',
      '--floti-text-control': '12px',
      '--floti-text-field': '12px',
      '--floti-text-hint': '12px',
      '--floti-text-small': '11px',
      '--floti-text-caps': '10px',
      '--floti-text-mono': '11.5px'
    }
    for (const [name, value] of Object.entries(desktop)) expect([name, size(':root', name)]).toEqual([name, value])
  })

  it('has no hover rule a tap would leave on', () => {
    const withoutHoverBlocks = css.replace(/@media \(hover: hover\) \{(?:[^{}]*\{[^}]*\})*\s*\}/g, '')
    expect(withoutHoverBlocks).not.toBe(css)
    expect(withoutHoverBlocks).not.toContain(':hover')
  })
})
