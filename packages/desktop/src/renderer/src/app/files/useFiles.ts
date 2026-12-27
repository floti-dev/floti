import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ContentScope, FileListing, FileView } from '@floti/core'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import { bridgeFor } from '../bridge'
import { readable } from '../errors'
import { fileKey, keyOf, relativeTo } from './paths'

/**
 * The files open in panels, the lists Ctrl+P and the picker search, and the
 * watches that keep all of it current while a session changes the files.
 *
 * What is watched is exactly what is on screen: the project of each file and
 * each tree on show. Each host is told its whole set every time it changes.
 */

/** A file panel's file, as last read. */
export interface OpenFile {
  view: FileView | null
  /** The read itself failed; `view` keeps whatever was read before. */
  error: string | null
}

/** A project on a host, by its folder. */
export interface FilesRoot {
  root: string
  /** Absent for this PC's. */
  host?: string
}

/** A file panel on screen: its project, its path, and its host when that is not this PC. */
export interface ShownFile extends FilesRoot {
  path: string
}

export interface FilesOptions {
  /** The folder of whatever is in front, or null for what has none. Ctrl+P stays on the last. */
  front: FilesRoot | null
  /** The file panels on show - the ones worth reading and watching. */
  shown: readonly ShownFile[]
  /** The trees on show. */
  trees: readonly FilesRoot[]
  /** The hosts whose folders are wanted. */
  hosts: readonly string[]
  /**
   * Changes whenever the folders a host knows may have - each scan's result.
   * They are read again on it: the first scan lands a moment after the window
   * paints.
   */
  revision?: unknown
}

export interface FilesState {
  /** The folders each host knows, for the hosts that have answered. */
  scopes: ReadonlyMap<string, readonly ContentScope[]>
  /** The project Ctrl+P is on, or null while there is none. */
  searched: Required<FilesRoot> | null
  /** Each file panel's file, keyed by `fileKey`. */
  open: ReadonlyMap<string, OpenFile>
  /** Every file in a project as it was last listed, or null before it was. */
  listingOf: (at: FilesRoot) => FileListing | null
  /** Lists a project's files. The last list stays until this one is there. */
  loadListing: (at: FilesRoot) => void
  /** Project-relative files opened lately in a project, most recent first. */
  recentIn: (at: FilesRoot) => readonly string[]
  noteOpened: (file: ShownFile) => void
  /** VS Code's name on this machine, or null where it is not installed. */
  editor: string | null
}

/** How many recently opened files Ctrl+P offers before anything is typed. */
const RECENT_MAX = 12

const NONE: readonly string[] = []
const hostOfRoot = ({ host = LOCAL_HOST_KEY }: FilesRoot): string => host
const rootKey = (at: FilesRoot): string => fileKey(at.root, hostOfRoot(at))

export function useFiles({ front, shown, trees, hosts, revision }: FilesOptions): FilesState {
  const [scopes, setScopes] = useState<ReadonlyMap<string, readonly ContentScope[]>>(new Map())
  const [open, setOpen] = useState<ReadonlyMap<string, OpenFile>>(new Map())
  const [listings, setListings] = useState<ReadonlyMap<string, FileListing>>(new Map())
  const [recent, setRecent] = useState<ReadonlyMap<string, readonly string[]>>(new Map())
  const [editor, setEditor] = useState<string | null>(null)

  // Ctrl+P is on the project last in front. Adjusted while rendering, so nothing is drawn against the one before.
  const [followed, setFollowed] = useState(front)
  if (front !== null && (followed === null || rootKey(front) !== rootKey(followed))) setFollowed(front)
  const first = scopes.get(LOCAL_HOST_KEY)?.[0]?.path
  const searched = useMemo(() => {
    const at = followed ?? (first === undefined ? null : { root: first })
    return at === null ? null : { root: at.root, host: hostOfRoot(at) }
  }, [followed, first])

  // Once: what VS Code is called on this computer, if it is here at all.
  useEffect(() => {
    void bridgeFor(LOCAL_HOST_KEY)
      .invoke('files:editor')
      .then(({ name }) => setEditor(name))
      .catch(() => setEditor(null))
  }, [])

  const hostsKey = [...new Set(hosts)].sort().join('\u0000')
  useEffect(() => {
    let isLive = true
    for (const host of hostsKey.split('\u0000')) {
      void bridgeFor(host)
        .invoke('content:scopes')
        .then((list) => {
          if (isLive) setScopes((current) => new Map(current).set(host, list))
        })
        // What was known of it stays: a host that is away has the folders it had.
        .catch(() => undefined)
    }
    return () => {
      isLive = false
    }
  }, [hostsKey, revision])

  // -------------------------------------------------------------------------
  // File panels
  // -------------------------------------------------------------------------

  /*
   * The file panels being read, and whether each is to be read again after. One
   * read of a file is out at a time: a log of megabytes on a slow host grows
   * faster than it is read, and what lands is still drawn.
   */
  const reading = useRef(new Map<string, { again: boolean }>())

  /** A file panel's file, read on the host it was opened from. */
  const readFile = useCallback((fileHost: string, fileRoot: string, path: string) => {
    const key = fileKey(path, fileHost)
    const out = reading.current.get(key)
    if (out !== undefined) {
      out.again = true
      return
    }
    const look = (): void => {
      const now = { again: false }
      reading.current.set(key, now)
      void bridgeFor(fileHost)
        .invoke('files:read', { root: fileRoot, path })
        .then((view) => setOpen((current) => new Map(current).set(key, { view, error: null })))
        .catch((err: unknown) => {
          setOpen((current) => {
            const before = current.get(key)
            return new Map(current).set(key, { view: before?.view ?? null, error: readable(err) })
          })
        })
        .finally(() => {
          reading.current.delete(key)
          if (now.again) look()
        })
    }
    look()
  }, [])

  /*
   * Each file panel on show is read when it comes there - a panel that was off
   * screen while a session edited its file is current the moment it is looked
   * at - and again whenever the watch says it moved.
   */
  const shownKey = shown.map((file) => `${hostOfRoot(file)}\u0000${file.root}\u0000${file.path}`).join('\u0001')
  const shownRef = useRef(shown)
  useEffect(() => {
    shownRef.current = shown
  }, [shown])
  useEffect(() => {
    for (const file of shownRef.current) readFile(hostOfRoot(file), file.root, file.path)
  }, [shownKey, readFile])

  /** Each file on show with the folder its host reads it as part of, which is not the panel's where the host knows another. */
  const placed = useMemo(
    () => shown.map((file) => ({ ...file, root: open.get(fileKey(file.path, hostOfRoot(file)))?.view?.root ?? file.root })),
    [shown, open]
  )
  const placedRef = useRef(placed)
  useEffect(() => {
    placedRef.current = placed
  }, [placed])

  // -------------------------------------------------------------------------
  // Watching
  // -------------------------------------------------------------------------

  /** What each host is to watch: the project of each file and tree on show there. */
  const watchedKey = useMemo(() => {
    const byHost = new Map<string, Map<string, string>>()
    for (const at of [...placed, ...trees]) {
      const set = byHost.get(hostOfRoot(at)) ?? new Map<string, string>()
      byHost.set(hostOfRoot(at), set.set(keyOf(at.root), at.root))
    }
    return JSON.stringify(
      [...byHost.entries()]
        .map(([on, set]): [string, string[]] => [on, [...set.values()].sort()])
        .sort(([a], [b]) => a.localeCompare(b))
    )
  }, [placed, trees])

  /** The hosts told to watch something, each told to stop once it has nothing left. */
  const watchingOn = useRef(new Set<string>())
  useEffect(() => {
    const wanted = new Map(JSON.parse(watchedKey) as Array<[string, string[]]>)
    // This PC is told every time: an empty set stops its watches.
    for (const on of new Set([LOCAL_HOST_KEY, ...watchingOn.current, ...wanted.keys()])) {
      void bridgeFor(on)
        .invoke('files:watch', { roots: wanted.get(on) ?? [] })
        .catch(() => undefined)
    }
    watchingOn.current = new Set(wanted.keys())
  }, [watchedKey])

  // Nothing is watched for a window that has gone.
  useEffect(() => {
    const watching = watchingOn
    return () => {
      for (const on of new Set([LOCAL_HOST_KEY, ...watching.current])) {
        void bridgeFor(on).invoke('files:watch', { roots: [] }).catch(() => undefined)
      }
    }
  }, [])

  const heardKey = useMemo(() => [...new Set(shown.map(hostOfRoot))].sort().join('\u0000'), [shown])
  useEffect(() => {
    if (heardKey === '') return undefined
    const offs = heardKey.split('\u0000').map((on) =>
      bridgeFor(on).on('files:changed', ({ root: changed, paths }) => {
        const named = paths === null ? null : new Set(paths.map((path) => path.toLowerCase()))
        // The files on screen on this host: re-read one that changed, and
        // every one when the repository itself moved - a commit clears the marks.
        for (const file of placedRef.current) {
          if (hostOfRoot(file) !== on || keyOf(file.root) !== keyOf(changed)) continue
          const rel = relativeTo(file.root, file.path).toLowerCase()
          if (named === null || named.has(rel) || named.has('.git')) readFile(on, file.root, file.path)
        }
      })
    )
    return () => {
      for (const off of offs) off()
    }
  }, [heardKey, readFile])

  // -------------------------------------------------------------------------
  // The lists that are searched
  // -------------------------------------------------------------------------

  // A list is asked for each time something that searches it opens, and is left
  // alone while that is open: a folder a session works in changes every second.
  const loadListing = useCallback((at: FilesRoot) => {
    void bridgeFor(hostOfRoot(at))
      .invoke('files:list', { root: at.root })
      .catch((err: unknown): FileListing => ({ root: at.root, files: [], source: 'walk', truncated: false, error: readable(err) }))
      .then((listing) => setListings((current) => new Map(current).set(rootKey(at), listing)))
  }, [])
  const listingOf = useCallback((at: FilesRoot) => listings.get(rootKey(at)) ?? null, [listings])

  const recentIn = useCallback((at: FilesRoot) => recent.get(rootKey(at)) ?? NONE, [recent])
  const noteOpened = useCallback((file: ShownFile) => {
    const relPath = relativeTo(file.root, file.path)
    setRecent((current) => {
      const before = current.get(rootKey(file)) ?? []
      const next = [relPath, ...before.filter((path) => path.toLowerCase() !== relPath.toLowerCase())]
      return new Map(current).set(rootKey(file), next.slice(0, RECENT_MAX))
    })
  }, [])

  return { scopes, searched, open, listingOf, loadListing, recentIn, noteOpened, editor }
}
