/** `path` with one kind of slash, and in one case where its computer is a Windows one, which takes either. */
function alike(path: string): string {
  const slashed = path.replaceAll('\\', '/').replace(/\/+$/, '')
  return /^([a-z]:|\/\/)/i.test(slashed) ? slashed.toLowerCase() : slashed
}

/** The innermost of `folders` that has `path` in it, or null for none. */
export function folderHolding(folders: readonly string[], path: string): string | null {
  const at = alike(path)
  return folders
    .filter((folder) => at === alike(folder) || at.startsWith(`${alike(folder)}/`))
    .reduce<string | null>((most, folder) => (most !== null && most.length >= folder.length ? most : folder), null)
}

/** `path` from `folder` on, for a folder that has it in it. */
export const pathIn = (folder: string, path: string): string =>
  path.replaceAll('\\', '/').slice(alike(folder).length).replace(/^\/+/, '')

/** Whether a change of `changed`, said from the folder `path` stands in, is one of it. Null is a change of anything. */
export const isAmong = (changed: readonly string[] | null, path: string): boolean => {
  const name = pathIn(parentOf(path), path).toLowerCase()
  return changed === null || changed.some((each) => each.toLowerCase() === name)
}

/** Where in a file it is opened. */
export interface Place {
  readonly line?: number | undefined
  readonly heading?: string | undefined
  /** At its last line, and on with what is written after it. */
  readonly atEnd?: boolean | undefined
}

/** Whether `place` is one in particular, rather than wherever the file was left. */
export const namesPlace = ({ line, heading, atEnd }: Place): boolean => line !== undefined || heading !== undefined || atEnd === true

/** The folder `path` stands in. */
export const parentOf = (path: string): string => path.replace(/[\\/][^\\/]*[\\/]*$/, '') || path

export const isMarkdown = (path: string): boolean => /\.(md|markdown|mdx)$/i.test(path)
