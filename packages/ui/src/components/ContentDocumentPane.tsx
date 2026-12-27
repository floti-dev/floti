import type { JSX } from 'react'
import { useEffect, useRef, useState } from 'react'
import type { ConfigSnapshotMeta, ContentDocument, ContentFile, EditorHighlight, RenderedMarkdown } from '@floti/core'
import { cn } from '../lib/cn'
import { useOwnWindow } from '../lib/ownWindow'
import { PAGE_GROUND } from '../lib/pageGround'
import { FOOT_BUTTON, PANE_FOOT } from '../lib/paneFoot'
import { Button, buttonClass } from './Button'
import { CodeEditor, type EditorStatus } from './CodeEditor'
import { ConsolePanel, consoleCounts, plural } from './ConsolePanel'
import { formatAge, formatBytes, formatMoment } from '../lib/time'
// The rendered body and the frontmatter chips are shared with the config
// console, which opens the same markdown out of a `.claude` tree.
import { FileMissing } from './FileView'
import type { NoteStart } from './LinkCard'
import { FrontmatterChips, type LinkPlace, MarkdownBody } from './MarkdownBody'
import { ArtifactIcon, LinkIcon, RestoreIcon, SaveIcon, WarnIcon, WrapIcon } from './icons'

export type ContentMode = 'read' | 'edit'

/** One line an artifact wrote to its console, as the main process saw it. */
export interface ArtifactConsoleEntry {
  level: string
  message: string
  source: string
  line: number
}

export interface ContentDocumentPaneProps {
  file: ContentFile
  /** The file as loaded, with its rendered form. Null while the read is in flight. */
  document: ContentDocument | null
  /** The draft's rendered form, for the split preview. Null when not editing. */
  preview: RenderedMarkdown | null
  previewPending: boolean

  /** Read renders; edit is the editor beside a live preview, for a note only. */
  mode: ContentMode

  /** The URL a sandboxed frame may load, for an HTML artifact. */
  artifactUrl: string | null
  /**
   * What the artifact logged. Collected in the main process, not here: the
   * frame has an opaque origin, so this window cannot reach its console - only
   * the process hosting both of them can.
   */
  artifactConsole: ArtifactConsoleEntry[]

  snapshots: ConfigSnapshotMeta[]
  /** The save history could not be read, in a sentence: said where its count would be. */
  snapshotsError?: string | null | undefined
  saving: boolean
  error: string | null
  external: { hash: string; content: string; exists: boolean } | null

  /** The search term the file was opened from, highlighted in the reading view. */
  highlight: string | null
  /** The heading a link opened a note at, scrolled to once for each object. */
  goTo?: { heading: string } | null | undefined

  /**
   * The draft to start the editor on instead of the file - what this panel held
   * when it last went behind another. Read once, on the first load.
   */
  initialDraft?: string | null | undefined

  /**
   * Tokenises the draft for the editor's underlay, over IPC. Must be stable
   * across renders - it is an effect dependency one layer down.
   */
  onHighlight?: ((path: string, source: string) => Promise<EditorHighlight>) | null

  onSave: (content: string) => void
  onReload: () => void
  onRestore: (snapshot: ConfigSnapshotMeta) => void
  onDirtyChange: (dirty: boolean) => void
  onDraftChange: (draft: string) => void
  /** A link to a file or a folder. */
  onOpenPath: (path: string, place: LinkPlace) => void
  /** Reads the start of a note a link leads to, for the card over it. */
  onReadStart?: ((path: string) => Promise<NoteStart | null>) | undefined
  /** A link to nothing was pressed: `why` says so. */
  onBrokenLink?: ((why: string) => void) | undefined
  /**
   * A `[[wikilink]]` clicked *inside* a sandboxed artifact, which arrives as a
   * name rather than a path - the frame is deliberately told no paths, so the
   * host resolves it.
   */
  onOpenWikilink: (target: string, heading: string | null) => void
  /** An `https://` link in a note. */
  onOpenExternal: (url: string) => void
}

/**
 * A note or an HTML artifact, opened from the Files view: a note rendered, or
 * edited beside a live preview; an artifact in a frame that can reach nothing.
 *
 * Its file panel says the rest. The path is on the crumb above it, and the
 * crumb's Preview / Source / Edit switch is what decides between this pane and
 * the plain file view - so there is no title block here, only what belongs to
 * the document itself: its frontmatter, its unwritten links, and the save.
 */
export function ContentDocumentPane(props: ContentDocumentPaneProps): JSX.Element {
  const {
    file,
    document: loaded,
    preview,
    previewPending,
    mode,
    artifactUrl,
    artifactConsole,
    snapshots,
    snapshotsError = null,
    saving,
    error,
    external,
    highlight,
    goTo = null,
    initialDraft = null,
    onHighlight = null,
    onSave,
    onReload,
    onRestore,
    onDirtyChange,
    onDraftChange,
    onOpenPath,
    onReadStart,
    onBrokenLink,
    onOpenWikilink,
    onOpenExternal
  } = props

  // Seeded at once when the file is already here, so the first render reports
  // the draft it will keep rather than an empty one a frame before it.
  const [draft, setDraft] = useState(() => (loaded === null ? '' : (initialDraft ?? loaded.content.content)))
  const [showHistory, setShowHistory] = useState(false)
  const [status, setStatus] = useState<EditorStatus | null>(null)
  // On, because a note is prose and a paragraph is one very long line - a
  // horizontal scrollbar under one is unusable. The toggle is there for the
  // table that reads better unwrapped.
  const [wrap, setWrap] = useState(true)

  // Re-seeded whenever a different file, or a different version of it, arrives.
  // Keyed on the hash rather than the path so a reload after an external change
  // replaces the text and a re-render for any other reason does not - the same
  // rule the config editor follows, and for the same reason.
  // The delimiter is NUL because it is the one byte that cannot appear in a
  // path, so no filename can forge a basis by containing the separator.
  // Written as an escape and never as a raw byte: a literal 0x00 in the
  // source makes git classify this whole file as binary, so every diff of it
  // reports "Bin n -> m bytes" and a three-way merge refuses outright. And
  // \u0000 rather than \0, which is an octal escape the moment a digit
  // follows it.
  const basis = `${file.path}\u0000${loaded?.content.hash ?? ''}`
  const seeded = useRef<string | null>(loaded === null ? null : basis)
  useEffect(() => {
    if (loaded === null) return
    if (seeded.current === basis) return
    // A draft left behind is the first thing seeded and only that: a reload
    // after it is somebody choosing the file over the draft.
    const first = seeded.current === null
    seeded.current = basis
    setDraft(first && initialDraft !== null ? initialDraft : loaded.content.content)
    setShowHistory(false)
  }, [basis, loaded, initialDraft])

  const dirty = loaded !== null && draft !== loaded.content.content
  useEffect(() => onDirtyChange(dirty), [dirty, onDirtyChange])
  useEffect(() => onDraftChange(draft), [draft, onDraftChange])

  const isMarkdown = file.kind === 'markdown'
  const editing = mode === 'edit' && isMarkdown && loaded !== null && !loaded.content.binary
  const rendered = editing && preview !== null ? preview : (loaded?.rendered ?? null)
  const missing = loaded !== null && !loaded.content.exists && !editing
  const canSave = loaded !== null && dirty && !saving && external === null && !loaded.content.binary

  return (
    <div className="flex h-full min-h-0 flex-col">
      <Header
        // While editing, the chips follow the *draft*: changing `type:` in the
        // frontmatter and watching the header keep the old value would be the
        // preview lying about the half of the document it is responsible for.
        rendered={rendered}
        editing={editing}
        wrap={wrap}
        onWrapChange={setWrap}
      />

      {external !== null && (
        <div
          role="alert"
          data-content-external
          className="shrink-0 bg-notice-warn px-5 py-2.5"
        >
          <p className="flex items-center gap-2 text-label text-warn">
            <WarnIcon width={14} height={14} className="shrink-0" />
            {external.exists
              ? 'This file changed on disk after you opened it'
              : 'This file was removed from disk after you opened it'}
          </p>
          {dirty && (
            <p className="mt-1 text-meta text-fg-muted">
              Reloading replaces your unsaved edits with the file on disk.
            </p>
          )}
          <div className="mt-2 flex items-center gap-2">
            <Button size="sm" data-content-reload onClick={onReload}>
              Reload from disk
            </Button>
          </div>
        </div>
      )}

      {error !== null && (
        <p
          role="alert"
          data-content-error
          className="shrink-0 bg-notice-danger px-5 py-2 text-secondary text-danger"
        >
          {error}
        </p>
      )}

      {loaded?.error != null && !missing && (
        <p
          role="alert"
          data-content-render-error
          className="shrink-0 bg-notice-danger px-5 py-2 text-secondary text-danger"
        >
          This file could not be shown: {loaded.error}
        </p>
      )}

      <div className="flex min-h-0 flex-1">
        {editing && (
          <div className="flex w-1/2 min-w-0 shrink-0 flex-col border-r border-border p-3">
            <CodeEditor
              surface="content"
              path={file.path}
              value={draft}
              onChange={setDraft}
              onHighlight={onHighlight}
              wrap={wrap}
              onStatusChange={setStatus}
              ariaLabel={`Edit ${file.relPath}`}
            />
          </div>
        )}

        {missing ? (
          <div className="min-w-0 flex-1">
            <FileMissing />
          </div>
        ) : loaded?.error != null && rendered === null ? null : file.kind === 'html' ? (
          // Keyed on the URL so a different artifact gets a fresh frame and a
          // fresh "has it painted yet" - the alternative is resetting that
          // state from an effect, which is a cascading render for a value a
          // remount already gives correctly.
          <ArtifactFrame
            key={artifactUrl}
            url={artifactUrl}
            file={file}
            entries={artifactConsole}
            onOpenWikilink={onOpenWikilink}
          />
        ) : (
          <MarkdownBody
            path={file.path}
            rendered={rendered}
            stale={editing && previewPending}
            // No contents column beside a split editor. The preview already
            // has half the pane; taking another 13rem out of it leaves a
            // measure narrow enough that every second line wraps.
            compact={editing}
            highlight={editing ? null : highlight}
            goTo={editing ? null : goTo}
            onOpenPath={onOpenPath}
            onReadStart={onReadStart}
            onBrokenLink={onBrokenLink}
            onOpenExternal={onOpenExternal}
          />
        )}
      </div>

      <footer className="shrink-0 border-t border-border">
        <div className={cn(PANE_FOOT, 'gap-3 border-t-0')}>
          <span className="flex items-center gap-1.5">
            <span>{formatBytes(loaded?.content.size ?? file.size)}</span>
            {loaded?.rendered && (
              <>
                <span aria-hidden>·</span>
                <span data-content-words={loaded.rendered.words}>
                  {loaded.rendered.words.toLocaleString()} {loaded.rendered.words === 1 ? 'word' : 'words'}
                </span>
              </>
            )}
            {/* Why the editor has no colour in it. The same ceiling the
                reading view degrades at, so pressing Edit does not change the
                answer - and a grey editor with nothing said about it reads as
                a highlighter that broke. */}
            {editing && status?.tooLarge === true && (
              <>
                <span aria-hidden>·</span>
                <span data-editor-degraded>
                  plain text: too large to highlight
                </span>
              </>
            )}
          </span>

          {snapshotsError !== null && (
            <span data-content-history-error role="alert" title={snapshotsError} className="text-danger">
              Versions could not be read: {snapshotsError}
            </span>
          )}
          {snapshotsError === null && snapshots.length > 0 && (
            <button
              type="button"
              data-content-history
              aria-expanded={showHistory}
              onClick={() => setShowHistory((open) => !open)}
              className={FOOT_BUTTON}
            >
              {snapshots.length} {snapshots.length === 1 ? 'version' : 'versions'}
            </button>
          )}

          <span className="flex-1" />

          {editing && (
            <>
              <span
                data-content-dirty={dirty}
                className={dirty ? 'text-warn' : 'text-fg-subtle'}
              >
                {saving ? 'Saving…' : dirty ? 'Unsaved changes' : 'Saved'}
              </span>
              {dirty && (
                <button
                  type="button"
                  onClick={() => loaded && setDraft(loaded.content.content)}
                  className={FOOT_BUTTON}
                >
                  Revert
                </button>
              )}
              <button
                type="button"
                data-content-save
                onClick={() => onSave(draft)}
                disabled={!canSave}
                title={external !== null ? 'Choose a version above first' : undefined}
                className={cn(buttonClass('main', 'xs'), 'h-5 gap-1 px-1.5')}
              >
                <SaveIcon width={12} height={12} />
                Save
              </button>
            </>
          )}
        </div>

        {showHistory && <History snapshots={snapshots} onRestore={onRestore} />}
      </footer>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Header: the frontmatter chip row
// ---------------------------------------------------------------------------

/**
 * What the document says about itself - its frontmatter as chips, and the
 * wikilinks with no note behind them - and the wrap toggle while it is being
 * edited. Nothing at all when there is none of that: a README with no
 * frontmatter starts on its first heading.
 */
function Header({
  rendered,
  editing,
  wrap,
  onWrapChange
}: {
  rendered: RenderedMarkdown | null
  editing: boolean
  wrap: boolean
  onWrapChange: (wrap: boolean) => void
}): JSX.Element | null {
  const chips = rendered?.frontmatter.fields ?? []
  const broken = rendered?.counts.brokenWikilinks ?? 0
  const yamlError = rendered?.frontmatter.error ?? null
  if (chips.length === 0 && broken === 0 && yamlError === null && !editing) return null

  return (
    <header className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 px-3 py-1.5">
      {/* `type`, `date` and `tags` are this vault's own convention and are what
          a note is filed under; showing them as YAML would be showing the
          storage format of the one thing the reader wanted rendered. */}
      {chips.length > 0 && (
        <div className="min-w-0">
          <FrontmatterChips fields={chips} />
        </div>
      )}
      {yamlError !== null && (
        <p className="text-meta text-danger">The frontmatter block is not valid YAML: {yamlError}</p>
      )}
      <span className="flex-1" />
      {broken > 0 && (
        <span
          data-broken-links={broken}
          title="Links to files that are not there"
          className="flex shrink-0 items-center gap-1 text-meta text-warn"
        >
          <LinkIcon width={12} height={12} />
          {broken} broken {broken === 1 ? 'link' : 'links'}
        </span>
      )}
      {editing && (
        // A lone toggle rather than an On/Off pair: wrapping is one thing
        // that is either happening or not.
        <button
          type="button"
          data-content-wrap
          aria-pressed={wrap}
          onClick={() => onWrapChange(!wrap)}
          title={
            wrap
              ? 'Turn off line wrapping'
              : 'Wrap long lines'
          }
          className={FOOT_BUTTON}
        >
          <WrapIcon width={12} height={12} />
          Wrap
        </button>
      )}
    </header>
  )
}

// ---------------------------------------------------------------------------
// The artifact frame
// ---------------------------------------------------------------------------

/**
 * An HTML artifact, in a frame that can reach nothing.
 *
 * Four independent things make that true, and the frame is only as safe as the
 * weakest of them, which is why none of them is left implicit:
 *
 *   - `sandbox="allow-scripts"` and *not* `allow-same-origin`. The document
 *     gets an opaque origin, so it cannot read this window, its storage, or
 *     anything Floti has. Scripts are allowed because a generated report is
 *     usually a chart.
 *   - The source is a `floti-content://` URL bound to a token the main process
 *     minted for this file. The frame cannot name a path; it can only ask for
 *     something under the directory that token pinned.
 *   - The response carries a Content Security Policy with `default-src 'none'`
 *     and no `http:` or `https:` in any directive, so remote content is not
 *     blocked by policy at the app level - it has nowhere to be requested from.
 *   - Node is not in the renderer at all (`nodeIntegration: false`,
 *     `sandbox: true` on the window), and subframes do not get it back.
 *
 * The console is captured rather than assumed quiet: "no console errors" is an
 * acceptance criterion, and a criterion nothing observes is a wish.
 */
function ArtifactFrame({
  url,
  file,
  entries,
  onOpenWikilink
}: {
  url: string | null
  file: ContentFile
  entries: ArtifactConsoleEntry[]
  onOpenWikilink: (target: string, heading: string | null) => void
}): JSX.Element {
  const view = useOwnWindow()
  const [loaded, setLoaded] = useState(false)
  const frameRef = useRef<HTMLIFrameElement>(null)

  /**
   * A `[[wikilink]]` clicked inside the frame.
   *
   * `postMessage` is the only channel there is: the frame has an opaque origin,
   * so nothing in this window can read into it and nothing in it can reach out
   * except this. The origin on the event is the string `"null"` for exactly
   * that reason, which makes it useless as a check - so the check is on the
   * **source window** instead, and it is the whole of the trust here. What
   * comes through is a name, not a path, and the main process resolves it
   * against the vault's own index: a hostile artifact posting nonsense gets a
   * file that does not exist, and posting a real name opens a note the reader
   * could have clicked in the list beside it.
   */
  useEffect(() => {
    const onMessage = (event: MessageEvent): void => {
      if (frameRef.current === null || event.source !== frameRef.current.contentWindow) return
      const data: unknown = event.data
      if (typeof data !== 'object' || data === null) return
      const message = data as { floti?: unknown; target?: unknown; heading?: unknown }
      if (message.floti !== 'wikilink' || typeof message.target !== 'string') return
      onOpenWikilink(
        message.target,
        typeof message.heading === 'string' ? message.heading : null
      )
    }
    view.addEventListener('message', onMessage)
    return () => view.removeEventListener('message', onMessage)
  }, [onOpenWikilink, view])

  const counts = consoleCounts(entries)
  const [consoleOpen, setConsoleOpen] = useState(false)

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3">
        <ArtifactIcon width={14} height={14} className="shrink-0 text-fg-subtle" />
        <span className="text-meta text-fg-subtle">
          Preview · no network access
        </span>
        <span className="flex-1" />
        {/*
          The count that used to be a dead tooltip.
          `attachArtifactConsole` has been streaming these since artifacts
          landed and `useContent` has been keeping them; the only way to read
          any of it was a `title` attribute, which is a list you cannot scroll,
          filter or copy out of. It is the panel's toggle now, and the panel is
          the same component the browser pane uses.

          `data-artifact-console` stays exactly where it was, because a
          driver locates the count by it.
        */}
        <button
          type="button"
          data-artifact-console={counts.errors}
          onClick={() => setConsoleOpen((current) => !current)}
          aria-expanded={consoleOpen}
          title={consoleOpen ? "Hide preview log" : "Show preview log"}
          className={cn(
            FOOT_BUTTON,
            counts.errors > 0 ? 'text-danger hover:text-danger aria-expanded:text-danger' : counts.warnings > 0 && 'text-warn hover:text-warn aria-expanded:text-warn'
          )}
        >
          {counts.errors > 0 && counts.warnings > 0
            ? `${plural(counts.errors, 'console error')}, ${plural(counts.warnings, 'warning')}`
            : counts.errors > 0
              ? plural(counts.errors, 'console error')
              : counts.warnings > 0
                ? plural(counts.warnings, 'console warning')
                : 'console clean'}
        </button>
      </div>

      {url === null ? (
        <p className="p-8 text-center text-secondary text-fg-subtle">Opening&hellip;</p>
      ) : (
        <iframe
          ref={frameRef}
          data-artifact-frame
          data-artifact-path={file.path}
          src={url}
          title={file.title}
          // Scripts, and nothing else. No `allow-same-origin`, which is what
          // keeps the origin opaque; no `allow-top-navigation`, no forms, no
          // popups, no pointer lock, no downloads.
          sandbox="allow-scripts"
          referrerPolicy="no-referrer"
          onLoad={() => setLoaded(true)}
          className={cn(
            'min-h-0 w-full flex-1 border-0 transition-opacity',
            PAGE_GROUND,
            loaded ? 'opacity-100' : 'opacity-0'
          )}
        />
      )}

      {/*
        The same panel the browser pane uses, **read-only**.

        `onEvaluate` is absent and that is the design rather than an omission:
        the frame's origin is opaque and `postMessage` is deliberately the only
        channel into it (see the wikilink handler above). Floti cannot execute in
        there and should not gain the ability to, so the half of the panel that
        would need that is simply not passed.
      */}
      <ConsolePanel
        name="artifact"
        entries={entries}
        open={consoleOpen}
        onToggle={() => setConsoleOpen((current) => !current)}
        note="Read only."
      />
    </div>
  )
}

// ---------------------------------------------------------------------------

/** Every version Floti has taken of this file - the same list the config
 * console's editor shows, over the same table, because it is the same snapshot
 * mechanism. */
function History({
  snapshots,
  onRestore
}: {
  snapshots: ConfigSnapshotMeta[]
  onRestore: (snapshot: ConfigSnapshotMeta) => void
}): JSX.Element {
  return (
    <ol
      data-content-snapshots={snapshots.length}
      className="max-h-48 overflow-y-auto border-t border-border py-1 text-meta"
    >
      {snapshots.map((snapshot) => (
        <li
          key={snapshot.id}
          className="flex items-center gap-3 px-3 py-0.5"
        >
          <span
            className="w-14 shrink-0 tabular-nums text-fg-subtle"
            title={formatMoment(Date.parse(snapshot.createdAt))}
          >
            {formatAge(Date.parse(snapshot.createdAt))}
          </span>
          <span className="w-16 shrink-0 text-fg-subtle capitalize">
            {snapshot.reason}
          </span>
          <span className="w-16 shrink-0 tabular-nums text-fg-muted">
            {snapshot.reason === 'create' ? 'absent' : formatBytes(snapshot.bytes)}
          </span>
          <span className="min-w-0 flex-1 truncate font-mono text-fg-subtle">
            {snapshot.contentHash.slice(0, 12)}
          </span>
          <button
            type="button"
            data-content-restore={snapshot.id}
            onClick={() => onRestore(snapshot)}
            title="The current file is saved as a version first"
            className={FOOT_BUTTON}
          >
            <RestoreIcon width={12} height={12} />
            Restore
          </button>
        </li>
      ))}
    </ol>
  )
}
