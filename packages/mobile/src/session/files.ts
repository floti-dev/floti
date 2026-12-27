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

/** The folder `path` stands in. */
export const parentOf = (path: string): string => path.replace(/[\\/][^\\/]*[\\/]*$/, '') || path

export const isMarkdown = (path: string): boolean => /\.(md|markdown|mdx)$/i.test(path)
