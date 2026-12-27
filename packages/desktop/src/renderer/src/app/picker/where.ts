import type { PickerProject } from './choices'

/** A folder on a host. */
export interface FolderAt {
  host: string
  path: string
}

export interface WhereFacts {
  host: string
  /** The folders of what is in front and of the panels before it, the latest first. */
  folders: readonly FolderAt[]
  /** The host's home folder, or null where the window does not know it. */
  home: string | null
  /** The folders Floti knows there, or undefined while the host has not said. */
  known: ReadonlyArray<{ path: string; label: string }> | undefined
  projectName: (path: string) => string
}

const norm = (path: string): string => path.replace(/[\\/]+/g, '/').replace(/\/$/, '').toLowerCase()
const holds = (root: string, path: string): boolean => norm(path) === norm(root) || norm(path).startsWith(`${norm(root)}/`)

/**
 * Where the picker opens things: the folder of a new terminal, and the project
 * whose files it finds. A session may run in a folder Floti does not know: a
 * terminal opens there, and the files are those of the last project that was in
 * front, or the host's first.
 */
export function whereOn({ host, folders, home, known, projectName }: WhereFacts): { folder: string | null; project: PickerProject | null } {
  const there = folders.filter((each) => each.host === host).map(({ path }) => path)
  const first = known?.[0]
  const inKnown = there.find((path) => known === undefined || known.some((each) => holds(each.path, path)))
  return {
    folder: there[0] ?? first?.path ?? home,
    project: inKnown !== undefined ? { path: inKnown, name: projectName(inKnown) } : first === undefined ? null : { path: first.path, name: first.label }
  }
}
