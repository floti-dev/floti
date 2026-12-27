import type { JSX } from 'react'
import { useEffect, useRef, useState } from 'react'
import type { KeptArtifact } from '@floti/core/types'
import { useOwnWindow } from '../lib/ownWindow'
import { formatAgo } from '../lib/time'
import { Button } from './Button'
import { EmptyState } from './EmptyState'
import { Search } from './Field'
import { agentCliName, ArtifactIcon, BackendIcon, CaretIcon } from './icons'
import { Menu } from './Menu'

/** An artifact as the grid shows it. */
export interface GridArtifact {
  /** Tells it from every other one, whichever host keeps it. */
  key: string
  artifact: KeptArtifact
  /** The host that keeps it, where that is not this PC's. */
  host: string | null
  /** Its newest version's picture as an address the page can draw, or null while there is none here. */
  picture: string | null
  /** Anybody who has its link can open it. */
  isPublic: boolean
}

export interface ArtifactGridProps {
  /** Null until a host has answered. */
  artifacts: readonly GridArtifact[] | null
  /** The hosts whose artifacts could not be read. */
  unknownOn: readonly string[]
  /** A tile came into view, so its picture is wanted. */
  onShown: (key: string) => void
  onOpen: (key: string) => void
}

const ORDERS = [
  { id: 'newest', label: 'Newest first' },
  { id: 'oldest', label: 'Oldest first' },
  { id: 'title', label: 'By title' }
] as const
type Order = (typeof ORDERS)[number]['id']

const madeWith = ({ backend, sessionTitle }: KeptArtifact, host: string | null): string =>
  [agentCliName(backend), sessionTitle, host].filter((part) => part !== null && part !== '').join(' · ')

const COMPARE: Record<Order, (a: KeptArtifact, b: KeptArtifact) => number> = {
  newest: (a, b) => b.updatedAt.localeCompare(a.updatedAt),
  oldest: (a, b) => a.updatedAt.localeCompare(b.updatedAt),
  title: (a, b) => a.title.localeCompare(b.title)
}

/** Those holding every word of `query`, in order. */
function found(artifacts: readonly GridArtifact[], query: string, order: Order): GridArtifact[] {
  const words = query.toLowerCase().split(/\s+/).filter((word) => word !== '')
  return artifacts
    .filter(({ artifact, host }) => {
      const text = `${artifact.title}\n${artifact.summary}\n${madeWith(artifact, host)}`.toLowerCase()
      return words.every((word) => text.includes(word))
    })
    .sort((a, b) => COMPARE[order](a.artifact, b.artifact) || a.key.localeCompare(b.key))
}

/**
 * The pages agents made, on every host: a picture of each with its title, what
 * made it and when (DESIGN.md 5, "Artifacts"). It knows nothing of where it is
 * drawn.
 */
export function ArtifactGrid({ artifacts, unknownOn, onShown, onOpen }: ArtifactGridProps): JSX.Element {
  const [query, setQuery] = useState('')
  const [order, setOrder] = useState<Order>('newest')
  const [choosing, setChoosing] = useState<DOMRect | null>(null)
  const orderRef = useRef<HTMLButtonElement>(null)
  const unknown = unknownOn.length === 0 ? null : `Unknown on ${unknownOn.join(', ')}`

  if (artifacts === null) {
    return unknown === null ? (
      <EmptyState name="artifacts-loading" icon={<ArtifactIcon width={18} height={18} />} title="Loading artifacts…" />
    ) : (
      <EmptyState name="artifacts-unknown" icon={<ArtifactIcon width={18} height={18} />} title={`Artifacts are unknown on ${unknownOn.join(', ')}`} />
    )
  }
  if (artifacts.length === 0) {
    return (
      <EmptyState name="artifacts" icon={<ArtifactIcon width={18} height={18} />} title="No artifacts yet">
        {unknown ?? 'Ask an agent to make a page.'}
      </EmptyState>
    )
  }
  const shown = found(artifacts, query, order)
  return (
    <div data-artifact-grid className="@container h-full overflow-y-auto px-6 pt-4 pb-6">
      <header className="mb-6 flex flex-wrap items-center gap-x-3 gap-y-2">
        <Search
          size="sm"
          label="Find artifact"
          value={query}
          onChange={setQuery}
          clearLabel="Clear search"
          className="w-full @[620px]:w-[286px]"
        />
        <span data-artifact-count className="text-secondary text-fg-subtle tabular-nums">
          {shown.length === artifacts.length ? artifacts.length : `${String(shown.length)} of ${String(artifacts.length)}`}
        </span>
        {unknown !== null && <span className="min-w-0 truncate text-secondary text-fg-muted">{unknown}</span>}
        <span className="flex-1" />
        <Button
          ref={orderRef}
          kind="quiet"
          size="sm"
          aria-haspopup="listbox"
          aria-expanded={choosing !== null}
          onClick={(event) => {
            // Read now: the event has no `currentTarget` once the setter's updater runs.
            const at = event.currentTarget.getBoundingClientRect()
            setChoosing((open) => (open === null ? at : null))
          }}
        >
          {ORDERS.find(({ id }) => id === order)?.label}
          <CaretIcon width={10} height={10} className="rotate-90" />
        </Button>
        {choosing !== null && (
          <Menu
            label="Order"
            role="listbox"
            at={{ below: choosing }}
            anchorRef={orderRef}
            entries={ORDERS.map(({ id, label }) => ({ kind: 'item', id, label, checked: id === order }))}
            onSelect={(id) => {
              setOrder(id as Order)
              setChoosing(null)
            }}
            onDismiss={() => setChoosing(null)}
          />
        )}
      </header>
      {shown.length === 0 ? (
        <p className="text-secondary text-fg-muted">No match.</p>
      ) : (
        <ul aria-label="Artifacts" className="m-0 grid list-none grid-cols-1 gap-x-5 gap-y-7 p-0 @[460px]:grid-cols-2 @[820px]:grid-cols-3 @[1500px]:grid-cols-4">
          {shown.map((tile) => (
            <Tile key={tile.key} tile={tile} onShown={onShown} onOpen={onOpen} />
          ))}
        </ul>
      )}
    </div>
  )
}

function Tile({ tile, onShown, onOpen }: { tile: GridArtifact } & Pick<ArtifactGridProps, 'onShown' | 'onOpen'>): JSX.Element {
  const { key, artifact, host, picture, isPublic } = tile
  const view = useOwnWindow()
  const ref = useRef<HTMLLIElement>(null)
  const { version, picture: drawn } = artifact
  useEffect(() => {
    const element = ref.current
    if (element === null || !drawn) return
    if (typeof view.IntersectionObserver === 'undefined') {
      onShown(key)
      return
    }
    const observer = new view.IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return
      observer.disconnect()
      onShown(key)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [key, version, drawn, onShown, view])
  const by = madeWith(artifact, host)
  return (
    <li ref={ref} data-artifact={artifact.id} className="min-w-0">
      <button type="button" onClick={() => onOpen(key)} className="group block w-full rounded-field text-left">
        <span className="block aspect-[7/5] overflow-hidden rounded-field bg-fill-faint transition-colors group-hover:bg-fill">
          {picture === null ? (
            <span data-artifact-words className="flex h-full flex-col gap-1.5 p-4">
              <span className="text-meta text-fg-subtle">{artifact.kind === 'markdown' ? 'Document' : 'Page'}</span>
              <span className="line-clamp-2 text-heading break-words text-fg">{artifact.title}</span>
              <span className="line-clamp-4 text-secondary break-words text-fg-muted">{artifact.summary}</span>
            </span>
          ) : (
            <img src={picture} alt="" draggable={false} className="size-full object-cover object-top" />
          )}
        </span>
        <span className="mt-[11px] flex items-baseline gap-2">
          <span title={artifact.title} className="min-w-0 truncate text-strong text-fg">
            {artifact.title}
          </span>
          {isPublic && (
            <span data-artifact-public className="shrink-0 text-meta text-warn">
              Public
            </span>
          )}
          <span className="ml-auto shrink-0 text-meta text-fg-subtle">{formatAgo(Date.parse(artifact.updatedAt))}</span>
        </span>
        <span className="mt-1 flex items-center gap-1.5 text-secondary text-fg-muted">
          <BackendIcon backend={artifact.backend} width={13} height={13} className="shrink-0" />
          <span title={by} className="min-w-0 truncate">
            {by}
          </span>
        </span>
      </button>
    </li>
  )
}
