import type { PluginLink, PluginLinks, PluginLinksEvent } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Span } from './markdown'

/** `held` with what became of it, the latest linked first. */
export function withLinks(held: PluginLinks, { links, gone }: PluginLinksEvent): PluginLinks {
  const replaced = new Set([...gone, ...links.map(({ id }) => id)])
  return { links: [...links, ...held.links.filter(({ id }) => !replaced.has(id))].sort((a, b) => b.at - a.at) }
}

/** The words that stand for a page, with the page's link. */
export type PageName = readonly [text: string, link: string]

/** The words of `links`, each once, for the page linked last. The same for the same words, whatever else is said of their pages. */
export function pageNames(links: readonly Pick<PluginLink, 'id' | 'text'>[]): readonly PageName[] {
  const names = new Map<string, string>()
  for (const { id, text } of links) if (text !== undefined && !names.has(text)) names.set(text, id)
  return [...names].sort(([a], [b]) => (a < b ? -1 : 1))
}

/** Finds the words that stand for pages. */
export interface PageFinder {
  readonly found: RegExp
  readonly links: ReadonlyMap<string, string>
}

const WORD = '[\\p{L}\\p{N}_]'
/** A name goes on where a dash or a dot joins it to more: `A-1-fix` and `A-1.2` are not `A-1`. */
const GOES_ON = `(?!${WORD}|[-.]${WORD})`
const COMES_FROM = new RegExp(`${WORD}[-.]?$`, 'u')

const literal = (text: string): string => text.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&')

/** What finds `names` in a text, or null where there are none to find. */
export function pageFinder(names: readonly PageName[]): PageFinder | null {
  if (names.length === 0) return null
  const longestFirst = names.map(([text]) => text).sort((a, b) => b.length - a.length)
  // Most places in a text begin none of them.
  const begins = [...new Set(longestFirst.map((text) => literal(String.fromCodePoint(text.codePointAt(0)!))))].join('|')
  return { found: new RegExp(`(?=${begins})(?:${longestFirst.map(literal).join('|')})${GOES_ON}`, 'gu'), links: new Map(names) }
}

/** A stretch of what is said, with the link of the page its words stand for. */
export interface PageSpan extends Span {
  readonly page?: string
}

/** `spans` with the words that stand for pages apart. Code and what is a link already stay as they are. */
export function withPages(spans: readonly Span[], finder: PageFinder | null): readonly PageSpan[] {
  if (finder === null) return spans
  return spans.flatMap((span) => (span.code || span.href !== undefined || span.file || span.link ? [span] : split(span, finder)))
}

const CODE = /(`+)[^`]+\1/g

function split(span: Span, { found, links }: PageFinder): readonly PageSpan[] {
  const { text } = span
  // A person's own message is one plain span, its code still between its marks.
  const code = text.includes('`') ? [...text.matchAll(CODE)] : []
  const parts: PageSpan[] = []
  let from = 0
  for (const { 0: name, index } of text.matchAll(found)) {
    if (code.some((each) => index > each.index && index < each.index + each[0].length)) continue
    if (COMES_FROM.test(text.slice(Math.max(0, index - 3), index))) continue
    if (index > from) parts.push({ ...span, text: text.slice(from, index) })
    from = index + name.length
    parts.push({ ...span, text: name, page: links.get(name)! })
  }
  if (parts.length === 0) return [span]
  if (from < text.length) parts.push({ ...span, text: text.slice(from) })
  return parts
}
