import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { cn } from './cn'

const css = readFileSync(join(import.meta.dirname, '../styles/theme.css'), 'utf8')
const named = (scale: string): string[] =>
  [...css.matchAll(new RegExp(`^ {2}--${scale}-([a-z]+):`, 'gm'))].map((match) => match[1] ?? '')

describe('cn', () => {
  it('takes every type size and corner of the stylesheet for what it is', () => {
    const sizes = named('text')
    expect(sizes.length).toBeGreaterThan(5)
    for (const size of sizes) {
      expect(cn(`text-${size}`, 'text-fg'), size).toBe(`text-${size} text-fg`)
      expect(cn(`text-${size}`, 'text-[11px]'), size).toBe('text-[11px]')
    }
    const corners = named('radius')
    expect(corners.length).toBeGreaterThan(5)
    for (const corner of corners) expect(cn('rounded-full', `rounded-${corner}`), corner).toBe(`rounded-${corner}`)
  })
})
