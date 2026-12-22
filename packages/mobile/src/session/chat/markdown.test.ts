import { describe, expect, it } from 'vitest'
import { type Block, parse, take, unitsOf, webAddress } from './markdown'

const spans = (text: string) => {
  const [block] = parse(text)
  return block?.kind === 'paragraph' ? block.spans : []
}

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
