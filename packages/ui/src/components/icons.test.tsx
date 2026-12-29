import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { flotiMarkAt } from './flotiMark'
import { FlotiMarkIcon } from './icons'

const ROOT = join(import.meta.dirname, '../../../..')
const spaced = (d: string): string => d.replace(/\s+/g, ' ').trim()

/** The ship of a file in `assets/brand/`: its first path, the eye's being the second. */
function shipOf(file: string): { viewBox: string; path: string } {
  const source = readFileSync(join(ROOT, 'assets/brand', file), 'utf8')
  return { viewBox: /viewBox="([^"]*)"/.exec(source)![1]!, path: spaced(/\sd="([^"]*)"/.exec(source)![1]!) }
}

describe('flotiMarkAt', () => {
  it.each([
    [16, 'ship-smallest.svg'],
    [27, 'ship-smallest.svg'],
    [28, 'ship-small.svg'],
    [39, 'ship-small.svg'],
    [40, 'ship-mid.svg'],
    [127, 'ship-mid.svg'],
    [128, 'ship-full.svg'],
    [512, 'ship-full.svg']
  ])('gives a mark of %ipx the ship of %s', (size, file) => {
    const { viewBox, path } = flotiMarkAt(size)
    expect({ viewBox, path: spaced(path) }).toEqual(shipOf(file))
  })

  it('is what the phone’s notifications draw, in the smallest cut', () => {
    const drawable = readFileSync(
      join(ROOT, 'packages/mobile/modules/push/android/src/main/res/drawable/floti_mark.xml'),
      'utf8'
    )
    expect(spaced(/android:pathData="([^"]*)"/.exec(drawable)![1]!)).toBe(spaced(flotiMarkAt(24).path))
  })
})

describe('FlotiMarkIcon', () => {
  it.each([16, 32, 64, 160])('is one path at %ipx, the cut for that size, in the colour of the text around it', (size) => {
    const { container } = render(<FlotiMarkIcon width={size} height={size} />)
    const svg = container.querySelector('svg')!
    const cut = flotiMarkAt(size)

    expect(svg.getAttribute('viewBox')).toBe(cut.viewBox)
    expect(svg.getAttribute('fill')).toBe('currentColor')
    expect(svg.getAttribute('stroke')).toBeNull()
    const paths = svg.querySelectorAll('path')
    expect(paths).toHaveLength(1)
    expect(paths[0]!.getAttribute('d')).toBe(cut.path)
    expect(paths[0]!.getAttribute('fill')).toBeNull()
  })

  it('is hidden from assistive technology unless it is labelled', () => {
    const { container } = render(<FlotiMarkIcon />)

    expect(container.querySelector('svg')!.getAttribute('aria-hidden')).toBe('true')
    expect(screen.queryByRole('img')).toBeNull()
  })

  it('is announced by its label where nothing beside it names Floti', () => {
    render(<FlotiMarkIcon role="img" aria-label="Floti" aria-hidden={false} width={20} height={20} />)

    const mark = screen.getByRole('img', { name: 'Floti' })
    expect(mark.getAttribute('width')).toBe('20')
    expect(mark.getAttribute('height')).toBe('20')
  })
})
