/** A file that a text names, and the line of it where the text says one. */
export interface NamedFile {
  readonly path: string
  readonly line: number | null
}

export interface Stretch {
  readonly text: string
  readonly file?: NamedFile
}

const LONGEST = 1_000
/** A line, a column after it and the end of a range: `:12`, `:12:3`, `:12-20`, `#L12-L20`. */
const PLACE = /(?::(\d{1,7})(?:[:-]\d+)*|#L(\d{1,7})(?:-L?\d+)?)$/
const DRIVE = /^[a-z]:(?=[\\/])/i
/** A pattern, a variable, an assignment or a list is no path. */
const NOT_IN_A_PATH = /[*?"<>|{}$%`=,;:\n\r…]/
/** Only what plainly begins as a path may have spaces in it: a command does not. */
const BEGINS = /^(?:[a-z]:[\\/]|\\\\|\.{1,2}[\\/]|\/[^\s/]+\/)/i
/** `.env`, or a name with an ending: a web route, a branch and `and/or` have none. */
const FILE = /^(?:.*[^.])?\.[a-z][\w-]{0,15}$/i
/** `example.com/`, which is no folder. */
const SITE = /^[\w-]+(?:\.[\w-]+)+$/

/**
 * The file `text` names, where all of it is a path, or null. It is one by its
 * looks: a folder in it and a name with an ending. Whether it is there only
 * its host can say. `~` is left out, as the host cannot tell whose home it is.
 */
export function namedFile(text: string): NamedFile | null {
  if (text.length > LONGEST || !/[\\/]/.test(text)) return null
  const place = PLACE.exec(text)
  const path = place ? text.slice(0, place.index) : text
  if (/^~|^\/\//.test(path) || NOT_IN_A_PATH.test(path.replace(DRIVE, ''))) return null
  if (/\s/.test(path) && (!BEGINS.test(path) || /^\s|\s$|\s-|\s[\\/]|&/.test(path))) return null
  const parts = path.split(/[\\/]/)
  if (parts.length < 2 || !FILE.test(parts.at(-1) ?? '') || SITE.test(parts[0] ?? '')) return null
  if (!closes(path, '(', ')') || !closes(path, '[', ']')) return null
  const line = place?.[1] ?? place?.[2]
  return { path, line: line === undefined ? null : Math.max(1, Number(line)) }
}

/**
 * The file a link leads to, or null. Its address is plainly a path, so a name
 * alone is one too, and what is after its `#` is a line or a heading.
 */
export function linkedFile(href: string): NamedFile | null {
  const cut = /#[^\\/]*$/.exec(href)?.index ?? href.length
  const [address, place] = [decoded(href.slice(0, cut)), href.slice(cut)]
  const file = namedFile(/[\\/]/.test(address) ? address : `./${address}`)
  if (file === null) return null
  const line = PLACE.exec(place)?.[2]
  return { path: file.path.replace(/^\.\//, ''), line: line === undefined ? file.line : Math.max(1, Number(line)) }
}

function decoded(href: string): string {
  try {
    return decodeURIComponent(href)
  } catch {
    return href
  }
}

const closes = (text: string, open: string, close: string): boolean => text.split(open).length === text.split(close).length

/** `text` in stretches, each file named in it one of its own. A path with spaces in it is found between backticks only. */
export function splitFiles(text: string): readonly Stretch[] {
  if (!/[\\/]/.test(text)) return [{ text }]
  const stretches: Stretch[] = []
  let from = 0
  for (const { 0: word, index } of text.matchAll(/`[^`\n]+`|[^\s`]+/g)) {
    const [start, end] = word.startsWith('`') ? [1, word.length - 1] : trimmed(word)
    const file = namedFile(word.slice(start, end))
    if (file === null) continue
    if (index + start > from) stretches.push({ text: text.slice(from, index + start) })
    from = index + end
    stretches.push({ text: text.slice(index + start, from), file })
  }
  if (from < text.length || stretches.length === 0) stretches.push({ text: text.slice(from) })
  return stretches
}

const BEFORE = '"\'“‘([<'
const AFTER = '"\'”’)]>.,;:!?…'

/** Where a word is without the marks of the sentence round it. */
function trimmed(word: string): [start: number, end: number] {
  let [start, end] = [0, word.length]
  while (start < end && BEFORE.includes(word.charAt(start))) start += 1
  while (end > start && AFTER.includes(word.charAt(end - 1))) end -= 1
  return [start, end]
}

/** Whether a path is whole: from a drive, a share or the root. */
export const isWhole = (path: string): boolean => /^([a-z]:[\\/]|[\\/]{2}[^\\/]|\/)/i.test(path)

/** Whether two whole paths are one file's: Windows takes either slash, and capitals for small letters. */
export function samePath(a: string, b: string): boolean {
  const key = (path: string) => (/^([a-z]:|[\\/]{2})/i.test(path) ? path.replaceAll('/', '\\').toLowerCase() : path)
  return key(a) === key(b)
}

/** `path` whole and in one spelling: from `folder` on where it is not absolute. */
export function wholePath(path: string, folder: string): string {
  const windows = /^([a-z]:|[\\/]{2})/i.test(folder)
  const separator = windows ? '\\' : '/'
  const isAbsolute = windows ? /^([a-z]:)?[\\/]/i.test(path) : path.startsWith('/')
  const drive = /^[a-z]:/i.exec(folder)?.[0] ?? ''
  const whole = !isAbsolute ? `${folder}${separator}${path}` : windows && /^[\\/](?![\\/])/.test(path) ? drive + path : path
  const [, start = '', rest = ''] = (windows ? /^([a-z]:[\\/]|[\\/]{2})?(.*)$/is : /^(\/)?(.*)$/s).exec(whole) ?? []
  const parts: string[] = []
  for (const part of rest.split(windows ? /[\\/]+/ : /\/+/)) {
    if (part === '..') parts.pop()
    else if (part !== '' && part !== '.') parts.push(part)
  }
  return (windows ? start.replaceAll('/', '\\') : start) + parts.join(separator)
}
