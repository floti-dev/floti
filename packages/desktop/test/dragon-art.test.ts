import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { circleIcon, clip, cutDragon, outlines, squareIcon } from '../scripts/dragon-art.mjs'

/** The app icon's art, cut from the brand's mark by a script. */

const BRAND = join(__dirname, '..', '..', '..', 'assets', 'brand')
const read = (name: string): string => readFileSync(join(BRAND, name), 'utf8').replaceAll('\r\n', '\n')
const mark = read('mark-colour.svg')

/** Every point of a path, control points included. */
const points = (d: string): number[][] => outlines(d).flat(2)

describe('the app icon’s art', () => {
  it('is what the script cuts from the colour mark', () => {
    expect(read('icon-dragon.svg')).toBe(squareIcon(mark))
    expect(read('icon-dragon-circle.svg')).toBe(circleIcon(mark))
  })

  it('holds the dragon’s body and one eye, and nothing of the ship', () => {
    const { body, eye } = cutDragon(mark, 161)
    expect(outlines(eye)).toHaveLength(1)
    for (const [x, y] of [...points(body), ...points(eye)]) {
      expect(x).toBeGreaterThanOrEqual(191)
      expect(y).toBeLessThanOrEqual(161)
    }
  })
})

describe('cutting an outline', () => {
  it('closes each part of one cut in several places by itself', () => {
    // A U on its side: two arms cross the line, the bend is left of it.
    const arms = outlines('M0 0L10 0L10 2L4 2L4 6L10 6L10 8L0 8Z')[0]!
    const cut = clip(arms, 0, 6, 1)
    expect(cut).toHaveLength(2)
    expect(cut.map((outline) => outline.flat().map((point) => point[1]!).sort()[0])).toEqual([0, 6])
    expect(clip(arms, 0, 6, -1)).toHaveLength(1)
  })

  it('keeps an outline whole or drops it when the line misses it', () => {
    const square = outlines('M0 0L4 0L4 4L0 4Z')[0]!
    expect(clip(square, 0, -1, 1)).toEqual([square])
    expect(clip(square, 0, 5, 1)).toEqual([])
  })

  it('refuses a command it does not read', () => {
    expect(() => outlines('M0 0H4Z')).toThrow('does not read: H4')
  })
})
