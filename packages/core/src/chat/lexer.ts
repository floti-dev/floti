import { Lexer, type Token, Tokenizer, type Tokens, type TokensList } from 'marked'

/**
 * What an agent's text may cost to read and to draw. An answer is nowhere near
 * any of these; past one, that part of it is shown as it was written.
 */
export const LIMITS = {
  /** The longest text that is read as Markdown at all. */
  characters: 60_000,
  /** Lists and quotes in one another. */
  depth: 12,
  /** Cells in all of an answer's tables, with those a short row leaves out. */
  cells: 1_000,
  /** The longest one paragraph, item or cell may be, and the marks in it, each of which may be looked for to its end. */
  inline: 4_000,
  marks: 200,
  /** Marks in all of an answer. */
  allMarks: 3_000
} as const

const MARKS = /[*_~`[\]<]+/g

/** `text` as it was written. */
const written = (text: string): Tokens.HTML => ({ type: 'html', raw: text, text, pre: false, block: true })

class BoundedTokenizer extends Tokenizer {
  #cells = 0

  override table(src: string): Tokens.Table | undefined {
    const found = this.rules.block.table.exec(src)
    if (!found) return undefined
    const [raw, , columns = '', rows = ''] = found
    // The parser fills every row to the width of the first.
    const cells = columns.split('|').length * (rows.split('\n').length + 1)
    if (this.#cells + cells > LIMITS.cells) return written(raw) as Token as Tokens.Table
    this.#cells += cells
    return super.table(src)
  }
}

/** Reads one text, within `LIMITS`. Throws for one that nests to be read over and over. */
export class BoundedLexer extends Lexer {
  #depth = 0
  #inside = false
  #marks = 0
  #left: number

  constructor(text: string) {
    super({ gfm: true, tokenizer: new BoundedTokenizer() })
    // Each depth reads what is in it again, and a quote may be read twice.
    this.#left = (text.length + 1) * 2 * (LIMITS.depth + 2)
  }

  override blockTokens(src: string, tokens?: Token[], lastParagraphClipped?: boolean): Token[]
  override blockTokens(src: string, tokens?: TokensList, lastParagraphClipped?: boolean): TokensList
  override blockTokens(src: string, tokens: Token[] = [], lastParagraphClipped = false): Token[] {
    this.#left -= src.length
    if (this.#left < 0) throw new Error('The text nests too much to read')
    if (this.#depth > LIMITS.depth) {
      tokens.push(written(src))
      return tokens
    }
    this.#depth++
    try {
      return super.blockTokens(src, tokens, lastParagraphClipped)
    } finally {
      this.#depth--
    }
  }

  override inlineTokens(src: string, tokens: Token[] = []): Token[] {
    // What is in a mark was counted with the text the mark is in.
    if (this.#inside) return super.inlineTokens(src, tokens)
    const marks = src.length > LIMITS.inline ? Infinity : (src.match(MARKS)?.length ?? 0)
    if (marks > LIMITS.marks || this.#marks + marks > LIMITS.allMarks) {
      tokens.push(written(src))
      return tokens
    }
    this.#marks += marks
    this.#inside = true
    try {
      return super.inlineTokens(src, tokens)
    } finally {
      this.#inside = false
    }
  }
}
