import type { SessionDoing } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/**
 * Whether what a tool was called on is a path, whose end says the most: the
 * file is there. A command and a web address say it at their start.
 */
export function isPath(summary: string): boolean {
  if (/^[a-z][a-z\d+.-]+:\/\//i.test(summary)) return false
  // One that begins as a path may have spaces in it, unless what follows is an option.
  if (/^(?:[a-z]:)?[\\/]|^~[\\/]|^\.{1,2}[\\/]/i.test(summary)) return !/\s-|[|&;<>]/.test(summary)
  return /^\S*[\\/]\S*$/.test(summary)
}

/** The mark of a call, by what its tool does. */
export type ToolGlyph = 'terminal' | 'pencil' | 'search' | 'file' | 'agent' | 'tool'

/** What the usual tools of the agents do. Any other is a tool. */
const GLYPHS: readonly (readonly [RegExp, ToolGlyph])[] = [
  [/bash|shell|terminal|command|exec/i, 'terminal'],
  [/edit|write|patch|replace/i, 'pencil'],
  [/grep|glob|search|find|list/i, 'search'],
  [/read|view|open|fetch/i, 'file'],
  [/task|agent/i, 'agent']
]

export function glyphOf(tool: string): ToolGlyph {
  return GLYPHS.find(([names]) => names.test(tool))?.[1] ?? 'tool'
}

/** What a run of calls did, in a few words: how many files were read where that is all of it. `glyph` is null where no one kind of call says what it did. */
export function runSays(tools: readonly { readonly name: string }[]): { readonly says: string; readonly glyph: ToolGlyph | null } {
  const [glyph, ...others] = new Set(tools.map(({ name }) => glyphOf(name)))
  const count = String(tools.length)
  if (others.length === 0) {
    if (glyph === 'file') return { says: `Read ${count} files`, glyph }
    if (glyph === 'terminal') return { says: `Ran ${count} commands`, glyph }
    if (glyph === 'search') return { says: `Searched ${count} times`, glyph }
  }
  return { says: `Used ${count} tools`, glyph: null }
}

/** The file a call read or wrote, or null for any other call and for a path that was cut. */
export function fileOf({ name, summary }: { readonly name: string; readonly summary: string }): string | null {
  const glyph = glyphOf(name)
  // The host cannot tell whose home `~` is.
  return (glyph === 'file' || glyph === 'pencil') && isPath(summary) && !/^~|…$|[\\/]$/.test(summary) ? summary : null
}

/** `ms` as `42s`, `3m 05s` or `1h 12m`. */
export function lasting(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1_000))
  const two = (n: number) => String(n).padStart(2, '0')
  if (seconds < 60) return `${seconds}s`
  if (seconds < 3_600) return `${Math.floor(seconds / 60)}m ${two(seconds % 60)}s`
  return `${Math.floor(seconds / 3_600)}h ${two(Math.floor(seconds / 60) % 60)}m`
}

/** What a session on a local model waits for before its answer begins, as its status line says it. */
export function doingSays(doing: SessionDoing): string {
  switch (doing.kind) {
    case 'waitingForModel':
      return `Waiting for ${doing.model}`
    case 'loadingModel':
      return `Loading ${doing.model}`
    case 'readingMessage':
      return 'Reading your message'
  }
}
