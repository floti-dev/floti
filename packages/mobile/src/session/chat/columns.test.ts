import { describe, expect, it } from 'vitest'
import { CELL_EDGE, columnWidths } from './columns'

const width = (text: string, scale = 1, code?: true) =>
  columnWidths([[[{ text: 'a' }]], [[{ text, ...(code && { code }) }]]], scale)[0] as number

describe('a table’s columns', () => {
  it('have room for a file name in one line, at any text size', () => {
    // Cascadia Mono at 13 is 7.62 wide.
    const name = 'payment-provider.ts'
    expect(width(name, 1, true)).toBeGreaterThanOrEqual(name.length * 7.62 + 2 * CELL_EDGE)
    expect(width(name, 1.5, true)).toBeGreaterThanOrEqual(name.length * 7.62 * 1.5 + 2 * CELL_EDGE)
  })

  it('wrap a long cell between its words, and grow for a long word only so far', () => {
    const sentence = width('one word after another '.repeat(20))
    expect(sentence).toBeLessThanOrEqual(240)
    expect(width('internationalization-and-more')).toBeGreaterThan(sentence)
    expect(width('x'.repeat(500))).toBe(320)
  })

  it('count a word that changes its look as one', () => {
    const parts = columnWidths([[[{ text: 'checkout' }, { text: '.integration', bold: true }, { text: '.test.tsx' }]]], 1)
    expect(parts[0]).toBe(width('checkout.integration.test.tsx'))
  })
})
