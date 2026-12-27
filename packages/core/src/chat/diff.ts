import type {
  DiffHunk,
  EditChange,
  FileEdit
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

export interface DiffLine {
  /** `place`: where in the file the next lines are. */
  readonly kind: 'added' | 'removed' | 'same' | 'place'
  /** Its number in the file as it is now, or for a removed one as it was. Null where none was recorded. */
  readonly number: number | null
  readonly text: string
}

/** The lines of a diff, each with its number where the agent recorded one. */
export function linesOf({ hunks }: FileEdit): readonly DiffLine[] {
  return hunks.flatMap((hunk, index) => {
    let [before, after] = [hunk.oldStart ?? null, hunk.newStart ?? null]
    const place = placeOf(hunk, index === 0)
    const lines: DiffLine[] = place === null ? [] : [{ kind: 'place', number: null, text: place }]
    for (const line of hunk.lines) {
      const text = line.slice(1).replace(/\r$/, '').replaceAll('\t', '    ')
      switch (line.charAt(0)) {
        case '+':
          lines.push({ kind: 'added', number: after, text })
          after = next(after)
          break
        case '-':
          lines.push({ kind: 'removed', number: before, text })
          before = next(before)
          break
        case '\\':
          // Git's remark on the line over it.
          lines.push({ kind: 'place', number: null, text: line })
          break
        default:
          lines.push({ kind: 'same', number: after, text })
          before = next(before)
          after = next(after)
      }
    }
    return lines
  })
}

const next = (number: number | null) => (number === null ? null : number + 1)

/** A hunk's place, as a diff writes it. Without numbers it only parts one hunk from the one before. */
function placeOf({ oldStart, newStart, lines }: DiffHunk, first: boolean): string | null {
  const span = (sign: '+' | '-', start: number | undefined) =>
    start === undefined ? null : `${sign}${start},${lines.filter((line) => line[0] === sign || line[0] === ' ').length}`
  const spans = [span('-', oldStart), span('+', newStart)].filter((each) => each !== null)
  if (spans.length === 0) return first ? null : '@@'
  return `@@ ${spans.join(' ')} @@`
}

/** The line of the file as it is now where the first change is, or null for a new file and where no number was recorded. */
export function changedAt({ change, hunks }: FileEdit): number | null {
  if (change === 'added') return null
  for (const { newStart, lines } of hunks) {
    if (newStart === undefined) return null
    const before = lines.findIndex((line) => line.startsWith('+') || line.startsWith('-'))
    if (before !== -1) return Math.max(1, newStart + before)
  }
  return null
}

const VERBS: Record<EditChange, string> = { added: 'Created', changed: 'Edited', deleted: 'Deleted', moved: 'Moved' }

/** What was done to the files: one word for them all. */
export function verbOf(edits: readonly FileEdit[]): string {
  const [first] = edits
  return first && edits.every(({ change }) => change === first.change) ? VERBS[first.change] : VERBS.changed
}

/** A file's path as `within` gives it, with where it went for one that moved. */
export function pathOf({ path, movedTo }: FileEdit, folder: string | null): string {
  const from = within(path, folder)
  return movedTo === undefined ? from : `${from} → ${within(movedTo, folder)}`
}

/** `path` from the session's `folder` on. One outside it stays whole, which shows that it is elsewhere. */
export function within(path: string, folder: string | null): string {
  if (folder === null) return path
  // A drive or a share: Windows takes either slash, and capitals for small letters.
  const windows = /^([a-z]:|[\\/]{2})/i.test(folder)
  const same = (text: string) => (windows ? text.replaceAll('/', '\\').toLowerCase() : text)
  const base = folder.replace(windows ? /[\\/]+$/ : /\/+$/, '')
  const rest = path.slice(base.length)
  const inside = same(path.slice(0, base.length)) === same(base) && (windows ? /^[\\/]+[^\\/]/ : /^\/+[^/]/).test(rest)
  if (!inside || rest.split(/[\\/]/).includes('..')) return path
  return rest.replace(windows ? /^[\\/]+/ : /^\/+/, '')
}

export interface LineCounts {
  readonly added: number
  readonly removed: number
}

export function totalOf(edits: readonly FileEdit[]): LineCounts {
  return edits.reduce((sum, { added, removed }) => ({ added: sum.added + added, removed: sum.removed + removed }), {
    added: 0,
    removed: 0
  })
}

/** The counts as they are spoken. */
export function countsSpoken({ added, removed }: LineCounts): string {
  const lines = (count: number) => `${count} ${count === 1 ? 'line' : 'lines'}`
  return `${lines(added)} added, ${lines(removed)} removed`
}
