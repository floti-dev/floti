import { useSyncExternalStore } from 'react'
import { fileKey, relativeTo } from './paths'

/*
 * Which folders are open in each project's tree, by its host and folder. Kept
 * for the window, so a tree that is closed and opened again is as it was, and
 * so a folder can be opened in one that is not on show yet.
 */
const open = new Map<string, ReadonlySet<string>>()
const listeners = new Set<() => void>()
const NONE: ReadonlySet<string> = new Set()

const read = (root: string, host: string): ReadonlySet<string> => open.get(fileKey(root, host)) ?? NONE

function write(root: string, host: string, folders: ReadonlySet<string>): void {
  open.set(fileKey(root, host), folders)
  for (const listener of listeners) listener()
}

const subscribe = (listener: () => void): (() => void) => {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

/** The open folders of a tree, by their paths in it. */
export const useOpenFolders = (root: string, host: string): ReadonlySet<string> =>
  useSyncExternalStore(subscribe, () => read(root, host))

export function toggleFolder(root: string, host: string, relPath: string): void {
  const next = new Set(read(root, host))
  if (!next.delete(relPath)) next.add(relPath)
  write(root, host, next)
}

/** Opens the folder `path` in its project's tree, and every folder on the way to it. */
export function openFolder(root: string, host: string, path: string): void {
  const parts = relativeTo(root, path)
    .split('/')
    .filter((part) => part !== '')
  if (parts.length === 0) return
  write(root, host, new Set([...read(root, host), ...parts.map((_, at) => parts.slice(0, at + 1).join('/'))]))
}
