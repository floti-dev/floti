import { describe, expect, it, vi } from 'vitest'
import { LIMITS } from './lexer'
import { type Block, parse, parseNote, take, unitsOf, webAddress } from './markdown'

const spans = (text: string) => {
  const [block] = parse(text)
  return block?.kind === 'paragraph' ? block.spans : []
}

it.each([
  ['a closed block', '---\nname: a\n---\n\n# Title\n'],
  ['a block closed by dots', '---\nname: a\n...\n# Title\n'],
  ['a BOM and CRLF', '\uFEFF---\r\nname: a\r\n---\r\n# Title\r\n'],
  ['a block that is no YAML', '---\n: : :\n--- \n# Title\n']
])('leaves the frontmatter of a note out: %s', (_, text) => {
  expect(parseNote(text)).toEqual([{ kind: 'heading', level: 1, spans: [{ text: 'Title' }] }])
})

it('keeps a rule a note begins with, and one further down', () => {
  expect(parseNote('---\n\nnot closed').map(({ kind }) => kind)).toEqual(['rule', 'paragraph'])
  expect(parseNote('Text\n\n---\n\nmore\n\n---\n').map(({ kind }) => kind)).toEqual(['paragraph', 'rule', 'paragraph', 'rule'])
})

it('has the links of a note, and no path that its text only mentions', () => {
  const [block] = parseNote('See [the *plan*](my%20plan.md#Why), [[other_one#The end|that]], [[b]] and src/a.ts or `src/b.ts`.')
  const plan = { target: 'my plan.md', place: 'Why', isWiki: false }
  expect(block).toEqual({
    kind: 'paragraph',
    spans: [
      { text: 'See ' },
      { text: 'the ', link: plan },
      { text: 'plan', italic: true, link: plan },
      { text: ', ' },
      { text: 'that', link: { target: 'other_one', place: 'The end', isWiki: true } },
      { text: ', ' },
      { text: 'b', link: { target: 'b', place: null, isWiki: true } },
      { text: ' and src/a.ts or ' },
      { text: 'src/b.ts', code: true },
      { text: '.' }
    ]
  })
  // An answer has none: its brackets are its text.
  expect(spans('[[b]]')).toEqual([{ text: '[[b]]' }])
})

describe('an answer’s Markdown', () => {
  it('is blocks of text with their looks', () => {
    expect(parse('# Title\n\nSome **bold *both*** and `a < b`.\n\n---')).toEqual([
      { kind: 'heading', level: 1, spans: [{ text: 'Title' }] },
      {
        kind: 'paragraph',
        spans: [
          { text: 'Some ' },
          { text: 'bold ', bold: true },
          { text: 'both', bold: true, italic: true },
          { text: ' and ' },
          { text: 'a < b', code: true },
          { text: '.' }
        ]
      },
      { kind: 'rule' }
    ])
  })

  it('has lists in lists, tasks, quotes, code and tables', () => {
    const blocks = parse('3. one\n   - in\n4. two\n\n> said\n\n```ts x\nlet a\n```\n\n|a|b|\n|-|-|\n|1|`2`|\n\n- [x] did\n- [ ] will')
    expect(blocks.map(({ kind }) => kind)).toEqual(['list', 'quote', 'code', 'table', 'list'])
    expect(blocks[0]).toMatchObject({ start: 3, items: [{ blocks: [{}, { kind: 'list', start: null }] }, {}] })
    expect(blocks[2]).toEqual({ kind: 'code', language: 'ts', text: 'let a' })
    expect(blocks[3]).toMatchObject({ rows: [[[{ text: 'a' }], [{ text: 'b' }]], [[{ text: '1' }], [{ code: true }]]] })
    expect(blocks[4]).toMatchObject({ items: [{ done: true }, { done: false }] })
  })

  it('shows HTML as it was written, and what stands for a character as that', () => {
    expect(parse('<script>alert(1)</script>')).toEqual([
      { kind: 'paragraph', spans: [{ text: '<script>alert(1)</script>' }] }
    ])
    const text = (of: string) => spans(of).map((span) => span.text).join('')
    expect(text('a <b>c</b><br>d')).toBe('a <b>c</b>\nd')
    expect(text('a &lt; b &amp; &#65;&#x42; &unknown; "q"')).toBe('a < b & AB &unknown; "q"')
  })

  it('links only to web addresses', () => {
    expect(spans('[docs](https://example.com/a)')).toEqual([{ text: 'docs', href: 'https://example.com/a' }])
    expect(spans('see https://example.com')).toMatchObject([{ text: 'see ' }, { href: 'https://example.com' }])
    for (const href of ['javascript:alert(1)', 'intent://x#Intent;end', 'file:///etc/hosts', 'tel:1', 'https:///x', '/a']) {
      expect(spans(`[x](${href})`), href).toEqual([{ text: 'x' }])
      expect(webAddress(href), href).toBeNull()
    }
  })

  it('names the files in it: in text, as code and where a link leads, but not in a link to the web', () => {
    const file = { path: 'src/a.ts', line: null }
    expect(spans('In **src/a.ts:3**, `src/a.ts` and [there](src/a.ts#L9).')).toEqual([
      { text: 'In ' },
      { text: 'src/a.ts:3', bold: true, file: { ...file, line: 3 } },
      { text: ', ' },
      { text: 'src/a.ts', code: true, file },
      { text: ' and ' },
      { text: 'there', file: { ...file, line: 9 } },
      { text: '.' }
    ])
    expect(spans('[my notes](C:/my%20files/a.md)')).toMatchObject([{ file: { path: 'C:/my files/a.md' } }])
    expect(spans('[`src/a.ts`](https://example.com/a.ts)')).toEqual([{ text: 'src/a.ts', code: true, href: 'https://example.com/a.ts' }])
  })

  it('names an image and does not show it', () => {
    expect(spans('![a chart](https://example.com/a.png)')).toEqual([
      { text: 'a chart', href: 'https://example.com/a.png' }
    ])
  })

  it('is drawn as written where it nests or runs on past reading', () => {
    expect(unitsOf(parse('>'.repeat(20_000)))).toBeGreaterThan(0)
    const long = 'word '.repeat(50_000)
    expect(parse(long)).toEqual([{ kind: 'paragraph', spans: [{ text: long }] }])
  })
})

describe('what a text may cost', () => {
  /** How often the parser looks for something, which is what takes its time. */
  const searches = (text: string) => {
    const exec = vi.spyOn(RegExp.prototype, 'exec')
    parse(text)
    const count = exec.mock.calls.length
    exec.mockRestore()
    return count
  }
  const cellsIn = (blocks: readonly Block[]) =>
    blocks.reduce((sum, block) => sum + (block.kind === 'table' ? block.rows.flat().length : 0), 0)

  it('shows a table of far too many cells as it was written', () => {
    const table = `${'|a'.repeat(1_000)}|\n${'|-'.repeat(1_000)}|\n${'b\n'.repeat(1_000)}`
    expect(parse(table)).toEqual([{ kind: 'paragraph', spans: [{ text: table.trim() }] }])
    expect(searches(`${table} `)).toBeLessThan(200)
  })

  it('counts the cells of all its tables together', () => {
    const table = `|a|b|c|d|e|\n|-|-|-|-|-|\n${'x\n'.repeat(30)}\n`
    const blocks = parse(table.repeat(100))
    expect(blocks[0]?.kind).toBe('table')
    expect(cellsIn(blocks)).toBeLessThanOrEqual(LIMITS.cells)
    expect(blocks.at(-1)?.kind).toBe('paragraph')
  })

  it('shows marks that never close as they were written, for work that grows with the text', () => {
    const marks = (count: number) => '*a '.repeat(count)
    expect(parse(marks(20_000).trim())).toEqual([{ kind: 'paragraph', spans: [{ text: marks(20_000).trim() }] }])
    expect(searches(marks(10_000))).toBeLessThan(200)
    // In paragraphs that are each within the limit, too.
    const paragraphs = (count: number) => `${marks(150)}\n\n`.repeat(count)
    const [some, twice] = [searches(paragraphs(40)), searches(paragraphs(80))]
    expect(twice).toBeLessThan(some * 2)
  })

  it('reads lists and quotes in one another only so far, and loses none of the text', () => {
    for (const nest of ['> ', '- ']) {
      const text = `${nest.repeat(200)}end`
      const words = JSON.stringify(parse(text))
      expect(words).toContain('end')
      expect(words.split('"kind"').length).toBeLessThan(LIMITS.depth + 5)
    }
    expect(searches(`${'> '.repeat(12)}a\n${'b\n'.repeat(500)}`)).toBeLessThan(20_000)
  })
})

describe('the first of an answer', () => {
  const text = (blocks: readonly Block[]): string =>
    blocks
      .map((block) => {
        if (block.kind === 'paragraph' || block.kind === 'heading') return block.spans.map((span) => span.text).join('')
        if (block.kind === 'list') return block.items.map((item) => text(item.blocks)).join('|')
        return block.kind
      })
      .join('/')

  it('grows a word at a time, and a code block or a table comes whole', () => {
    const blocks = parse('One **two** three\n\n```\na b c\n```\n\n- four five\n- six')
    const seen = Array.from({ length: unitsOf(blocks) }, (_, n) => text(take(blocks, n + 1)).trimEnd())
    expect(seen).toEqual([
      'One',
      'One two',
      'One two three',
      'One two three/code',
      'One two three/code/four',
      'One two three/code/four five',
      'One two three/code/four five|six'
    ])
  })

  it('gives a block that is whole as it is, and fades in the last words of one that is not', () => {
    const blocks = parse('Done.\n\none two three four five six')
    const taken = take(blocks, 6)
    expect(taken[0]).toBe(blocks[0])
    expect(taken[1]).toMatchObject({
      spans: [{ text: 'one two ' }, { text: 'three ', opacity: 0.75 }, { opacity: 0.5 }, { text: 'five ', opacity: 0.25 }]
    })
    expect(take(blocks, unitsOf(blocks))).toEqual(blocks)
  })
})
