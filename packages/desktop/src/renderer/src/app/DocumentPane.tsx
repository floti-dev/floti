import type { JSX, ReactNode } from 'react'
import { useCallback, useEffect, useState } from 'react'
import type { EditorHighlight } from '@floti/core'
import { ContentDocumentPane, cn, type LinkPlace, type PanelModes } from '@floti/ui'
import { drafts } from './drafts'
import { useDocument } from './useDocument'

/**
 * How a note or an artifact is on screen in its file panel.
 *
 * Preview renders it - the note as a page, the artifact in its sandboxed
 * frame. Source is the plain file view every other file gets, with the lines
 * that changed since the last commit marked. Edit, for a note only, is the
 * editor beside a live preview, and the one place in the Files view anything
 * is written. A file the host says is read-only - one in an agent's own
 * config, which the agent's own commands edit - has no Edit.
 */
export type DocumentMode = 'preview' | 'source' | 'edit'

/** A file that opens rendered rather than as source. */
export function documentKind(path: string): 'markdown' | 'html' | null {
  const lower = path.toLowerCase()
  if (/\.(md|markdown|mdx)$/.test(lower)) return 'markdown'
  if (/\.html?$/.test(lower)) return 'html'
  return null
}

export interface DocumentPaneProps {
  /** The host the file is on, when it is not this PC: read, saved and snapshotted there only. */
  host?: string | undefined
  /** The deepest folder the desktop knows that holds the file - what it is saved and linked as part of. */
  scopePath: string
  path: string
  kind: 'markdown' | 'html'
  mode: DocumentMode
  /** The plain file view, for Source. Built by the caller, which owns its reads. */
  source: ReactNode
  /** The words a text search opened the file on, marked in the preview. */
  highlight: string | null
  /** The heading a link opened it at. */
  goTo?: { heading: string } | null | undefined
  /** Where its unsaved draft is kept between showings (`drafts`). */
  draftKey: string
  /** Why the host will not save this file, when it will not: it then opens in no editor. */
  readOnly?: string | undefined
  onDirtyChange: (dirty: boolean) => void
  onHighlight: (path: string, source: string) => Promise<EditorHighlight>
  onOpenPath: (path: string, place: LinkPlace) => void
  /** A link to nothing was pressed: `why` says so. */
  onBrokenLink: (why: string) => void
  onOpenExternal: (url: string) => void
}

export function DocumentPane({
  host,
  scopePath,
  path,
  kind,
  mode,
  source,
  highlight,
  goTo,
  draftKey,
  readOnly,
  onDirtyChange,
  onHighlight,
  onOpenPath,
  onBrokenLink,
  onOpenExternal
}: DocumentPaneProps): JSX.Element {
  const editing = mode === 'edit' && kind === 'markdown' && readOnly === undefined
  // The draft as it stands, for whichever editor mounts next: the panel's own
  // edits are the truth from the moment it opens, and Source unmounts the
  // editor while the panel stays.
  const [kept, setKept] = useState(() => drafts.get(draftKey))
  const [startedWith] = useState(kept)
  const doc = useDocument({ ...(host === undefined ? {} : { host }), scopePath, path, kind, editing, parked: startedWith })
  const { setDraft, setDirty } = doc

  const loaded = doc.document?.content ?? null
  // Worked out against the file every time rather than remembered, so a save -
  // which changes the file to match the draft, not the draft - clears it.
  const dirty = kept !== null && (loaded === null || kept.content !== loaded.content)
  // What a draft is typed against: a parked draft's own base while the file
  // has moved under it and nobody has reloaded, the file as read otherwise.
  const base = doc.external !== null && startedWith !== null ? startedWith.baseHash : (loaded?.hash ?? null)

  const changeDraft = useCallback(
    (draft: string) => {
      setDraft(draft)
      if (loaded === null || base === null) return
      setKept((current) =>
        draft === loaded.content ? null : current?.content === draft ? current : { content: draft, baseHash: base }
      )
    },
    [setDraft, loaded, base]
  )

  // Told outside the render that changed it, once per change.
  useEffect(() => drafts.set(draftKey, dirty ? kept : null), [draftKey, dirty, kept])
  useEffect(() => {
    setDirty(dirty)
    onDirtyChange(dirty)
  }, [dirty, setDirty, onDirtyChange])

  if (mode === 'source') return <>{source}</>

  const file = doc.document?.file ?? null
  if (file === null) {
    return (
      <p className={cn('px-5 py-4 text-secondary', doc.error === null ? 'text-fg-subtle' : 'text-danger')} role="status">
        {doc.error ?? 'Reading…'}
      </p>
    )
  }

  return (
    <ContentDocumentPane
      file={file}
      document={doc.document}
      preview={doc.preview}
      previewPending={doc.previewPending}
      mode={editing ? 'edit' : 'read'}
      artifactUrl={doc.artifactUrl}
      artifactConsole={doc.artifactConsole}
      snapshots={doc.snapshots}
      snapshotsError={doc.snapshotsError}
      saving={doc.saving}
      error={doc.error}
      external={doc.external}
      highlight={highlight}
      goTo={goTo}
      initialDraft={kept?.content ?? null}
      onHighlight={onHighlight}
      onSave={doc.save}
      onReload={doc.reload}
      onRestore={doc.restore}
      onDirtyChange={noop}
      onDraftChange={changeDraft}
      onOpenPath={onOpenPath}
      onReadStart={doc.readStart}
      onBrokenLink={onBrokenLink}
      onOpenWikilink={(target, heading) => {
        void doc.resolveWikilink(target).then((resolved) => {
          if (resolved !== null) onOpenPath(resolved, { heading, line: null, isFolder: false })
          else onBrokenLink(`No note called “${target}” yet.`)
        })
      }}
      onOpenExternal={onOpenExternal}
    />
  )
}

/** Dirty is worked out here from the draft, so the pane's own report is not needed. */
const noop = (): void => undefined

/**
 * The three in the file's header. HTML has no Edit: an artifact is
 * generated, and the editor that fits it is the one that generated it. A
 * read-only note has none either, and the switch's hint says why; asked to
 * show one in Edit, it shows Preview.
 */
export function documentModes({
  kind,
  mode,
  readOnly,
  onChange
}: {
  kind: 'markdown' | 'html'
  mode: DocumentMode
  /** Why the host will not save this file, when it will not. */
  readOnly?: string | undefined
  onChange: (mode: DocumentMode) => void
}): PanelModes {
  const canEdit = kind === 'markdown' && readOnly === undefined
  return {
    label: 'Show as',
    title: readOnly,
    options: [{ id: 'preview', name: 'Preview' }, { id: 'source', name: 'Source' }, ...(canEdit ? [{ id: 'edit', name: 'Edit' }] : [])],
    chosen: mode === 'edit' && !canEdit ? 'preview' : mode,
    onChoose: (id) => onChange(id as DocumentMode)
  }
}
