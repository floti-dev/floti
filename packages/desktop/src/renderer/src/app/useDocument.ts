import { useCallback, useEffect, useRef, useState } from 'react'
import type { ConfigSnapshotMeta, ContentDocument, RenderedMarkdown } from '@floti/core'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import type { ArtifactConsoleEntry, NoteStart } from '@floti/ui'
import { bridgeFor } from './bridge'
import { readable } from './errors'
import { relativeTo } from './files/paths'

/**
 * One note or artifact open in a file's panel: what it says, how it renders, and
 * the save that writes it back.
 *
 * This is the content viewer's document half, moved to where the documents
 * now open. It is per panel rather than one for the window, because two notes
 * can be on screen at once in two panes, and each keeps its own preview,
 * console and conflict.
 *
 * **Reads and writes go through `content:*` with `scopePath` the deepest folder
 * the desktop knows that holds the file** - so a note under a workspace's `repos/app`
 * is saved, snapshotted and wikilinked as part of `app` rather than refused
 * as "not content" by the workspace's guard (`assertContentWritable`).
 *
 * A change on disk arrives through the window's own watch (`files:changed`)
 * rather than a watch of its own: a document nobody is editing follows it, the
 * way a file read beside a session does; one with unsaved changes is told,
 * and saving is blocked until somebody decides.
 *
 * **The text never waits for what is round it.** `content:document` answers at
 * once, with the wikilinks and code colours the host has at hand; the same
 * text's `content:render`, which may first walk the whole scope, brings the
 * rest and takes its place.
 */

export interface ParkedDraft {
  content: string
  /** The hash of the file the draft was typed against. */
  baseHash: string
}

export interface DocumentOptions {
  /**
   * The host the file is on: this PC's (`LOCAL_HOST_KEY`) when absent. Every
   * read and write of it - a save is snapshotted and written there - goes
   * through that host's bridge only.
   */
  host?: string
  scopePath: string
  path: string
  kind: 'markdown' | 'html'
  /** The editor is open, so the split preview renders the draft. */
  editing: boolean
  /** A draft this panel left when it was last on screen. */
  parked: ParkedDraft | null
}

export interface DocumentState {
  document: ContentDocument | null
  preview: RenderedMarkdown | null
  previewPending: boolean
  setDraft: (draft: string) => void
  artifactUrl: string | null
  artifactConsole: ArtifactConsoleEntry[]
  snapshots: ConfigSnapshotMeta[]
  /** The save history could not be read, in a sentence; never an empty list in its place. */
  snapshotsError: string | null
  saving: boolean
  error: string | null
  external: { hash: string; content: string; exists: boolean } | null
  save: (content: string) => void
  reload: () => void
  restore: (snapshot: ConfigSnapshotMeta) => void
  /** Where a `[[wikilink]]` from inside an artifact points, or null when nothing answers to it. */
  resolveWikilink: (target: string) => Promise<string | null>
  /** The title and the text of another note, as the host has it at once. */
  readStart: (path: string) => Promise<NoteStart | null>
  /**
   * Whether the draft differs from the file, which turns a change on disk from
   * news into a conflict. Told rather than worked out here, because the draft
   * is the editor's.
   */
  setDirty: (dirty: boolean) => void
}

/** The preview redraws a document, so it waits for a pause rather than a keystroke. */
const PREVIEW_DEBOUNCE_MS = 160
/** An artifact's console is a tail, not a log. */
const CONSOLE_MAX = 50

/** Whether a note answered at once may still gain links or colours: a language with no grammar is asked about each time. */
const mayGain = ({ links, counts }: RenderedMarkdown): boolean => links.length > 0 || counts.codeBlocks > counts.highlightedBlocks

const sameFile = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()
const inside = (root: string, path: string): boolean =>
  path.toLowerCase().startsWith(`${root.replace(/[\\/]+$/, '').toLowerCase()}\\`) ||
  path.toLowerCase().startsWith(`${root.replace(/[\\/]+$/, '').toLowerCase()}/`)

/** `floti-content://artifact/<token>/` - everything the artifact loaded is under it. */
const artifactBase = (url: string): string => url.slice(0, url.lastIndexOf('/') + 1)

export function useDocument({
  host = LOCAL_HOST_KEY,
  scopePath,
  path,
  kind,
  editing,
  parked
}: DocumentOptions): DocumentState {
  const desktop = bridgeFor(host)
  const [document, setDocument] = useState<ContentDocument | null>(null)
  const [version, setVersion] = useState(0)
  const [snapshots, setSnapshots] = useState<ConfigSnapshotMeta[]>([])
  const [snapshotsError, setSnapshotsError] = useState<string | null>(null)
  const [artifactUrl, setArtifactUrl] = useState<string | null>(null)
  const [artifactConsole, setArtifactConsole] = useState<ArtifactConsoleEntry[]>([])
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [external, setExternal] = useState<DocumentState['external']>(null)

  // Read inside listeners and promise callbacks, where the value captured when
  // they were made is the one from then.
  const live = useRef({ document, dirty: false, parked })
  useEffect(() => {
    live.current = { ...live.current, document, parked }
  }, [document, parked])
  const setDirty = useCallback((dirty: boolean) => {
    live.current = { ...live.current, dirty }
  }, [])

  // The file, and the versions of it the save history holds - on open, after a
  // save or a restore, and on Reload.
  const seq = useRef(0)
  // Every read of the file - this load and each reload on `files:changed` -
  // takes a ticket, and only the latest ask's answer is kept: the host answers
  // reads side by side, so an older one can land last.
  const documentSeq = useRef(0)
  /** Puts what read `read` answered on screen, then the rest of its render once the host has it. */
  const show = useCallback(
    (next: ContentDocument, read: number) => {
      setDocument(next)
      if (next.rendered === null || !mayGain(next.rendered)) return
      const atOnce = next.rendered.html
      void desktop
        .invoke('content:render', { scopePath, path, source: next.content.content })
        .then((rendered) => {
          if (read !== documentSeq.current || rendered.html === atOnce) return
          setDocument({ ...next, rendered })
        })
        // The text is on screen; it stays as it is.
        .catch(() => undefined)
    },
    [desktop, scopePath, path]
  )
  useEffect(() => {
    const ticket = ++seq.current
    const read = ++documentSeq.current
    void desktop
      .invoke('content:document', { scopePath, path })
      .then((next) => {
        if (read !== documentSeq.current) return
        show(next, read)
        // A draft typed against a version of the file that is no longer the one
        // on disk: kept, and the conflict said, exactly as if the file had
        // moved while the editor was open.
        const draft = live.current.parked
        if (draft !== null && next.content.hash !== draft.baseHash) {
          setExternal({ hash: next.content.hash, content: next.content.content, exists: next.content.exists })
        }
      })
      .catch((err: unknown) => {
        if (read === documentSeq.current) setError(readable(err))
      })
    void desktop
      .invoke('content:snapshots', { scopePath, path })
      .then((rows) => {
        if (ticket !== seq.current) return
        setSnapshots(rows)
        setSnapshotsError(null)
      })
      .catch((err: unknown) => {
        if (ticket === seq.current) setSnapshotsError(readable(err))
      })
  }, [desktop, scopePath, path, version, show])

  // An artifact gets a URL its sandboxed frame may load - minted per read, so a
  // changed file is a fresh frame and an old token cannot outlive its page.
  useEffect(() => {
    if (kind !== 'html') return
    let current = true
    void desktop
      .invoke('content:artifact', { scopePath, path })
      .then((minted) => {
        if (!current) return
        setArtifactConsole([])
        setArtifactUrl(minted.url)
      })
      .catch((err: unknown) => {
        if (current) setError(readable(err))
      })
    return () => {
      current = false
    }
  }, [desktop, kind, scopePath, path, version])

  // What this artifact logged, and nothing another panel's did.
  useEffect(() => {
    if (artifactUrl === null) return undefined
    const base = artifactBase(artifactUrl)
    return desktop.on('content:artifactConsole', (entry) => {
      if (!entry.source.startsWith(base) && !entry.source.endsWith('://unknown')) return
      setArtifactConsole((current) => [...current.slice(-(CONSOLE_MAX - 1)), entry])
    })
  }, [desktop, artifactUrl])

  // The file changed on disk. Followed when nothing is typed over it; a
  // conflict, held until somebody decides, when something is.
  useEffect(
    () =>
      desktop.on('files:changed', ({ root, paths }) => {
        if (!inside(root, path)) return
        if (paths !== null && !paths.some((changed) => sameFile(changed, relativeTo(root, path)))) return
        const read = ++documentSeq.current
        void desktop
          .invoke('content:document', { scopePath, path })
          .then((next) => {
            if (read !== documentSeq.current) return
            const before = live.current.document
            if (before !== null && before.content.hash === next.content.hash) return
            if (live.current.dirty) {
              setExternal({ hash: next.content.hash, content: next.content.content, exists: next.content.exists })
              return
            }
            show(next, read)
            if (kind === 'html') setVersion((n) => n + 1)
          })
          .catch(() => undefined)
      }),
    [desktop, scopePath, path, kind, show]
  )

  // -------------------------------------------------------------------------
  // The split preview
  // -------------------------------------------------------------------------
  const [draft, setDraftState] = useState('')
  const [debounced, setDebounced] = useState('')
  const setDraft = useCallback((next: string) => setDraftState(next), [])
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(draft), PREVIEW_DEBOUNCE_MS)
    return () => clearTimeout(timer)
  }, [draft])

  const [preview, setPreview] = useState<{ source: string; rendered: RenderedMarkdown } | null>(null)
  const previewSeq = useRef(0)
  useEffect(() => {
    if (!editing || kind !== 'markdown') return
    const ticket = ++previewSeq.current
    void desktop
      .invoke('content:render', { scopePath, path, source: debounced })
      .then((rendered) => {
        if (ticket === previewSeq.current) setPreview({ source: debounced, rendered })
      })
      .catch(() => undefined)
  }, [desktop, editing, kind, scopePath, path, debounced])

  // -------------------------------------------------------------------------
  // Writing
  // -------------------------------------------------------------------------
  const save = useCallback(
    (content: string) => {
      const loaded = live.current.document
      if (loaded === null) return
      setSaving(true)
      setError(null)
      void desktop
        .invoke('content:write', {
          scopePath,
          path,
          content,
          expectedHash: loaded.content.exists ? loaded.content.hash : null,
          reason: 'edit'
        })
        .then((result) => {
          if (result.ok) {
            setExternal(null)
            setVersion((n) => n + 1)
            return
          }
          if (result.conflict) {
            setExternal({ hash: result.conflict.onDiskHash, content: result.conflict.onDiskContent, exists: true })
            return
          }
          setError(result.error ?? 'The file could not be written.')
        })
        .catch((err: unknown) => setError(readable(err)))
        .finally(() => setSaving(false))
    },
    [desktop, scopePath, path]
  )

  const reload = useCallback(() => {
    setExternal(null)
    setError(null)
    setVersion((n) => n + 1)
  }, [])

  const restore = useCallback(
    (snapshot: ConfigSnapshotMeta) => {
      setSaving(true)
      void desktop
        .invoke('content:restore', { id: snapshot.id, path })
        .then((result) => {
          if (!result.ok) {
            setError(result.error ?? 'That version could not be restored.')
            return
          }
          setExternal(null)
          setVersion((n) => n + 1)
        })
        .catch((err: unknown) => setError(readable(err)))
        .finally(() => setSaving(false))
    },
    [desktop, path]
  )

  const resolveWikilink = useCallback(
    (target: string) =>
      desktop
        .invoke('content:wikilink', { scopePath, target, from: path })
        .then((answer) => answer.path)
        .catch(() => null),
    [desktop, scopePath, path]
  )

  const readStart = useCallback(
    async (note: string): Promise<NoteStart | null> => {
      const { file, rendered } = await desktop.invoke('content:document', { scopePath, path: note })
      return rendered && { title: file.title, html: rendered.html }
    },
    [desktop, scopePath]
  )

  return {
    document,
    preview: editing ? (preview?.rendered ?? null) : null,
    previewPending: editing && (preview === null || preview.source !== draft),
    setDraft,
    artifactUrl,
    artifactConsole,
    snapshots,
    snapshotsError,
    saving,
    error,
    external,
    save,
    reload,
    restore,
    resolveWikilink,
    readStart,
    setDirty
  }
}
