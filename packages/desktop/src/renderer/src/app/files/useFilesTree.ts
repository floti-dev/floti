import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ContentDirListing, FilesStatus } from '@floti/core'
import { bridgeFor } from '../bridge'
import { readable } from '../errors'
import { toggleFolder, useOpenFolders } from './openFolders'
import { keyOf } from './paths'

export interface FilesTreeState {
  /** One listing for each folder read, by its path in the project. `''` is the project itself. */
  dirs: ReadonlyMap<string, ContentDirListing>
  expanded: ReadonlySet<string>
  /** The open folders that are still being read. */
  loading: ReadonlySet<string>
  toggle: (relPath: string) => void
  /** How its files stand against the last commit, or null until that is read. */
  status: FilesStatus | null
}

/**
 * One project's tree while it is on show: each open folder and the git status,
 * read again when something in them changes. Which folders are open is kept
 * past it (`openFolders.ts`). It is read again when its host is back. The project is watched by `useFiles`.
 */
export function useFilesTree(root: string, host: string, isReached: boolean): FilesTreeState {
  const expanded = useOpenFolders(root, host)
  const [dirs, setDirs] = useState<ReadonlyMap<string, ContentDirListing>>(new Map())
  const [status, setStatus] = useState<FilesStatus | null>(null)
  /** The latest read of each folder, and of the status (null): an older answer that lands after it is dropped. */
  const asked = useRef(new Map<string | null, number>())
  /** Whether an answer is to the last question asked about `of`. */
  const ask = useCallback((of: string | null): (() => boolean) => {
    const ticket = (asked.current.get(of) ?? 0) + 1
    asked.current.set(of, ticket)
    return () => asked.current.get(of) === ticket
  }, [])

  const readDir = useCallback(
    (relPath: string) => {
      const isLatest = ask(relPath)
      void bridgeFor(host)
        .invoke('files:dir', { root, relPath })
        .catch(
          (err: unknown): ContentDirListing => ({
            scopePath: root,
            relPath,
            entries: [],
            ignored: 0,
            ignoreSource: 'default',
            error: readable(err),
            tookMs: 0
          })
        )
        .then((listing) => {
          if (isLatest()) setDirs((current) => new Map(current).set(relPath, listing))
        })
    },
    [ask, host, root]
  )
  const readStatus = useCallback(() => {
    const isLatest = ask(null)
    void bridgeFor(host)
      .invoke('files:status', { root })
      .catch((err: unknown): FilesStatus => ({ root, repo: null, files: null, error: readable(err) }))
      .then((next) => {
        if (isLatest()) setStatus(next)
      })
  }, [ask, host, root])

  // A folder is read each time it is opened, so it is current when it is looked at.
  const read = useRef<ReadonlySet<string>>(new Set())
  useEffect(() => {
    const open = new Set(['', ...expanded])
    for (const relPath of open) if (!read.current.has(relPath)) readDir(relPath)
    read.current = open
  }, [expanded, readDir])
  useEffect(() => readStatus(), [readStatus])

  // Whatever was read, or failed, while the host was away is behind what is there now.
  const wasReached = useRef(isReached)
  useEffect(() => {
    const isBack = isReached && !wasReached.current
    wasReached.current = isReached
    if (!isBack) return
    readStatus()
    for (const relPath of read.current) readDir(relPath)
  }, [isReached, readDir, readStatus])

  useEffect(
    () =>
      bridgeFor(host).on('files:changed', ({ root: changed, paths }) => {
        if (keyOf(changed) !== keyOf(root)) return
        readStatus()
        const touched = paths?.map((path) => path.toLowerCase()).filter((path) => path !== '.git')
        for (const relPath of read.current) {
          const folder = relPath.toLowerCase()
          const isIn = (path: string): boolean => path === folder || path.slice(0, Math.max(0, path.lastIndexOf('/'))) === folder
          if (touched === undefined || touched.some(isIn)) readDir(relPath)
        }
      }),
    [host, root, readDir, readStatus]
  )

  return {
    dirs,
    expanded,
    loading: useMemo(() => new Set([...expanded].filter((relPath) => !dirs.has(relPath))), [expanded, dirs]),
    toggle: useCallback((relPath: string) => toggleFolder(root, host, relPath), [root, host]),
    status
  }
}
