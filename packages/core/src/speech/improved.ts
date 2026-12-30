import { withWords, type DraftPlace } from '../chat/spoken'

/** Which of the two texts there are of what was said is on show. */
export type Shows = 'improved' | 'original'

/** Part of a text, from one letter up to another. */
export interface Stretch {
  readonly start: number
  readonly end: number
}

/** What the button beside an improved text says, by the text that is on show. */
export const USE_OTHER: Record<Shows, string> = { improved: 'Use original', original: 'Use improved' }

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

/**
 * What differs between the two texts, as stretches of each to underline. Where
 * words only went, the one after them stands for them, so that a change can be
 * seen in both.
 */
export function changesOf(original: string, improved: string): Readonly<Record<Shows, readonly Stretch[]>> {
  const [from, to] = [tokensOf(original), tokensOf(improved)]
  const edits = joined(editsOf(from, to), from)
  const marked = (tokens: readonly Token[], text: string, side: Shows): Stretch[] => {
    const stretches: { start: number; end: number }[] = []
    for (const edit of edits) {
      const next = stretchOf(tokens, edit[side])
      const last = stretches.at(-1)
      if (next === null) continue
      if (last !== undefined && (next.start <= last.end || text.slice(last.end, next.start).trim() === '')) last.end = Math.max(last.end, next.end)
      else stretches.push({ ...next })
    }
    return stretches
  }
  return { original: marked(from, original, 'original'), improved: marked(to, improved, 'improved') }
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

/** A draft with one of the two texts said into it. */
export interface SaidDraft {
  readonly draft: string
  /** Where the text ends. */
  readonly caret: number
  /** What differs from the other text, as stretches of the draft. */
  readonly marks: readonly Stretch[]
}

/** The draft `before` with either text at `place`, or null where the two are the same. */
export function saidDrafts(before: string, place: DraftPlace, original: string, improved: string): Readonly<Record<Shows, SaidDraft>> | null {
  const texts = { original: original.trim(), improved: improved.trim() }
  if (texts.original === texts.improved || texts.original === '' || texts.improved === '') return null
  const changes = changesOf(texts.original, texts.improved)
  const drafted = (shows: Shows): SaidDraft => {
    const { draft, caret } = withWords(before, place, texts[shows])
    const from = caret - texts[shows].length
    return { draft, caret, marks: changes[shows].map(({ start, end }) => ({ start: from + start, end: from + end })) }
  }
  return { original: drafted('original'), improved: drafted('improved') }
}

/** The most letters taken out of a terminal again: programs show a longer paste as one mark, which goes with one press. */
const MOST_ERASED = 500
/** Letters that one press of Backspace takes away in any program, on one line. */
const PLAIN = /^[ -~\u00a0-\u00ac\u00ae-\u02ff\u0370-\u0482\u048a-\u052f\u1e00-\u1fff\u2010-\u2027\u20a0-\u20bf]+$/

/** What takes `typed` out of a terminal it was just put in, or null where that cannot be told. */
export const erasing = (typed: string): string | null => (typed.length <= MOST_ERASED && PLAIN.test(typed) ? '\x7f'.repeat(typed.length) : null)

/** What a terminal answers by itself, and the pointer moving or its wheel turning. */
// eslint-disable-next-line no-control-regex
const REPORT = /^(?:\x1b\[[IO]|\x1b\[<(?:3[2-9]|[4-9]\d|1\d\d);\d+;\d+M|\x1b\[<\d+;\d+;\d+m|\x1b\[[?>=]?[\d;]*(?:[cnR]|\$y)|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1bP[^\x1b]*\x1b\\)+$/

/** Whether `data`, which a terminal sends its program, can change what is typed there or where its cursor is. */
export const isTyped = (data: string): boolean => !REPORT.test(data)
