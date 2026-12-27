// @vitest-environment jsdom
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'

/**
 * The chart an artifact's page draws with (`floti/chart.js`): what it reads
 * from the CSV inside it and what it says. How it looks is seen in pictures.
 */

const SCRIPT = join(__dirname, '../../../crates/host/src/server/features/artifacts/shipped/chart.js')

beforeAll(() => {
  // jsdom lays nothing out: an element is given a width, and never resizes.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe(): void {}
      disconnect(): void {}
    }
  )
  Object.defineProperty(HTMLElement.prototype, 'clientWidth', { configurable: true, get: () => 800 })
  // As a page runs it: a classic script.
  new Function(readFileSync(SCRIPT, 'utf8'))()
})

afterEach(() => document.body.replaceChildren())

function chart(csv: string, attributes: Record<string, string> = {}): ShadowRoot {
  const element = document.createElement('floti-chart')
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value)
  element.textContent = csv
  document.body.append(element)
  return element.shadowRoot!
}

/** The table a screen reader is given: every number the chart was read to hold. */
const numbers = (root: ShadowRoot): string[][] =>
  [...root.querySelectorAll('tr')].map((row) => [...row.children].map((cell) => cell.textContent ?? ''))

const legend = (root: ShadowRoot): string[] =>
  [...root.querySelectorAll('.legend span')].map((name) => name.textContent ?? '')

describe('floti-chart', () => {
  it('names its series by the first row, and shows a legend for more than one', () => {
    const root = chart('\nStep,Before,After\nInstall,2.3,0.5\nCompile,2.1,1.5\n', { unit: 'min', title: 'By step' })
    expect(legend(root)).toEqual(['Before', 'After'])
    expect(numbers(root)).toEqual([
      ['', 'Before', 'After'],
      ['Install', '2.3\u00a0min', '0.5\u00a0min'],
      ['Compile', '2.1\u00a0min', '1.5\u00a0min']
    ])
    expect(root.querySelector('svg')?.getAttribute('aria-label')).toBe('By step')
    expect(root.querySelectorAll('svg > path')).toHaveLength(4)
  })

  it('takes the first row as names when they are numbers too', () => {
    const root = chart('Quarter,2024,2025\nQ1,3,5\nQ2,4,6')
    expect(legend(root)).toEqual(['2024', '2025'])
    expect(numbers(root)).toEqual([
      ['', '2024', '2025'],
      ['Q1', '3', '5'],
      ['Q2', '4', '6']
    ])
  })

  it('has no legend for one series', () => {
    expect(legend(chart('Day,Runs\nMon,3\nTue,5'))).toEqual([])
  })

  it('reads quoted cells, signs, currency and percent, and leaves a gap for no number', () => {
    const root = chart('City,Cost\n"Oslo, Norway","$1,200"\nRome,−3%\nBern,', { unit: '$' })
    expect(numbers(root).slice(1)).toEqual([
      ['Oslo, Norway', '$1,200'],
      ['Rome', '−$3'],
      ['Bern', '–']
    ])
    expect(root.querySelectorAll('svg > path')).toHaveLength(2)
  })

  it('breaks a line where a value is missing', () => {
    const root = chart('Day,Runs\n1,4\n2,5\n3,\n4,6\n5,7', { type: 'line' })
    expect(root.querySelectorAll('svg > path')).toHaveLength(2)
  })

  it('stacks to the sum, which the axis reaches', () => {
    const csv = 'M,A,B\nJan,60,50\nFeb,20,10'
    const highest = (root: ShadowRoot): number =>
      Math.max(...[...root.querySelectorAll('svg text')].map((text) => Number(text.textContent)).filter(Number.isFinite))
    expect(highest(chart(csv))).toBeLessThan(110)
    expect(highest(chart(csv, { stacked: '' }))).toBeGreaterThanOrEqual(110)
  })

  it('says what is wrong in place of a chart', () => {
    expect(chart('Day,Runs\na,1', { type: 'pie' }).textContent).toContain('bar, line or area, not pie')
    expect(chart('').textContent).toContain('no numbers')
    const nine = Array.from({ length: 9 }, (_, at) => at + 1).join(',')
    expect(chart(`Day,${nine}\na,${nine}`).textContent).toContain('at most 8 series')
  })

  it('draws text from the page as text, never as markup', () => {
    const root = chart('Name,<img src=x>\n<b>one</b>,1\ntwo,2', { title: '<i>t</i>' })
    expect(root.querySelector('img, b')).toBeNull()
    expect(root.querySelector('.title')?.textContent).toBe('<i>t</i>')
  })

  it('draws again when its numbers change', async () => {
    const root = chart('Day,Runs\nMon,3')
    root.host.textContent = 'Day,Runs\nMon,4'
    await vi.waitFor(() => expect(numbers(root)[1]).toEqual(['Mon', '4']))
  })

  it('tells a point by the arrow keys', () => {
    const root = chart('Day,Runs\nMon,3\nTue,5')
    const picture = root.querySelector('svg')!
    const press = (key: string): boolean => picture.dispatchEvent(new KeyboardEvent('keydown', { key }))
    const tip = root.querySelector<HTMLElement>('.tip')!
    expect(tip.hidden).toBe(true)
    press('ArrowRight')
    press('ArrowRight')
    expect(tip.textContent).toBe('Tue5')
    press('Escape')
    expect(tip.hidden).toBe(true)
  })
})
