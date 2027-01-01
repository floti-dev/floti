/** Part of a text, from one letter up to another. */
export interface Stretch {
  readonly start: number
  readonly end: number
}

interface Token extends Stretch {
  readonly text: string
  readonly isWord: boolean
}

/** Tokens `from` up to `to` of the original, which became those of the improved text. */
interface Edit {
  readonly original: Stretch
  readonly improved: Stretch
}

/** A word with what joins its parts, such as `don't` and `shop-api`, or one sign. */
const TOKEN = /[\p{L}\p{N}]+(?:['’._/-][\p{L}\p{N}]+)*|[^\s]/gu
const ENDS = /^[.!?]$/
/** Up to so many words that stayed between two changes are part of one. */
const JOINS = 2
/** The most there is to compare word by word, well over ten minutes of talk. */
const MOST_COMPARED = 9_000_000

const tokensOf = (text: string): Token[] =>
  [...text.matchAll(TOKEN)].map(({ 0: token, index }) => ({ text: token, start: index, end: index + token.length, isWord: /^[\p{L}\p{N}]/u.test(token) }))

/** What differs in `improved` from `original`. Where words only went, the one beside them stands for them. */
function changesOf(original: string, improved: string): Stretch[] {
  const [from, to] = [tokensOf(original), tokensOf(improved)]
  const stretches: { start: number; end: number }[] = []
  for (const edit of joined(editsOf(from, to), from)) {
    const next = stretchOf(to, edit.improved)
    const last = stretches.at(-1)
    if (next === null) continue
    if (last !== undefined && improved.slice(last.end, next.start).trim() === '') last.end = Math.max(last.end, next.end)
    else stretches.push({ start: next.start, end: next.end })
  }
  return stretches
}

function stretchOf(tokens: readonly Token[], { start, end }: Stretch): Stretch | null {
  const [first, last] = [tokens[start], tokens[end - 1]]
  if (start < end && first !== undefined && last !== undefined) return { start: first.start, end: last.end }
  return (first?.isWord === true ? first : tokens.slice(0, start).findLast(({ isWord }) => isWord)) ?? first ?? null
}

/** The changes from one to the other, by the longest run of tokens they share. */
function editsOf(from: readonly Token[], to: readonly Token[]): Edit[] {
  const isSame = (a: number, b: number): boolean => from[a]?.text === to[b]?.text
  let head = 0
  while (head < from.length && head < to.length && isSame(head, head)) head++
  let [fromEnd, toEnd] = [from.length, to.length]
  while (fromEnd > head && toEnd > head && isSame(fromEnd - 1, toEnd - 1)) {
    fromEnd--
    toEnd--
  }
  const [rows, columns] = [fromEnd - head, toEnd - head]
  if (rows === 0 && columns === 0) return []
  const whole = { original: { start: head, end: fromEnd }, improved: { start: head, end: toEnd } }
  if (rows === 0 || columns === 0 || rows * columns > MOST_COMPARED) return [whole]
  const width = columns + 1
  // How many tokens the rest of each shares, from there on.
  const shared = new Uint16Array((rows + 1) * width)
  const at = (row: number, column: number): number => shared[row * width + column] ?? 0
  for (let row = rows - 1; row >= 0; row--) {
    for (let column = columns - 1; column >= 0; column--) {
      shared[row * width + column] = isSame(head + row, head + column) ? at(row + 1, column + 1) + 1 : Math.max(at(row + 1, column), at(row, column + 1))
    }
  }
  const edits: Edit[] = []
  let [row, column] = [0, 0]
  while (row < rows || column < columns) {
    const [wasRow, wasColumn] = [row, column]
    while ((row < rows || column < columns) && !(row < rows && column < columns && isSame(head + row, head + column))) {
      if (column >= columns || (row < rows && at(row + 1, column) >= at(row, column + 1))) row++
      else column++
    }
    if (row > wasRow || column > wasColumn) {
      edits.push({ original: { start: head + wasRow, end: head + row }, improved: { start: head + wasColumn, end: head + column } })
    }
    while (row < rows && column < columns && isSame(head + row, head + column)) {
      row++
      column++
    }
  }
  return edits
}

/** `edits` with those joined that only a word or two of one sentence is between. */
function joined(edits: readonly Edit[], from: readonly Token[]): Edit[] {
  const all: Edit[] = []
  for (const edit of edits) {
    const last = all.at(-1)
    const between = last === undefined ? [] : from.slice(last.original.end, edit.original.start)
    if (last === undefined || between.filter(({ isWord }) => isWord).length > JOINS || between.some(({ text }) => ENDS.test(text))) all.push(edit)
    else all[all.length - 1] = { original: { start: last.original.start, end: edit.original.end }, improved: { start: last.improved.start, end: edit.improved.end } }
  }
  return all
}

/** What to underline of `improved`, said into a draft where it ends at `caret`. Both texts go in trimmed. */
export function marksOf(original: string, improved: string, caret: number): Stretch[] {
  const [from, to] = [original.trim(), improved.trim()]
  if (from === '' || to === '') return []
  const at = caret - to.length
  return changesOf(from, to).map(({ start, end }) => ({ start: at + start, end: at + end }))
}
