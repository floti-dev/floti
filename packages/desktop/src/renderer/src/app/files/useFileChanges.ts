import { useCallback, useMemo, useState } from 'react'
import { hostOf, type PanelRef } from '@floti/core/types'
import { fileKey } from './paths'

type FileRef = Extract<PanelRef, { kind: 'file' }>

/** A file that was opened on what a session and those below it changed in it. */
export interface ChangesOf {
  readonly session: number
  /** The file's path as that session's list has it. */
  readonly path: string
  /** Its changes are on show, and not the file itself. */
  readonly shown: boolean
}

export interface FileChanges {
  of(ref: FileRef): ChangesOf | undefined
  /** Opens the file at `path` of `host` on its changes. */
  open(host: string, path: string, changes: Omit<ChangesOf, 'shown'>): void
  /** Goes to its changes, or to the file itself. */
  show(ref: FileRef, shown: boolean): void
  /** The file was opened as a file. */
  forget(host: string, path: string): void
}

/** Which files show their changes, kept per file until it is opened from somewhere else. */
export function useFileChanges(): FileChanges {
  const [all, setAll] = useState<ReadonlyMap<string, ChangesOf>>(new Map())
  const open = useCallback<FileChanges['open']>(
    (host, path, changes) => setAll((held) => new Map(held).set(fileKey(path, host), { ...changes, shown: true })),
    []
  )
  const show = useCallback<FileChanges['show']>((ref, shown) => {
    setAll((held) => {
      const key = fileKey(ref.path, hostOf(ref))
      const changes = held.get(key)
      return changes === undefined ? held : new Map(held).set(key, { ...changes, shown })
    })
  }, [])
  const forget = useCallback<FileChanges['forget']>((host, path) => {
    setAll((held) => {
      const next = new Map(held)
      return next.delete(fileKey(path, host)) ? next : held
    })
  }, [])
  return useMemo(() => ({ of: (ref) => all.get(fileKey(ref.path, hostOf(ref))), open, show, forget }), [all, open, show, forget])
}
