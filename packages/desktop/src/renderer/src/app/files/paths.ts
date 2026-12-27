import { LOCAL_HOST_KEY } from '@floti/core/types'

/** A folder's path as one is told from another: no separator at its end, and in one case. */
export const keyOf = (path: string): string => path.replace(/[\\/]+$/, '').toLowerCase()

/**
 * The key what the window knows of a file is held under: its path, and its
 * host when that is not this PC, so the same path on two hosts is two files.
 */
export const fileKey = (path: string, host: string = LOCAL_HOST_KEY): string =>
  host === LOCAL_HOST_KEY ? keyOf(path) : `${host}\u0000${keyOf(path)}`

/** The folder a whole path stands in. */
export function parentOf(path: string): string {
  const folder = path.replace(/[\\/]+[^\\/]*$/, '')
  // A drive or the root keeps its separator.
  return folder === '' ? '/' : /^[a-z]:$/i.test(folder) ? `${folder}\\` : folder
}

/** Whether a path is whole: from a drive, a share or the root. */
export const isWhole = (path: string): boolean => /^([a-z]:[\\/]|[\\/]{2}[^\\/]|\/)/i.test(path)

/** A path inside `root`, from a project-relative, forward-slashed one. */
export function joinRoot(root: string, relPath: string): string {
  const sep = root.includes('\\') ? '\\' : '/'
  return `${root.replace(/[\\/]+$/, '')}${sep}${relPath.split('/').join(sep)}`
}

/** The inverse, for a path known to be inside `root`. */
export function relativeTo(root: string, path: string): string {
  const base = root.replace(/[\\/]+$/, '')
  return path.slice(base.length + 1).split(/[\\/]/).join('/')
}
