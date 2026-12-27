import type { JSX, ReactNode } from 'react'
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react'
import type { ArtifactVersion } from '@floti/core/types'
import { artifactFrame, attachArtifactFrame, detachArtifactFrame, disposeArtifactFrames, useArtifactFrameState } from '../lib/artifactFrames'
import { cn } from '../lib/cn'
import { COPIED_SHOWN_MS } from '../lib/copyFeedback'
import { PAGE_BAR } from '../lib/page'
import { formatAgo, formatMoment } from '../lib/time'
import { AskForChanges } from './AskForChanges'
import { Button } from './Button'
import { DeleteArtifactDialog } from './DeleteArtifactDialog'
import { EmptyState } from './EmptyState'
import { IconButton } from './IconButton'
import { agentCliName, ArtifactIcon, BackendIcon, CaretIcon, CheckIcon, CloseIcon, HistoryIcon, MoreIcon, TrashIcon } from './icons'
import { rowFill } from './ListRow'
import { Menu } from './Menu'

/** The version in view: on its way, not to be had and why, or at its address. */
export type ArtifactPage = { phase: 'loading' } | { phase: 'failed'; problem: string } | { phase: 'ready'; url: string }

export interface ArtifactViewProps {
  title: string
  /** The version shown; null until its host has said which there are. */
  version: number | null
  /** Every version, the newest first; null until they are read. */
  versions: readonly ArtifactVersion[] | null
  page: ArtifactPage
  /** The key its frame is kept under, so its page stays when it moves (`artifactFrames.ts`). */
  frame: string
  /** It shares the width with something else, so its bar says less and its versions are a menu. */
  compact: boolean
  onVersion: (version: number) => void
  onRetry: () => void
  /** The page has loaded in its frame, or was there already when this was drawn. */
  onLoaded: (frame: HTMLIFrameElement) => void
  /** Where Ask for changes leads, as a short label. */
  asksWhom: string
  /** Sends what to change; resolves to why it was not sent, or null. `leave` closes the box, for a dialog that has to come first. */
  onAsk: (text: string, leave: () => void) => Promise<string | null>
  /** Resolves to why it was not deleted, or null. */
  onDelete: () => Promise<string | null>
  /** Anybody who has its link can open it, which its bar says. */
  isPublic?: boolean | undefined
  /** How it is shared, before Ask for changes. */
  share?: ReactNode | undefined
}

/** Where an artifact's page shows. A layout effect: its cleanup is the last moment the frame can be parked. */
function ArtifactSlot({ frame, url, title, onLoaded }: { frame: string; url: string; title: string } & Pick<ArtifactViewProps, 'onLoaded'>): JSX.Element {
  const slot = useRef<HTMLDivElement>(null)
  const attach = useEffectEvent((element: HTMLElement) => attachArtifactFrame(frame, url, title, element))
  useLayoutEffect(() => {
    const element = slot.current
    if (element === null) return
    attach(element)
    return () => detachArtifactFrame(frame, element)
  }, [frame, url])
  useEffect(() => {
    artifactFrame(frame)?.setAttribute('title', title)
  }, [frame, title])
  const state = useArtifactFrameState(frame)
  const loads = state?.url === url ? state.loads : 0
  const loaded = useEffectEvent(() => {
    const element = artifactFrame(frame)
    if (element !== null) onLoaded(element)
  })
  useEffect(() => {
    if (loads > 0) loaded()
  }, [url, loads])
  return <div ref={slot} className="absolute inset-0" />
}

/**
 * One artifact: its page, the versions it has had and what to do with it
 * (DESIGN.md 5, "Artifacts"). It knows nothing of where it is drawn.
 *
 * The page is an agent's work and is not trusted: its frame runs scripts on an
 * origin of its own and gets nothing else.
 */
export function ArtifactView(props: ArtifactViewProps): JSX.Element {
  const { title, version, versions, page, frame, compact, onVersion, onRetry, onLoaded, asksWhom, onAsk, onDelete, isPublic = false, share } = props
  const [listing, setListing] = useState(false)
  const [menuAt, setMenuAt] = useState<{ of: 'versions' | 'more'; at: DOMRect } | null>(null)
  const [asking, setAsking] = useState<DOMRect | null>(null)
  const [deleting, setDeleting] = useState(false)
  const [sent, setSent] = useState(false)
  useEffect(() => {
    if (!sent) return
    const timer = setTimeout(() => setSent(false), COPIED_SHOWN_MS)
    return () => clearTimeout(timer)
  }, [sent])
  const kept = useArtifactFrameState(frame)
  const gone = page.phase === 'ready' && kept?.url === page.url && kept.left
  const versionRef = useRef<HTMLButtonElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const askRef = useRef<HTMLButtonElement>(null)
  const shown = versions?.find((each) => each.number === version)
  const label = version === null ? 'Version' : `Version ${String(version)}`
  const toggleMenu = (of: 'versions' | 'more', at: DOMRect): void => setMenuAt((open) => (open?.of === of ? null : { of, at }))

  return (
    <div data-artifact-view className="flex h-full min-h-0 flex-col">
      <header className={cn(PAGE_BAR, '@container gap-1.5 px-4')}>
        {compact ? (
          <Button
            ref={versionRef}
            kind="quiet"
            size="sm"
            className="-ml-2.5"
            icon={<HistoryIcon width={14} height={14} />}
            disabled={versions === null}
            aria-label={label}
            aria-haspopup="menu"
            aria-expanded={menuAt?.of === 'versions'}
            onClick={(event) => toggleMenu('versions', event.currentTarget.getBoundingClientRect())}
          >
            <span className="hidden @[280px]:inline">{label}</span>
            <CaretIcon width={10} height={10} className="rotate-90" />
          </Button>
        ) : (
          shown !== undefined && (
            <span className="hidden min-w-0 items-center gap-2 text-secondary text-fg-muted @[380px]:flex">
              <BackendIcon backend={shown.backend} width={14} height={14} className="shrink-0" />
              {shown.sessionTitle !== null && <span className="-mr-1 min-w-0 truncate text-body text-fg">{shown.sessionTitle}</span>}
              <span title={formatMoment(Date.parse(shown.madeAt))} className="hidden shrink-0 @[560px]:inline">
                {shown.sessionTitle !== null && '· '}
                {agentCliName(shown.backend)} · {formatAgo(Date.parse(shown.madeAt))}
              </span>
            </span>
          )
        )}
        <span className="min-w-0 flex-1" />
        {isPublic && (
          <span data-artifact-public className="mr-1 hidden shrink-0 text-secondary text-warn @[380px]:inline">
            Public
          </span>
        )}
        {!compact && (
          <Button
            kind="quiet"
            size="sm"
            icon={<HistoryIcon width={14} height={14} />}
            aria-label={label}
            aria-pressed={listing}
            className={cn(listing && 'bg-chosen text-fg hover:bg-chosen-hover')}
            onClick={() => setListing((open) => !open)}
          >
            <span className="hidden @[280px]:inline">{label}</span>
          </Button>
        )}
        {share}
        <Button
          ref={askRef}
          kind="main"
          size="sm"
          aria-haspopup="dialog"
          aria-expanded={asking !== null}
          onClick={(event) => {
            const at = event.currentTarget.getBoundingClientRect()
            setAsking((open) => (open === null ? at : null))
          }}
        >
          {sent ? 'Sent' : 'Ask for changes'}
        </Button>
        <IconButton
          ref={moreRef}
          label="More"
          size="sm"
          open={menuAt?.of === 'more'}
          onClick={(event) => toggleMenu('more', event.currentTarget.getBoundingClientRect())}
        >
          <MoreIcon width={16} height={16} />
        </IconButton>
      </header>

      <div className="flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1">
          {page.phase === 'ready' && !gone && <ArtifactSlot frame={frame} url={page.url} title={title} onLoaded={onLoaded} />}
          {gone && (
            <EmptyState
              name="artifact-left"
              icon={<ArtifactIcon width={18} height={18} />}
              title="The page tried to open another address"
              action={{ label: 'Show page', secondary: true, onClick: () => disposeArtifactFrames((key) => key === frame) }}
            />
          )}
          {page.phase === 'loading' && (
            <EmptyState name="artifact-loading" icon={<ArtifactIcon width={18} height={18} />} title="Loading page…" />
          )}
          {page.phase === 'failed' && (
            <EmptyState
              name="artifact-failed"
              icon={<ArtifactIcon width={18} height={18} />}
              title="Could not open this version"
              action={{ label: 'Try again', secondary: true, onClick: onRetry }}
            >
              {page.problem}
            </EmptyState>
          )}
        </div>
        {listing && !compact && (
          <aside aria-label="Versions" className="flex w-[242px] shrink-0 flex-col border-l border-border">
            <header className="flex h-[42px] shrink-0 items-center pt-2.5 pr-2 pl-4">
              <h2 className="text-heading text-fg">Versions</h2>
              <IconButton label="Close versions" size="row" className="ml-auto" onClick={() => setListing(false)}>
                <CloseIcon width={14} height={14} />
              </IconButton>
            </header>
            {versions === null ? (
              <p className="px-4 pt-2 text-secondary text-fg-muted">Loading versions…</p>
            ) : (
              <ul className="m-0 flex min-h-0 list-none flex-col overflow-y-auto p-2">
                {versions.map((each) => (
                  <li key={each.number}>
                    <button
                      type="button"
                      aria-current={each.number === version}
                      onClick={() => onVersion(each.number)}
                      className={cn('flex w-full flex-col gap-1 rounded-field px-2.5 py-2.5 text-left', rowFill(each.number === version ? 'chosen' : 'rest'))}
                    >
                      <span className="flex items-center gap-1.5">
                        <span className="text-strong text-fg">Version {each.number}</span>
                        {each.number === version && <CheckIcon width={14} height={14} />}
                        <span className="ml-auto text-secondary text-fg-muted">{formatAgo(Date.parse(each.madeAt))}</span>
                      </span>
                      <span className="flex items-center gap-1.5 text-secondary text-fg-muted">
                        <BackendIcon backend={each.backend} width={13} height={13} className="shrink-0" />
                        <span className="min-w-0 truncate">
                          {[agentCliName(each.backend), each.sessionTitle].filter((part) => part !== null).join(' · ')}
                        </span>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </aside>
        )}
      </div>

      {menuAt?.of === 'versions' && versions !== null && (
        <Menu
          label="Versions"
          at={{ below: menuAt.at }}
          anchorRef={versionRef}
          entries={versions.map((each) => ({
            kind: 'item',
            id: String(each.number),
            label: `Version ${String(each.number)}`,
            hint: formatAgo(Date.parse(each.madeAt)),
            hintSans: true,
            checked: each.number === version
          }))}
          onSelect={(id) => {
            setMenuAt(null)
            onVersion(Number(id))
          }}
          onDismiss={() => setMenuAt(null)}
        />
      )}
      {menuAt?.of === 'more' && (
        <Menu
          label="More"
          at={{ below: menuAt.at }}
          anchorRef={moreRef}
          entries={[{ kind: 'item', id: 'delete', label: 'Delete artifact', icon: <TrashIcon width={14} height={14} /> }]}
          onSelect={() => {
            setMenuAt(null)
            setDeleting(true)
          }}
          onDismiss={() => setMenuAt(null)}
        />
      )}
      <AskForChanges at={asking} anchorRef={askRef} whom={asksWhom} onSend={async (text, leave) => {
          const why = await onAsk(text, leave)
          setSent(why === null)
          return why
        }}
        onDismiss={() => setAsking(null)}
      />
      {deleting && <DeleteArtifactDialog title={title} onConfirm={onDelete} onCancel={() => setDeleting(false)} />}
    </div>
  )
}
