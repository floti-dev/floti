import type { DragEvent, JSX, KeyboardEvent } from 'react'
import { useState } from 'react'
import type { Profile } from '@floti/core'
import { cn } from '../lib/cn'
import { hasPrimaryModifier } from '../lib/platform'
import {
  ExportIcon,
  LayersIcon,
  PencilIcon,
  PinIcon,
  PlusIcon,
  TrashIcon
} from './icons'
import { EmptyState } from './EmptyState'
import { IconButton } from './IconButton'
import { HostMark } from './StateMark'

export interface ProfileListProps {
  profiles: Profile[]
  /**
   * Discovered workspaces, only so a row can name the one its root sits inside.
   * Omitted, the pill is simply absent - the list never blocks on discovery.
   */
  workspaces?: readonly { name: string; path: string }[] | undefined
  /** Profiles with a session starting right now. */
  launchingIds?: readonly number[] | undefined
  onLaunch: (profile: Profile) => void
  onEdit: (profile: Profile) => void
  onDelete: (profile: Profile) => void
  onExport: (profile: Profile) => void
  onTogglePin: (profile: Profile) => void
  /** New pinned order, as ids. Only pinned profiles are reorderable. */
  onReorder: (ids: number[]) => void
  /** The empty state's New profile: the editor, blank. With `host`, its `onNew` is used. */
  onNew?: (() => void) | undefined
  /**
   * The host these profiles are saved on, while the Profiles view lists more
   * than one: a header names it (a remote host's in mono) and offers New
   * profile there, and the list takes only the room its rows need, so each
   * host's list follows the last. Absent, it is this PC's list alone.
   */
  host?: ProfileListHost | undefined
}

/** The host a list of profiles is saved on, as its header names it. */
export interface ProfileListHost {
  id: string
  name: string
  remote: boolean
  /** Whether the window reaches it now; its rows dim while it does not. */
  connected: boolean
  onNew: () => void
}

/**
 * Saved launch compositions, pinned ones first (SPEC 4.1).
 *
 * A row is a button that launches, because launching is what a profile is for
 * and every other action on it is a rarity by comparison. The rarities live in
 * a hover strip rather than a context menu: five of them fit, and a menu is one
 * more click on the two - edit and delete - that a person reaches for while
 * still working out what a profile should contain.
 */
export function ProfileList({
  profiles,
  workspaces = [],
  launchingIds = [],
  onLaunch,
  onEdit,
  onDelete,
  onExport,
  onTogglePin,
  onReorder,
  onNew,
  host
}: ProfileListProps): JSX.Element {
  const [dragging, setDragging] = useState<number | null>(null)
  const [dropIndex, setDropIndex] = useState<number | null>(null)

  const pinned = profiles.filter((profile) => profile.pinnedOrder !== null)
  const newProfile = host?.onNew ?? onNew

  const finishDrag = (): void => {
    setDragging(null)
    setDropIndex(null)
  }

  /** Reordering is only meaningful among the pinned, which are the ones with an
   * order to change; the rest are alphabetical and stay that way. */
  const moveTo = (id: number, toIndex: number): void => {
    const from = pinned.findIndex((profile) => profile.id === id)
    if (from < 0) return
    const next = pinned.map((profile) => profile.id)
    next.splice(from, 1)
    next.splice(Math.max(0, Math.min(toIndex, next.length)), 0, id)
    onReorder(next)
  }

  const moveWithKeyboard = (event: KeyboardEvent<HTMLElement>, index: number): void => {
    if (!hasPrimaryModifier(event) || !event.shiftKey) return
    const delta = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0
    if (delta === 0) return
    const profile = pinned[index]
    if (!profile) return
    const target = index + delta
    if (target < 0 || target >= pinned.length) return
    event.preventDefault()
    moveTo(profile.id, target)
  }

  return (
    // No header of its own: it is the sidebar's Profiles view, and the island's
    // header names it and carries New and Import.
    <section
      data-profile-host={host?.id}
      aria-label={host === undefined ? undefined : `Profiles on ${host.name}`}
      className={cn(
        'flex flex-col',
        host === undefined ? 'min-h-0 flex-1' : 'shrink-0',
        host !== undefined && !host.connected && 'opacity-50'
      )}
    >
      {host !== undefined && (
        <div
          data-profile-host-header={host.id}
          className="group/host mx-1.5 mt-1.5 flex h-7 items-center gap-2 pr-1 pl-2.5 text-label text-fg-muted"
        >
          <HostMark connected={host.connected} />
          <span className={cn('min-w-0 truncate', host.remote && 'font-mono text-meta')}>{host.name}</span>
          {!host.connected && <span className="shrink-0 font-normal text-warn">reconnecting</span>}
          <span className="flex-1" />
          <IconButton
            label={`New profile on ${host.name}`}
            size="xs"
            onClick={host.onNew}
            className="opacity-0 group-hover/host:opacity-100 focus-visible:opacity-100"
          >
            <PlusIcon width={14} height={14} />
          </IconButton>
        </div>
      )}

      {profiles.length === 0 ? (
        <EmptyState
          size="list"
          name={host === undefined ? 'profiles' : `profiles:${host.id}`}
          icon={<LayersIcon width={18} height={18} />}
          title={host === undefined || !host.remote ? 'No profiles yet' : `No profiles on ${host.name} yet`}
          action={newProfile === undefined ? undefined : { label: 'New profile', onClick: newProfile }}
        >
          Save a folder and launch settings for next time.
        </EmptyState>
      ) : (
        <ul
          className={cn(
            'px-1.5 pb-1.5',
            host === undefined && 'min-h-0 flex-1 overflow-y-auto overscroll-contain'
          )}
          aria-label={host === undefined ? 'Saved profiles' : `Saved profiles on ${host.name}`}
        >
          {profiles.map((profile, index) => {
            const isPinned = profile.pinnedOrder !== null
            const pinnedIndex = pinned.findIndex((p) => p.id === profile.id)
            const launching = launchingIds.includes(profile.id)
            return (
              <li
                key={profile.id}
                draggable={isPinned}
                onDragStart={(event: DragEvent<HTMLLIElement>) => {
                  setDragging(profile.id)
                  event.dataTransfer.effectAllowed = 'move'
                  event.dataTransfer.setData('text/plain', String(profile.id))
                }}
                onDragEnd={finishDrag}
                onDragOver={(event) => {
                  if (!isPinned || dragging === null) return
                  event.preventDefault()
                  event.dataTransfer.dropEffect = 'move'
                  const box = event.currentTarget.getBoundingClientRect()
                  setDropIndex(
                    event.clientY < box.top + box.height / 2 ? pinnedIndex : pinnedIndex + 1
                  )
                }}
                onDragLeave={() =>
                  setDropIndex((current) =>
                    current === pinnedIndex || current === pinnedIndex + 1 ? null : current
                  )
                }
                onDrop={(event) => {
                  event.preventDefault()
                  if (dragging === null) return
                  const to = dropIndex ?? pinnedIndex
                  const from = pinned.findIndex((p) => p.id === dragging)
                  moveTo(dragging, from >= 0 && from < to ? to - 1 : to)
                  finishDrag()
                }}
                className={cn(
                  'group relative',
                  dragging === profile.id && 'opacity-40',
                  // A hairline between the last pinned profile and the rest, so
                  // "pinned" is visible rather than merely true.
                  isPinned &&
                    pinnedIndex === pinned.length - 1 &&
                    index < profiles.length - 1 &&
                    'mb-1 border-b border-border pb-1'
                )}
              >
                {/* Guarded on `isPinned`, not only on the index: an unpinned row
                    has `pinnedIndex === -1`, so `pinnedIndex + 1` is 0 - a real
                    drop position - and it would draw a drop line under a row
                    that cannot be dropped on. */}
                {isPinned && dropIndex === pinnedIndex && (
                  <span aria-hidden className="absolute inset-x-1 top-0 h-[2px] rounded bg-accent" />
                )}
                {isPinned && dropIndex === pinnedIndex + 1 && (
                  <span
                    aria-hidden
                    className="absolute inset-x-1 bottom-0 h-[2px] rounded bg-accent"
                  />
                )}

                <div className="flex items-center rounded-field transition-colors hover:bg-fill-faint has-[[data-profile]:active]:bg-fill">
                  <button
                    type="button"
                    data-profile={profile.id}
                    onClick={() => onLaunch(profile)}
                    onKeyDown={(event) => moveWithKeyboard(event, pinnedIndex)}
                    disabled={launching}
                    title={`${profile.name} — ${profile.root}`}
                    className={cn(
                      'flex min-w-0 flex-1 items-center gap-3 rounded-field px-2.5 py-[calc(var(--floti-row-y)+2px)] text-left',
                      // The words end where the row's actions are drawn over it.
                      'group-focus-within:pr-[92px] group-hover:pr-[92px] disabled:cursor-default'
                    )}
                  >
                    <LayersIcon
                      width={16}
                      height={16}
                      className={cn('shrink-0', launching ? 'text-off' : 'text-fg-muted')}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-strong text-fg">{profile.name}</span>
                      <span className="block truncate text-secondary text-fg-subtle">
                        {launching ? 'Starting…' : summarise(profile)}
                      </span>
                    </span>
                    {isPinned && (
                      <PinIcon
                        width={10}
                        height={10}
                        className="shrink-0 text-fg-subtle group-focus-within:hidden group-hover:hidden"
                      />
                    )}
                    {/* The workspace the root sits in, as quiet words.
                        It answers "which workspace does this launch into" -
                        the question a row of otherwise similar names raises. */}
                    {workspaceOf(profile, workspaces) !== null && (
                      <span className="max-w-[40%] shrink-0 truncate text-meta text-fg-subtle group-focus-within:hidden group-hover:hidden">
                        {workspaceOf(profile, workspaces)}
                      </span>
                    )}
                  </button>

                  <div
                    className={cn(
                      'absolute right-1.5 flex items-center gap-0.5',
                      'opacity-0 transition group-hover:opacity-100 focus-within:opacity-100'
                    )}
                  >
                    <IconButton
                      size="xs"
                      label={isPinned ? `Unpin ${profile.name}` : `Pin ${profile.name}`}
                      onClick={() => onTogglePin(profile)}
                      className={cn(isPinned && 'text-fg')}
                    >
                      <PinIcon width={12} height={12} />
                    </IconButton>
                    <IconButton size="xs" label={`Edit ${profile.name}`} onClick={() => onEdit(profile)}>
                      <PencilIcon width={12} height={12} />
                    </IconButton>
                    <IconButton size="xs" label={`Export ${profile.name}`} onClick={() => onExport(profile)}>
                      <ExportIcon width={12} height={12} />
                    </IconButton>
                    <IconButton
                      size="xs"
                      label={`Delete ${profile.name}`}
                      onClick={() => onDelete(profile)}
                      className="hover:text-danger"
                    >
                      <TrashIcon width={12} height={12} />
                    </IconButton>
                  </div>
                </div>
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}

/**
 * What this profile composes, in the width a sidebar row has.
 *
 * Composed and access counts rather than model and effort: the two lists are
 * what a profile *is*, and they are the two the editor is opened to change.
 * A profile that composes nothing falls back to naming its root, which is then
 * the only thing about it worth reading.
 */
function summarise(profile: Profile): string {
  const parts: string[] = []
  if (profile.overlays.length > 0) parts.push(`tools from ${String(profile.overlays.length)}`)
  if (profile.access.length > 0) parts.push(`files of ${String(profile.access.length)}`)
  return parts.length > 0 ? parts.join(' · ') : profile.root
}

/**
 * The workspace a profile's root sits inside, by longest matching path. Longest
 * rather than first: a workspace nested inside another would otherwise be
 * reported as its parent.
 */
function workspaceOf(
  profile: Profile,
  workspaces: readonly { name: string; path: string }[]
): string | null {
  const root = profile.root.toLowerCase().replace(/[\\/]+$/, '')
  let best: { name: string; path: string } | null = null
  for (const workspace of workspaces) {
    const path = workspace.path.toLowerCase().replace(/[\\/]+$/, '')
    if (root !== path && !root.startsWith(`${path}\\`) && !root.startsWith(`${path}/`)) continue
    if (best === null || path.length > best.path.length) best = workspace
  }
  return best?.name ?? null
}
