/**
 * What runs in a plain terminal, in words. The phone takes this file by its
 * path, so it imports nothing.
 */

/** What a host says of a plain terminal that names what runs in it. */
export interface TerminalSays {
  readonly shell: string
  readonly title: string | null
  /** Empty at the shell's prompt, and null where it is not known. */
  readonly running: readonly string[] | null
}

const baseName = (path: string): string => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1)

/** `C:\…\pwsh.exe` as `pwsh`. */
export const programName = (path: string): string => baseName(path).replace(/\.exe$/i, '')

/**
 * The part of a terminal's title that says what runs in it, or null. A shell
 * at its prompt titles its terminal with its own path or with where it is
 * (`C:\\…\\pwsh.exe`, `MINGW64:/c/work`, `me@box: ~`), and Windows' puts its
 * path before the command it runs.
 */
function titleOf({ title, shell }: TerminalSays): string | null {
  const text = (title ?? '').replace(/^(?:Administrator: )?[a-z]:\\.*?\.exe - /i, '').trim()
  if (text === '' || /^(?:MINGW|MSYS|UCRT|CLANG)\w*:/.test(text) || /^[\w.-]+@[\w.-]+:/.test(text)) return null
  if (/\.exe$/i.test(text) || programName(text).toLowerCase() === programName(shell).toLowerCase()) return null
  return text
}

/** The programs a terminal's shell runs, by name, without the console Windows starts beside them. */
export const programsIn = ({ running }: TerminalSays): string[] =>
  (running ?? []).filter((name) => !/^conhost(?:\.exe)?$/i.test(name)).map(programName)

/** What runs in a terminal, by the title that program gave or else its own name; null at the prompt and where nothing says. */
export function runsIn(terminal: TerminalSays): string | null {
  // Nothing runs, so a title is one the last program left behind.
  if (terminal.running?.length === 0) return null
  return titleOf(terminal) ?? programsIn(terminal)[0] ?? null
}
