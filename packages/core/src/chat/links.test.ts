import { expect, it } from 'vitest'
import type { PluginLink } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { pageFinder, pageNames, withLinks, withPages } from './links'

const link = (id: string, at: number, more: Partial<PluginLink> = {}): PluginLink => ({ id, plugin: 'ledger', tab: 'entry', params: {}, title: id, at, ...more })
const finder = (...texts: string[]) => pageFinder(texts.map((text) => [text, `to ${text}`]))
/** What of `text` is a link, with where it leads. */
const found = (text: string, ...names: string[]) =>
  withPages([{ text }], finder(...names)).flatMap(({ text, page }) => (page === undefined ? [] : [[text, page]]))

it('puts what changed in its place, the latest first, and drops what is gone', () => {
  const held = { links: [link('c', 3), link('b', 2), link('a', 1)] }
  const now = withLinks(held, { links: [link('a', 4), link('b', 2, { title: 'B' })], gone: ['c'] })
  expect(now.links.map(({ title, at }) => [title, at])).toEqual([['a', 4], ['B', 2]])
})

it('has the words of each page once, for the one linked last, whatever order they came in', () => {
  const links = [link('new', 3, { text: 'L-2' }), link('one', 2, { text: 'L-1' }), link('old', 1, { text: 'L-2' }), link('none', 0)]
  expect(pageNames(links)).toEqual([['L-1', 'one'], ['L-2', 'new']])
  expect(pageNames([links[1]!, links[0]!])).toEqual(pageNames(links))
  expect(pageFinder([])).toBeNull()
})

it('finds words only where they stand as a word', () => {
  for (const text of ['L-1', 'See L-1.', '(L-1)', 'L-1’s entry', '“L-1”, then', 'L-1: paid', 'on L-1/L-3', 'L-1 - paid', '- L-1']) {
    expect(found(text, 'L-1'), text).toEqual([['L-1', 'to L-1']])
  }
  for (const text of ['L-10', 'XL-1', 'éL-1', 'L-1é', 'L-1_a', 'L-1-fix', 'L-1.2', 'AB-L-1', 'l-1', 'L-']) {
    expect(found(text, 'L-1'), text).toEqual([])
  }
})

it('takes the longest words that stand there, and reads them as they are written', () => {
  expect(found('L-1 Rent and L-1 Rents', 'L-1', 'L-1 Rent')).toEqual([['L-1 Rent', 'to L-1 Rent'], ['L-1', 'to L-1']])
  expect(found('a.b (axb) [c]* 1/2', 'a.b', '[c]*', '1/2')).toEqual([['a.b', 'to a.b'], ['[c]*', 'to [c]*'], ['1/2', 'to 1/2']])
})

it('leaves code and links alone, and keeps how the words are set', () => {
  const spans = [
    { text: 'L-1', code: true as const },
    { text: 'L-1', href: 'https://example.com' },
    { text: 'L-1', file: { path: 'L-1', line: null } },
    { text: 'is L-1 now', bold: true as const }
  ]
  expect(withPages(spans, finder('L-1'))).toEqual([
    ...spans.slice(0, 3),
    { text: 'is ', bold: true },
    { text: 'L-1', bold: true, page: 'to L-1' },
    { text: ' now', bold: true }
  ])
  expect(withPages(spans, null)).toBe(spans)
})

it('leaves code alone in a message drawn as it was typed, and finds the words round it', () => {
  expect(found('`L-1` is not L-1', 'L-1')).toEqual([['L-1', 'to L-1']])
  for (const text of ['`run L-1 now`', '``L-1``', '```\non L-1\n```']) expect(found(text, 'L-1'), text).toEqual([])
  expect(found('a ` alone, then L-1', 'L-1')).toEqual([['L-1', 'to L-1']])
})
