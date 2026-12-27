import type { MarkedToken, Token } from 'marked'
import { BoundedLexer, LIMITS } from './lexer'
import { type NoteLink, noteLink, splitWikiLinks } from './noteLinks'
import { linkedFile, type NamedFile, namedFile, splitFiles } from './paths'

/** A stretch of text that looks one way. */
export interface Span {
  readonly text: string
  readonly bold?: true
  readonly italic?: true
  readonly struck?: true
  readonly code?: true
  /** An http or https address, and nothing else. */
  readonly href?: string
  /** The file it names, for one that is no link to the web. */
  readonly file?: NamedFile
  /** What it leads to, for a link in a note. */
  readonly link?: NoteLink
  /** How much of it shows, for a word that has just come. */
  readonly opacity?: number
}

export interface Item {
  readonly blocks: readonly Block[]
  /** For a task: whether it is done. */
  readonly done: boolean | null
}

/** A piece of an answer. It is drawn with native views, and never becomes HTML. */
export type Block =
  | { readonly kind: 'paragraph'; readonly spans: readonly Span[] }
  | { readonly kind: 'heading'; readonly level: number; readonly spans: readonly Span[] }
  | { readonly kind: 'code'; readonly language: string; readonly text: string }
  | { readonly kind: 'list'; readonly start: number | null; readonly items: readonly Item[] }
  | { readonly kind: 'quote'; readonly blocks: readonly Block[] }
  | { readonly kind: 'table'; readonly rows: readonly (readonly (readonly Span[])[])[] }
  | { readonly kind: 'rule' }

const parsed = new Map<string, readonly Block[]>()
const REMEMBERED = 300

/** An answer's Markdown as blocks. The latest few hundred are remembered. */
export function parse(text: string): readonly Block[] {
  const known = parsed.get(text)
  if (known) return known
  const blocks = read(text, false)
  if (parsed.size >= REMEMBERED) parsed.delete(parsed.keys().next().value as string)
  parsed.set(text, blocks)
  return blocks
}

/**
 * A note's Markdown as blocks. Its links lead to files ([`Span.link`]), a
 * `[[link]]` among them, and a path its text only mentions does not: it may be
 * from any folder on. The frontmatter at its top is no part of them.
 */
export const parseNote = (text: string): readonly Block[] => read(bodyOf(text), true)

/** A note after its frontmatter, which begins and ends where the host's `parse_note_frontmatter` says. */
function bodyOf(source: string): string {
  const text = source.replace(/^\uFEFF/, '')
  const lines = text.split('\n')
  if (lines[0]?.trim() !== '---') return text
  const end = lines.findIndex((line, at) => at > 0 && /^(---|\.\.\.)$/.test(line.trim()))
  return end === -1 ? text : lines.slice(end + 1).join('\n')
}

function read(text: string, isNote: boolean): readonly Block[] {
  const plain: Block[] = [{ kind: 'paragraph', spans: [{ text }] }]
  if (text.length > LIMITS.characters) return plain
  try {
    return blocksOf(new BoundedLexer(text).lex(text), isNote)
  } catch {
    // It nests deeper than it can be followed.
    return plain
  }
}

function blocksOf(tokens: readonly Token[], isNote: boolean): Block[] {
  return tokens.flatMap((token) => blockOf(token as MarkedToken, isNote))
}

function blockOf(token: MarkedToken, isNote: boolean): Block[] {
  switch (token.type) {
    case 'space':
    case 'def':
      return []
    case 'heading':
      return [{ kind: 'heading', level: token.depth, spans: spansOf(token.tokens, isNote) }]
    case 'code':
      return [{ kind: 'code', language: token.lang?.match(/^\S+/)?.[0] ?? '', text: token.text }]
    case 'blockquote':
      return [{ kind: 'quote', blocks: blocksOf(token.tokens, isNote) }]
    case 'list':
      return [
        {
          kind: 'list',
          start: token.ordered ? Number(token.start) : null,
          items: token.items.map((item) => ({
            blocks: blocksOf(item.tokens, isNote),
            done: item.task ? item.checked === true : null
          }))
        }
      ]
    case 'table':
      return [{ kind: 'table', rows: [token.header, ...token.rows].map((row) => row.map((cell) => spansOf(cell.tokens, isNote))) }]
    case 'hr':
      return [{ kind: 'rule' }]
    case 'paragraph':
      return [{ kind: 'paragraph', spans: spansOf(token.tokens, isNote) }]
    case 'text':
      return [{ kind: 'paragraph', spans: spansOf(token.tokens ?? [token], isNote) }]
    case 'checkbox':
      return []
    default:
      // HTML among them, which is shown as it was written.
      return token.raw.trim() === '' ? [] : [{ kind: 'paragraph', spans: [{ text: token.raw.trim() }] }]
  }
}

type Look = Omit<Span, 'text' | 'opacity'>

const LOOKS = ['bold', 'italic', 'struck'] as const

/** The spans of `tokens`, with the files they name. */
function spansOf(tokens: readonly Token[], isNote: boolean): Span[] {
  const spans: Span[] = []
  // Plain text comes in pieces, and a path can be in several.
  let plain: Span[] = []
  const name = () => {
    const [first] = plain
    if (!first) return
    const text = plain.map((span) => span.text).join('')
    const stretches: readonly Span[] = isNote ? splitWikiLinks(text) : splitFiles(text)
    spans.push(...(stretches.some(({ file, link }) => file || link) ? stretches.map((stretch) => ({ ...first, ...stretch })) : plain))
    plain = []
  }
  for (const span of looked(tokens, isNote)) {
    const isPlain = !span.code && !span.href && !span.file && !span.link
    if (!isPlain || LOOKS.some((look) => plain[0] && plain[0][look] !== span[look])) name()
    if (isPlain) plain.push(span)
    else {
      const file = !isNote && span.code && !span.href && !span.file ? namedFile(span.text) : null
      spans.push(file ? { ...span, file } : span)
    }
  }
  name()
  return spans
}

function looked(tokens: readonly Token[], isNote: boolean, look: Look = {}): Span[] {
  return tokens.flatMap((each): Span[] => {
    const token = each as MarkedToken
    switch (token.type) {
      case 'strong':
        return looked(token.tokens, isNote, { ...look, bold: true })
      case 'em':
        return looked(token.tokens, isNote, { ...look, italic: true })
      case 'del':
        return looked(token.tokens, isNote, { ...look, struck: true })
      case 'codespan':
        return [{ ...look, text: token.text, code: true }]
      case 'br':
        return [{ ...look, text: '\n' }]
      case 'link': {
        const inside = looked(token.tokens, isNote, look)
        const href = webAddress(token.href)
        if (href !== null) return inside.map((span) => ({ ...span, href }))
        if (isNote) {
          const link = noteLink(token.href)
          return link ? inside.map((span) => ({ ...span, link })) : inside
        }
        const file = linkedFile(token.href)
        return file ? inside.map((span) => ({ ...span, file })) : inside
      }
      case 'image': {
        // Fetching it would tell its server that the answer is being read.
        const href = webAddress(token.href)
        return [{ ...look, text: token.text || token.href, ...(href !== null && { href }) }]
      }
      case 'escape':
        return [{ ...look, text: token.text }]
      case 'text':
        return token.tokens ? looked(token.tokens, isNote, look) : [{ ...look, text: unescape(token.text) }]
      case 'checkbox':
        return []
      default:
        return [{ ...look, text: /^<br\s*\/?>$/i.test(token.raw) ? '\n' : token.raw }]
    }
  })
}

/** `href` when it is one that may be opened: http or https, with a host. */
export function webAddress(href: string): string | null {
  return /^https?:\/\/[^\s/?#]/i.test(href) && !/\s/.test(href) ? href : null
}

const ENTITIES: Readonly<Record<string, string>> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' }

function unescape(text: string): string {
  return text.replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|([a-z]+));/gi, (whole, decimal, hex, name) => {
    if (name) return ENTITIES[name] ?? whole
    const point = decimal ? Number(decimal) : Number.parseInt(hex, 16)
    return point > 0 && point <= 0x10ffff ? String.fromCodePoint(point) : whole
  })
}

const counted = new WeakMap<Block, number>()

/** How much there is to show: a word of text is one, and a code block, a table or a rule is one whole. */
export function unitsOf(blocks: readonly Block[]): number {
  return blocks.reduce((sum, block) => sum + unitsIn(block), 0)
}

function unitsIn(block: Block): number {
  const known = counted.get(block)
  if (known !== undefined) return known
  const units = count(block)
  counted.set(block, units)
  return units
}

function count(block: Block): number {
  switch (block.kind) {
    case 'paragraph':
    case 'heading':
      return block.spans.reduce((sum, { text }) => sum + wordsOf(text).length, 0)
    case 'list':
      return block.items.reduce((sum, item) => sum + Math.max(1, unitsOf(item.blocks)), 0)
    case 'quote':
      return unitsOf(block.blocks)
    default:
      return 1
  }
}

/** Each word with the space after it, and the space before the first. */
function wordsOf(text: string): string[] {
  return text.match(/^\s*\S+\s*|\S+\s*/g) ?? []
}

/** The first `units` of `blocks`. A block that is whole is the very one it was given. */
export function take(blocks: readonly Block[], units: number): Block[] {
  const taken: Block[] = []
  let left = units
  for (const block of blocks) {
    if (left <= 0) break
    const size = unitsIn(block)
    taken.push(size <= left ? block : cut(block, left))
    left -= size
  }
  return taken
}

function cut(block: Block, units: number): Block {
  switch (block.kind) {
    case 'paragraph':
    case 'heading':
      return { ...block, spans: cutSpans(block.spans, units) }
    case 'quote':
      return { ...block, blocks: take(block.blocks, units) }
    case 'list': {
      const items: Item[] = []
      let left = units
      for (const item of block.items) {
        if (left <= 0) break
        const size = Math.max(1, unitsOf(item.blocks))
        items.push(size <= left ? item : { ...item, blocks: take(item.blocks, left) })
        left -= size
      }
      return { ...block, items }
    }
    default:
      return block
  }
}

/** The last words fade in: the newest shows the least. */
const FADING = [0.75, 0.5, 0.25] as const

function cutSpans(spans: readonly Span[], units: number): Span[] {
  const steady = Math.max(0, units - FADING.length)
  const taken: Span[] = []
  let at = 0
  for (const span of spans) {
    if (at >= units) break
    const words = wordsOf(span.text)
    if (words.length === 0) taken.push(span)
    const still = words.slice(0, Math.max(0, steady - at))
    if (still.length > 0) taken.push({ ...span, text: still.join('') })
    words.slice(still.length, units - at).forEach((text, index) => {
      const opacity = FADING[at + still.length + index - steady]
      taken.push({ ...span, text, ...(opacity !== undefined && { opacity }) })
    })
    at += words.length
  }
  return taken
}
