import type { JSX, MouseEvent, ReactNode } from 'react'
import { createContext, Fragment, useContext, useEffect, useMemo, useRef, useState } from 'react'
import type { DiscoveryResult, Workspace, HostFlotiVerdict, Project } from '@floti/core'
import { isProjectPinned, mostPressingState, type InstalledBackend } from '@floti/core/types'
import { cn } from '../lib/cn'
import { shortcutLabel } from '../lib/platform'
import type { SessionState } from '../lib/sessionstate'
import { EmptyState as EmptyWell } from './EmptyState'
import { LimitNotice } from './LimitNotice'
import { Menu, type MenuAnchor, type MenuEntry } from './Menu'
import {
  baseName,
  FAMILY_STEP_PX,
  MissingProjectRow,
  ProjectRow,
  SessionRow,
  type SessionGuide
} from './ProjectRow'
import { CaretIcon, FolderPlusIcon, PinIcon, PlusIcon, RefreshIcon, ServerIcon, TerminalIcon } from './icons'

/** One session as the tree draws it; see `SessionRow` for each field. */
export interface TreeSession {
  id: string
  label: string
  state: SessionState | null
  note: string
  hint: string
  outside: boolean
  shown: 'focused' | 'visible' | null
  /**
   * The sessions this one started, drawn under it a step in whatever folder
   * each runs in, in the order given. Absent for a session that started none.
   * A row appears either here or in the list of the folder it runs in, never both.
   */
  nested?: readonly TreeSession[] | undefined
  /**
   * The name of the session that started this one, on a child listed in a
   * folder's own list because that session has ended and no longer holds it.
   */
  parentName?: string | undefined
  /**
   * The agent a person started this session as, drawn as its agent tag after
   * the name. Absent for a child: its guide is its only mark here.
   */
  agent?: string | undefined
  /** A command the session that started it ran as a child, drawn with a terminal glyph in place of a dot. */
  command?: boolean | undefined
  /** A plain tab: a command line run as a session of its own, with a terminal glyph and no status. */
  plain?: boolean | undefined
  /** The agent CLI running it, by the host's backend id: its brand mark leads the row. */
  backend?: string | undefined
  /** A refused start of this session, drawn as one line under its children. */
  notice?: TreeNotice | undefined
  /**
   * Pressing this row opens the child's peek, because it has nowhere on screen
   * here. Only such a row says it opens a popup; a child with a place on screen
   * brings that place forward.
   */
  peeks?: boolean | undefined
}

/**
 * Why a host's link could not reach it: `reason` is a sentence naming the host
 * without its full stop ("Can’t reach build-box"); `lastLine` the last line
 * ssh, the command or floti wrote, unedited, where there is one. `retrying`
 * when Floti keeps trying by itself and Try again can help (the transport
 * failed, or floti was not found there); false where only the user can fix it
 * (a changed key, a floti too old or newer).
 */
export interface TreeHostFailure {
  reason: string
  lastLine?: string | undefined
  retrying: boolean
}

/**
 * Where the window stands with a host, as its group in the tree says it:
 *
 * - `connecting`: nothing heard from it yet, or retrying before it was ever
 *   live. `note` says why it waits, where there is more to say.
 * - `loading`: connected, and its sessions not listed yet.
 * - `updating`: this PC's host only: Floti is restarting it onto its own
 *   floti, which is newer; its sessions carry over and are listed once the
 *   new host answers.
 * - `waiting`: this PC's host only: it cannot be used (it refused this
 *   Floti, or could not be reached), which the window's one notice says;
 *   its sessions are listed by themselves once it answers.
 * - `unknown`: connected, and listing its sessions failed (`reason`): it says
 *   Unknown and offers Try again, never loading for ever.
 * - `live`: connected and listed. The only phase whose group may say it has
 *   nothing.
 * - `reconnecting`: its connection dropped after it was live. Its last rows
 *   stay, dimmed: its sessions still run there. `failure` is why its retries
 *   fail, once one has.
 * - `unreachable`: its link could not reach it, and it was never live in this
 *   run, or only the user can fix what stops it.
 */
export type TreeHostPhase =
  | { kind: 'connecting'; note?: string | undefined }
  | { kind: 'loading' }
  | { kind: 'updating' }
  | { kind: 'waiting' }
  | { kind: 'unknown'; reason: string }
  | { kind: 'live' }
  | { kind: 'reconnecting'; failure?: TreeHostFailure | undefined }
  | { kind: 'unreachable'; failure: TreeHostFailure }

const LIVE: TreeHostPhase = { kind: 'live' }
const LOADING: TreeHostPhase = { kind: 'loading' }
const UPDATING: TreeHostPhase = { kind: 'updating' }
const WAITING: TreeHostPhase = { kind: 'waiting' }

/** A start-up step of this PC's host before it answers (`SessionTreeProps.localHostStarting`). */
export type LocalStartupStep = 'preparing' | 'connecting' | 'starting'

/** What this PC's group says in each start-up step: connecting, and why it waits where there is more to say. */
const STARTING_PHASE: Record<LocalStartupStep, TreeHostPhase> = {
  preparing: { kind: 'connecting', note: 'Preparing floti.' },
  connecting: { kind: 'connecting' },
  starting: { kind: 'connecting', note: 'Starting its host.' }
}

/**
 * A host on another computer, as the tree lists it under its own header after
 * this PC's group: its own workspaces, projects and running sessions, read from
 * its own bridge. Its rows stay listed while it is not connected, dimmed, and
 * come back live by themselves once it is.
 */
export interface TreeHost {
  /** Its id in the `hosts` setting. */
  id: string
  /** What the window calls it. */
  name: string
  /** Where the window stands with it, which its header and the top of its group say. */
  phase: TreeHostPhase
  /** Its floti against this desktop's, which its header says in place of its phase's word; null or absent when there is nothing to say. */
  floti?: HostFlotiVerdict | null | undefined
  discovery: DiscoveryResult | null
  scanning: boolean
  /** Why its folders could not be read: the group says Unknown and this, never its empty state. */
  scanError?: string | undefined
  pinnedPaths: readonly string[]
  sessionsByPath: ReadonlyMap<string, readonly TreeSession[]>
  elsewhere: readonly TreeSession[]
  /** Its project whose page is in front of the focused pane. */
  selectedPath: string | null
  /** Its project a session is starting in right now. */
  launchingPath: string | null
  /** Its installed agent CLIs, as `SessionTreeProps.launchBackends` gives this PC's. */
  launchBackends?: readonly InstalledBackend[] | undefined
}

/** What each host's group asks the window for, naming the host by its id (`LOCAL_HOST_KEY` for this PC's). */
export interface TreeHostActions {
  onSelect: (host: string, project: Project) => void
  onLaunch: (host: string, project: Project) => void
  /** A project's `+` menu's pick: a session there on that agent CLI, by its backend id. */
  onLaunchOn?: ((host: string, project: Project, backend: string) => void) | undefined
  onOpenSession: (host: string, id: string) => void
  onTogglePin: (host: string, path: string) => void
  /** A host header's New session: the launcher, on that host. */
  onNewSession: (host: string) => void
  /** A host header's New workspace, and the empty state's: the dialog, creating on that host. */
  onNewWorkspace: (host: string) => void
  /** A host header's Rescan, and Unknown's Try again. */
  onRescan: (host: string) => void
  /** Try again under a host whose retries fail: its link tries at once rather than after its wait. */
  onReconnect?: ((host: string) => void) | undefined
  /** Try again under a host whose sessions could not be listed: it lists them again. */
  onRelist?: ((host: string) => void) | undefined
  /** The Add a host line at the end of the list: Settings > Hosts. */
  onAddHost: () => void
  /** A host header's older floti or floti too old: the yes-first update of its floti, in Settings > Hosts. */
  onUpdateFloti?: ((host: string) => void) | undefined
}

export interface SessionTreeProps {
  discovery: DiscoveryResult | null
  scanning: boolean
  scanError?: string | undefined
  /**
   * Whether this PC's host has listed its sessions yet. Until it has, its
   * group says its sessions are loading. Absent, they are listed.
   */
  sessionsListed?: boolean | undefined
  /** Why this PC's host could not list its sessions: its group says Unknown and this, never loading for ever. */
  sessionsListError?: string | null | undefined
  /** That Unknown's Try again: lists this PC's sessions again. */
  onRelistSessions?: (() => void) | undefined
  /**
   * Floti is restarting this PC's host onto its own, newer floti. Until its
   * sessions are listed, its group says the host is updating, not loading
   * or Unknown.
   */
  localHostUpdating?: boolean | undefined
  /**
   * This PC's host cannot be used: it refused this Floti, or could not be
   * reached. Until its sessions are listed, its group says it is waiting for
   * the host; the window's notice says why.
   */
  localHostWaiting?: boolean | undefined
  /**
   * The start-up step main's link to this PC's host is in before it answers:
   * until its sessions are listed, its group says it is connecting, and why
   * it waits while floti is prepared or its host started. Null or absent once
   * it has answered.
   */
  localHostStarting?: LocalStartupStep | null | undefined
  /** The project whose page is in front of the focused pane. */
  selectedPath: string | null
  /**
   * `pinnedProjects`, straight off the settings. Required, because it is a
   * rule about where every project row is drawn: a caller that forgot it would
   * silently print pinned projects back inside their workspace groups.
   */
  pinnedPaths: readonly string[]
  onTogglePin: (path: string) => void
  /** Lower-cased project path -> the sessions running there, Floti's and not. */
  sessionsByPath: ReadonlyMap<string, readonly TreeSession[]>
  /** Floti's sessions whose folder is no project the scan found. */
  elsewhere: readonly TreeSession[]
  onSelect: (project: Project) => void
  onLaunch: (project: Project) => void
  /**
   * This PC's installed agent CLIs, the one a start that names none runs on
   * first (`sessionBackends`). With more than one, a project's `+` has a
   * right-click menu starting any of them.
   */
  launchBackends?: readonly InstalledBackend[] | undefined
  /** That menu's pick: a session in the project on that agent CLI, by its backend id. */
  onLaunchOn?: ((project: Project, backend: string) => void) | undefined
  /** The project a session is starting in right now. */
  launchingPath: string | null
  onOpenSession: (id: string) => void
  /** This PC's empty state's New session: the launcher, as Ctrl+N opens it. */
  onNewSession: () => void
  /**
   * A row to bring into view: what is folded over it opens and the tree
   * scrolls to it. A new `seq` asks again for the same row.
   */
  reveal?: TreeReveal | null
  /**
   * The hosts on another computer, each listed under its own header after this
   * PC's group. Empty or absent, there are no host headers and no Add a host
   * line: the tree is this PC's alone, as it has always looked.
   */
  hosts?: readonly TreeHost[] | undefined
  /** What the host headers, their groups and the Add a host line do. Needed with `hosts`. */
  hostActions?: TreeHostActions | undefined
  /** This PC's name in its header, with hosts. */
  localName?: string | undefined
  /** This PC's host key, which `hostActions` names its group by. */
  localKey?: string | undefined
  /**
   * The list's right-click menu offers Add a host…, which this opens. Given
   * only while this PC is the only host;
   * once there are others, the Add a host line at the end of the list does it.
   */
  onAddHostMenu?: (() => void) | undefined
  /** What the limit notice under a parent's children does. Absent, a notice's buttons do nothing. */
  noticeActions?: TreeNoticeActions | undefined
  /** The id of the row whose child's peek is open, which keeps its open fill. */
  peekingRow?: string | null | undefined
}

/**
 * What a parent's refused start left under its children: the host's sentence
 * naming the limit and what holds it, and for the starts limit how many more
 * starts Allow adds. `key` names the notice to the window's actions.
 */
export interface TreeNotice {
  key: string
  /** The short sentence: who asked, when, and the limit that held. */
  text: string
  /** The host's full sentence, kept as the notice's hover text. */
  detail?: string | undefined
  allowMore: number | null
}

export interface TreeNoticeActions {
  onAllowMore: (key: string) => void
  onSettings: () => void
  onDismiss: (key: string) => void
}

const NO_NOTICE_ACTIONS: TreeNoticeActions = {
  onAllowMore: () => undefined,
  onSettings: () => undefined,
  onDismiss: () => undefined
}

const TreeNoticeContext = createContext<TreeNoticeActions>(NO_NOTICE_ACTIONS)

/** A session's row, by its id, or a project's, by its path (on `host`, this PC's when absent). */
export type TreeReveal =
  | { seq: number; kind: 'session'; id: string }
  | { seq: number; kind: 'project'; path: string; host?: string | undefined }

interface Group {
  key: string
  workspace: Workspace | null
  root: Project | null
  members: Project[]
}

/** A pinned path, and the project discovery found at it - or null. */
interface Pin {
  path: string
  project: Project | null
  name: string
}

/**
 * The pinned paths, resolved against the current scan.
 *
 * Flat and cross-workspace on purpose: escaping the grouping is the whole point.
 * Sorted by **name** rather than by path - a list ordered by path is a list
 * ordered by workspace, which is the arrangement the section exists to get out of.
 * A path with nothing behind it keeps its place; an unplugged drive is not a
 * decision to un-pin.
 */
function resolvePins(discovery: DiscoveryResult | null, pinned: readonly string[]): Pin[] {
  const byPath = new Map<string, Project>()
  for (const project of discovery?.projects ?? []) byPath.set(project.path.toLowerCase(), project)
  return pinned
    .map((path) => {
      const project = byPath.get(path.toLowerCase()) ?? null
      return { path, project, name: project?.name ?? baseName(path) }
    })
    .sort(
      (a, b) =>
        a.name.toLowerCase().localeCompare(b.name.toLowerCase()) ||
        a.path.toLowerCase().localeCompare(b.path.toLowerCase())
    )
}

/**
 * The workspace tree, with the pinned projects taken out of it rather than
 * marked: a pinned project printed in both places is two rows for one project.
 */
function groupProjects(discovery: DiscoveryResult | null, pinned: readonly string[]): Group[] {
  if (!discovery) return []
  const byWorkspace = new Map<string, Group>()
  const loose: Project[] = []
  for (const workspace of discovery.workspaces) {
    byWorkspace.set(workspace.path.toLowerCase(), { key: workspace.path, workspace, root: null, members: [] })
  }
  for (const project of discovery.projects) {
    if (isProjectPinned(pinned, project.path)) continue
    const group =
      project.workspacePath === null ? undefined : byWorkspace.get(project.workspacePath.toLowerCase())
    if (!group) {
      loose.push(project)
      continue
    }
    if (project.kind === 'workspace') group.root = project
    else group.members.push(project)
  }
  const groups = [...byWorkspace.values()]
  if (loose.length > 0) groups.push({ key: '__loose__', workspace: null, root: null, members: loose })
  return groups
}

function matchesText(text: string, query: string): boolean {
  return query === '' || text.toLowerCase().includes(query.toLowerCase())
}

/**
 * Which of a project's sessions' states a folded project shows: the one that
 * most wants you. Waiting first, then a reported error, then working, then a
 * failure, then the rest. A folded parent reads the same order over the
 * sessions it started (`mostPressingState` in core).
 */
function mostUrgent(sessions: readonly TreeSession[]): SessionState | null {
  return mostPressingState(sessions.map((session) => session.state))
}

/** Every row in `sessions` and under them, each parent before the sessions it started. */
function withNested(sessions: readonly TreeSession[]): TreeSession[] {
  const rows: TreeSession[] = []
  const walk = (level: readonly TreeSession[]): void => {
    for (const row of level) {
      rows.push(row)
      if (row.nested !== undefined) walk(row.nested)
    }
  }
  walk(sessions)
  return rows
}

/** The ids of the sessions above the one with id `id`, outermost first, or null when it is in none of `levels`. */
function ancestorsOf(levels: Iterable<readonly TreeSession[]>, id: string): string[] | null {
  const find = (level: readonly TreeSession[], above: string[]): string[] | null => {
    for (const row of level) {
      if (row.id === id) return above
      const found = row.nested === undefined ? null : find(row.nested, [...above, row.id])
      if (found !== null) return found
    }
    return null
  }
  for (const level of levels) {
    const found = find(level, [])
    if (found !== null) return found
  }
  return null
}

/**
 * Projects, with the sessions running in each nested under it.
 *
 * Sessions first, which is the order of the whole window now: a project with
 * something running in it opens out to show it, and one without is a single
 * line with a terminal button under the pointer. Pinned projects sit above the workspace
 * groups, as they always have, and a session whose folder is no project the
 * scan found is listed at the bottom rather than not at all - every session
 * Floti hosts has a row somewhere.
 *
 * What is folded is local and absent-means-open, for the reason the workspace
 * groups always were: a project that gains a session after this render should
 * show it, not hide it behind a key nothing has written yet.
 *
 * With hosts on other computers, each host's workspaces, projects and sessions
 * are listed under its own header, this PC first, and the list ends with an
 * Add a host line. The filter matches rows in every group.
 */
export function SessionTree({
  discovery,
  scanning,
  scanError,
  sessionsListed = true,
  sessionsListError = null,
  onRelistSessions,
  localHostUpdating = false,
  localHostWaiting = false,
  localHostStarting = null,
  selectedPath,
  pinnedPaths,
  onTogglePin,
  sessionsByPath,
  elsewhere,
  onSelect,
  onLaunch,
  launchBackends,
  onLaunchOn,
  launchingPath,
  onOpenSession,
  onNewSession,
  reveal = null,
  hosts = [],
  hostActions,
  localName = 'This PC',
  localKey = 'local',
  onAddHostMenu,
  noticeActions,
  peekingRow = null
}: SessionTreeProps): JSX.Element {
  const [query, setQuery] = useState('')
  const [listMenu, setListMenu] = useState<MenuAnchor | null>(null)
  const navRef = useRef<HTMLElement>(null)
  const grouped = hosts.length > 0 && hostActions !== undefined

  // The row in front - a session's or a project's page - is the tree's one
  // `aria-current`, so the scroll needs no second way of finding it.
  // A row not drawn yet (the scan or the session list still arriving) leaves the
  // request pending: the scroll is carried out once the row is there, once per
  // request.
  const scrolledSeq = useRef<number | null>(null)
  useEffect(() => {
    if (reveal === null || scrolledSeq.current === reveal.seq) return
    const row = navRef.current?.querySelector<HTMLElement>('[aria-current="true"]')
    if (row === null || row === undefined) return
    scrolledSeq.current = reveal.seq
    row.scrollIntoView({ block: 'nearest' })
  }, [reveal, discovery, sessionsByPath, selectedPath, pinnedPaths])

  const localPhase: TreeHostPhase = sessionsListed
    ? LIVE
    : localHostUpdating
      ? UPDATING
      : localHostWaiting
      ? WAITING
      : sessionsListError !== null
      ? { kind: 'unknown', reason: sessionsListError }
      : localHostStarting !== null
        ? STARTING_PHASE[localHostStarting]
        : LOADING
  const local = (
    <>
      <PhaseLine phase={localPhase} name={localName} id={localKey} onRelist={onRelistSessions} />
      <HostTree
        discovery={discovery}
        scanError={scanError}
        selectedPath={selectedPath}
        pinnedPaths={pinnedPaths}
        onTogglePin={onTogglePin}
        sessionsByPath={sessionsByPath}
        elsewhere={elsewhere}
        onSelect={onSelect}
        onLaunch={onLaunch}
        launchBackends={launchBackends}
        onLaunchOn={onLaunchOn}
        launchingPath={launchingPath}
        onOpenSession={onOpenSession}
        peekingRow={peekingRow}
        query={query}
        reveal={reveal !== null && (reveal.kind === 'session' || (reveal.host ?? localKey) === localKey) ? reveal : null}
        empty={
          // Until this PC's host has listed its sessions, the line above is all it says.
          localPhase.kind === 'live' ? (
            <ScanEmpty
              scanning={scanning || discovery === null}
              filtering={query !== '' && (discovery?.projects.length ?? 0) > 0}
              unknown={scanError !== undefined}
              hostName={localName}
              onNewSession={onNewSession}
              onRescan={hostActions === undefined ? undefined : () => hostActions.onRescan(localKey)}
            />
          ) : null
        }
      />
    </>
  )

  return (
    <TreeNoticeContext.Provider value={noticeActions ?? NO_NOTICE_ACTIONS}>
      <div className="shrink-0 px-2 pb-1.5">
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Filter projects and sessions"
          spellCheck={false}
          aria-label="Filter projects and sessions"
          className={cn(
            'h-7 w-full rounded-well border border-border bg-surface-sunken px-2.5 text-[12.5px]',
            'text-fg placeholder:text-fg-subtle select-text',
            'focus:border-accent focus:outline-none'
          )}
        />
      </div>

      <nav
        ref={navRef}
        aria-label="Projects and sessions"
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-1.5 pb-1.5"
        onContextMenu={(event) => {
          // A row's own menu came first and is the one shown.
          if (grouped || onAddHostMenu === undefined || event.defaultPrevented) return
          event.preventDefault()
          setListMenu({ x: event.clientX, y: event.clientY })
        }}
      >
        {!grouped ? (
          local
        ) : (
          <>
            <section data-host-group={localKey} aria-label={localName}>
              <HostHeader host={localKey} name={localName} remote={false} phase={localPhase} actions={hostActions} />
              {local}
            </section>
            {hosts.map((host) => (
              <section key={host.id} data-host-group={host.id} aria-label={host.name}>
                <HostHeader
                  host={host.id}
                  name={host.name}
                  remote
                  phase={host.phase}
                  floti={host.floti ?? null}
                  actions={hostActions}
                />
                <PhaseLine
                  phase={host.phase}
                  name={host.name}
                  id={host.id}
                  onReconnect={
                    hostActions.onReconnect === undefined ? undefined : () => hostActions.onReconnect?.(host.id)
                  }
                  onRelist={hostActions.onRelist === undefined ? undefined : () => hostActions.onRelist?.(host.id)}
                />
                <div
                  data-host-rows={hostRowsDimmed(host.phase) ? 'dimmed' : 'live'}
                  className={cn(hostRowsDimmed(host.phase) && 'opacity-50')}
                >
                  <HostTree
                    discovery={host.discovery}
                    scanError={host.discovery === null ? undefined : host.scanError}
                    selectedPath={host.selectedPath}
                    pinnedPaths={host.pinnedPaths}
                    onTogglePin={(path) => hostActions.onTogglePin(host.id, path)}
                    sessionsByPath={host.sessionsByPath}
                    elsewhere={host.elsewhere}
                    onSelect={(project) => hostActions.onSelect(host.id, project)}
                    onLaunch={(project) => hostActions.onLaunch(host.id, project)}
                    launchBackends={host.launchBackends}
                    onLaunchOn={
                      hostActions.onLaunchOn === undefined
                        ? undefined
                        : (project, backend) => hostActions.onLaunchOn?.(host.id, project, backend)
                    }
                    launchingPath={host.launchingPath}
                    onOpenSession={(id) => hostActions.onOpenSession(host.id, id)}
                    peekingRow={peekingRow}
                    query={query}
                    reveal={
                      reveal !== null && (reveal.kind === 'session' || reveal.host === host.id) ? reveal : null
                    }
                    empty={
                      query !== '' && (host.discovery?.projects.length ?? 0) > 0 ? (
                        <p className="px-2 py-3 text-center text-[12px] text-fg-subtle">No match.</p>
                      ) : (
                        <RemoteEmpty host={host} onNewWorkspace={hostActions.onNewWorkspace} onRescan={hostActions.onRescan} />
                      )
                    }
                  />
                </div>
              </section>
            ))}
            <button
              type="button"
              data-add-host
              onClick={hostActions.onAddHost}
              className="mt-1.5 flex h-line w-full items-center gap-[7px] rounded-raised px-1.5 text-left text-[12.5px] text-fg-subtle transition-colors hover:bg-hover hover:text-fg"
            >
              <PlusIcon width={13} height={13} />
              Add a host
            </button>
          </>
        )}
      </nav>
      {listMenu !== null && onAddHostMenu !== undefined && (
        <Menu
          label="Projects and sessions"
          entries={ADD_HOST_MENU}
          at={listMenu}
          onSelect={() => {
            setListMenu(null)
            onAddHostMenu()
          }}
          onDismiss={() => setListMenu(null)}
        />
      )}
    </TreeNoticeContext.Provider>
  )
}

const ADD_HOST_MENU: readonly MenuEntry[] = [
  { kind: 'item', id: 'add-host', label: 'Add a host…', icon: <ServerIcon width={13} height={13} /> }
]

/** The props `sessionTreeHostProps` decides. */
export type SessionTreeHostProps = Pick<SessionTreeProps, 'hosts' | 'onAddHostMenu'>

/**
 * Which hosts the tree lists, and whether its right-click menu adds one. With
 * this PC the only host, the list's right-click menu has Add a host…
 * (`onAddHost`); once there are others, each has its group and the list ends
 * with an Add a host line, which `hostActions.onAddHost` answers.
 */
export function sessionTreeHostProps(options: {
  hosts: readonly TreeHost[]
  onAddHost: () => void
}): SessionTreeHostProps {
  if (options.hosts.length === 0) return { onAddHostMenu: options.onAddHost }
  return { hosts: options.hosts }
}

/** Whether a host's rows are what it last said rather than what it says now: dimmed while they wait. */
function hostRowsDimmed(phase: TreeHostPhase): boolean {
  return phase.kind === 'connecting' || phase.kind === 'reconnecting' || phase.kind === 'unreachable'
}

/** Each phase's ring dot, the word its header says after the name, and that word's tone. */
const PHASE_LOOK: Record<TreeHostPhase['kind'], { dot: string; word: string | null; tone: string }> = {
  connecting: { dot: 'border-fg-subtle', word: 'connecting', tone: 'text-fg-subtle' },
  loading: { dot: 'border-success', word: 'loading', tone: 'text-fg-subtle' },
  updating: { dot: 'border-fg-subtle', word: 'updating', tone: 'text-fg-subtle' },
  waiting: { dot: 'border-fg-subtle', word: 'waiting', tone: 'text-fg-subtle' },
  unknown: { dot: 'border-success', word: 'unknown', tone: 'text-warn' },
  live: { dot: 'border-success', word: null, tone: '' },
  reconnecting: { dot: 'border-warn', word: 'reconnecting', tone: 'text-warn' },
  unreachable: { dot: 'border-danger', word: 'unreachable', tone: 'text-danger' }
}

/** What a header's phase word says on hover. */
function phaseTitle(phase: TreeHostPhase, name: string): string {
  switch (phase.kind) {
    case 'connecting':
      return phase.note === undefined ? `Connecting to ${name}` : `Connecting to ${name}: ${phase.note}`
    case 'loading':
      return `Connected to ${name}; reading its sessions`
    case 'updating':
      return `Floti is updating the host on ${name}. Its sessions carry over.`
    case 'waiting':
      return `Waiting for the host on ${name}. Its sessions will appear when it connects`
    case 'unknown':
      return `Floti could not list the sessions on ${name}. ${phase.reason}`
    case 'live':
      return ''
    case 'reconnecting':
      return `Lost the connection to ${name}. Reconnecting. Its sessions are still running.${
        phase.failure === undefined ? '' : ` ${phase.failure.reason}.`
      }`
    case 'unreachable':
      return failureSentence(phase.failure)
  }
}

/** A failure's reason as a sentence, saying that Floti keeps trying where it does. */
function failureSentence(failure: TreeHostFailure): string {
  return failure.retrying ? `${failure.reason}. Floti keeps trying.` : `${failure.reason}.`
}

/**
 * A host's header row: a ring dot in its phase's tone, its name - a remote
 * host's in mono, as the machine data it is - and its phase's word at the
 * right ("connecting", "loading", "reconnecting", "unreachable"; nothing once
 * live), or, for a floti that is not this desktop's, what it is
 * (`HostFlotiLabel`). Under the pointer it offers New session, New workspace
 * and Rescan, which its right-click menu offers too.
 */
function HostHeader({
  host,
  name,
  remote,
  phase,
  floti = null,
  actions
}: {
  host: string
  name: string
  remote: boolean
  phase: TreeHostPhase
  floti?: HostFlotiVerdict | null
  actions: TreeHostActions
}): JSX.Element {
  const look = PHASE_LOOK[phase.kind]
  const [menu, setMenu] = useState<MenuAnchor | null>(null)
  const entries: readonly MenuEntry[] = [
    { kind: 'item', id: 'new-session', label: 'New session', icon: <TerminalIcon width={13} height={13} /> },
    { kind: 'item', id: 'new-workspace', label: 'New workspace', icon: <FolderPlusIcon width={13} height={13} /> },
    { kind: 'item', id: 'rescan', label: 'Rescan', icon: <RefreshIcon width={13} height={13} /> }
  ]
  const choose = (id: string): void => {
    setMenu(null)
    if (id === 'new-session') actions.onNewSession(host)
    else if (id === 'new-workspace') actions.onNewWorkspace(host)
    else if (id === 'rescan') actions.onRescan(host)
  }
  const openMenu = (event: MouseEvent<HTMLDivElement>): void => {
    event.preventDefault()
    setMenu(
      event.clientX === 0 && event.clientY === 0
        ? { below: event.currentTarget.getBoundingClientRect() }
        : { x: event.clientX, y: event.clientY }
    )
  }
  return (
    <div
      data-host-header={host}
      data-host-state={phase.kind}
      onContextMenu={openMenu}
      className="group/host mt-1.5 flex h-6 items-center gap-1.5 rounded-raised pr-1 pl-1.5 text-[11px] font-medium text-fg-muted first:mt-0"
    >
      <span
        aria-hidden
        className={cn('size-1.5 shrink-0 rounded-full border-[1.5px]', look.dot)}
      />
      <span className={cn('min-w-0 truncate', remote && 'font-mono text-[10.5px]')}>{name}</span>
      {floti !== null ? (
        <HostFlotiLabel
          name={name}
          floti={floti}
          onUpdate={
            floti.verdict !== 'newer' && actions.onUpdateFloti !== undefined
              ? () => actions.onUpdateFloti?.(host)
              : undefined
          }
        />
      ) : (
        look.word !== null && (
          <span data-host-phase-word className={cn('shrink-0 font-normal', look.tone)} title={phaseTitle(phase, name)}>
            {look.word}
          </span>
        )
      )}
      <span className="flex-1" />
      <span className="flex shrink-0 items-center opacity-0 transition-opacity group-hover/host:opacity-100 focus-within:opacity-100">
        <HeaderAction label={`New session on ${name}`} onClick={() => actions.onNewSession(host)}>
          <PlusIcon width={12} height={12} />
        </HeaderAction>
        <HeaderAction label={`New workspace on ${name}`} onClick={() => actions.onNewWorkspace(host)}>
          <FolderPlusIcon width={12} height={12} />
        </HeaderAction>
        <HeaderAction label={`Rescan ${name}`} onClick={() => actions.onRescan(host)}>
          <RefreshIcon width={12} height={12} />
        </HeaderAction>
      </span>
      {menu !== null && (
        <Menu label={`${name} host`} entries={entries} at={menu} onSelect={choose} onDismiss={() => setMenu(null)} />
      )}
    </div>
  )
}

/**
 * What a host header says about a floti that is not this desktop's, as the
 * Sessions page says it, with both versions in its tooltip. An older floti or
 * one too old is a button that starts its update in Settings > Hosts; a newer
 * one is updated by updating the desktop on this PC.
 */
function HostFlotiLabel({
  name,
  floti,
  onUpdate
}: {
  name: string
  floti: HostFlotiVerdict
  onUpdate: (() => void) | undefined
}): JSX.Element {
  const label =
    floti.verdict === 'tooOld' ? 'Host too old' : floti.verdict === 'older' ? 'Host is older' : 'Host is newer'
  const said =
    floti.verdict === 'tooOld'
      ? `The host speaks protocol ${floti.host}; this Floti desktop speaks ${floti.client}.`
      : floti.verdict === 'older'
        ? `The host runs ${floti.host}; this app includes ${floti.client}.`
        : `The host speaks protocol ${floti.host}; this Floti desktop speaks ${floti.client}. Update the desktop app on this computer.`
  if (onUpdate === undefined) {
    return (
      <span data-host-floti={floti.verdict} className="shrink-0 font-normal text-warn" title={said}>
        {label}
      </span>
    )
  }
  return (
    <button
      type="button"
      data-host-floti={floti.verdict}
      onClick={onUpdate}
      title={`${said} Press to update the host on ${name}.`}
      aria-label={`${label}: update the host on ${name}`}
      className="shrink-0 font-normal text-warn underline-offset-2 hover:underline"
    >
      {label}
    </button>
  )
}

function HeaderAction({
  label,
  onClick,
  children
}: {
  label: string
  onClick: () => void
  children: ReactNode
}): JSX.Element {
  return (
    <button
      type="button"
      onClick={onClick}
      title={label}
      aria-label={label}
      className="grid size-5 place-items-center rounded-raised text-fg-subtle transition-colors hover:bg-hover hover:text-fg"
    >
      {children}
    </button>
  )
}

/** The outlined Try again of the Unknown pattern and of a host whose retries fail. */
function TryAgainButton({ onClick, className }: { onClick: () => void; className?: string }): JSX.Element {
  return (
    <button
      type="button"
      onClick={onClick}
      className={cn(
        'flex h-7 items-center gap-1.5 rounded-well border border-border-strong px-2.5 text-[12px] text-fg transition-colors hover:bg-hover',
        className
      )}
    >
      <RefreshIcon width={12} height={12} />
      Try again
    </button>
  )
}

/**
 * The line at the top of a host's group while it is not live, all of it in
 * the plain 12px `fg-subtle` of "Scanning…" (the link's last line in mono
 * 10.5px): a moment of waiting, not an empty state. Connecting, its sessions
 * loading, reconnecting, or that it can't be reached. Where its link's retries
 * fail it says why (a sentence naming the host, as every surface words it),
 * the line the link last wrote and, where Floti keeps trying, that it does and
 * Try again. A host whose sessions could not be listed says Unknown instead,
 * the empty-state pattern's "could not be read", with Try again listing them
 * again. Nothing once it is live.
 */
function PhaseLine({
  phase,
  name,
  id,
  onReconnect,
  onRelist
}: {
  phase: TreeHostPhase
  name: string
  id: string
  onReconnect?: (() => void) | undefined
  onRelist?: (() => void) | undefined
}): JSX.Element | null {
  const line = 'px-2 py-3 text-center text-[12px] text-fg-subtle'
  switch (phase.kind) {
    case 'live':
      return null
    case 'connecting':
      return (
        <p data-host-phase="connecting" className={line}>
          Connecting to {name}&hellip;
          {phase.note !== undefined && <span className="block">{phase.note}</span>}
        </p>
      )
    case 'loading':
      return (
        <p data-host-phase="loading" className={line}>
          Loading sessions&hellip;
        </p>
      )
    case 'updating':
      return (
        <p data-host-phase="updating" className={line}>
          Updating the host on {name}&hellip;
          <span className="block">Its sessions carry over.</span>
        </p>
      )
    case 'waiting':
      return (
        <p data-host-phase="waiting" className={line}>
          Waiting for the host on {name}&hellip;
          <span className="block">Its sessions will appear when the host connects.</span>
        </p>
      )
    case 'unknown':
      return (
        <div data-host-phase="unknown">
          <EmptyWell
            name={`host-unlisted:${id}`}
            size="list"
            icon={<ServerIcon width={18} height={18} />}
            title="Unknown"
            actions={onRelist === undefined ? undefined : <TryAgainButton onClick={onRelist} />}
          >
            {`Floti could not list the sessions on ${name}. ${phase.reason}`}
          </EmptyWell>
        </div>
      )
    case 'reconnecting':
      return (
        <div data-host-phase="reconnecting" className={cn(line, 'flex flex-col items-center gap-1')}>
          <p>Reconnecting to {name}&hellip;</p>
          {phase.failure !== undefined && (
            <FailureDetail failure={phase.failure} sentence={`${phase.failure.reason}.`} onReconnect={onReconnect} />
          )}
        </div>
      )
    case 'unreachable':
      return (
        <div data-host-phase="unreachable" className={cn(line, 'flex flex-col items-center gap-1')}>
          <FailureDetail failure={phase.failure} sentence={failureSentence(phase.failure)} onReconnect={onReconnect} />
        </div>
      )
  }
}

/** Why a host's link fails, the line it last wrote, and Try again where Floti keeps trying. */
function FailureDetail({
  failure,
  sentence,
  onReconnect
}: {
  failure: TreeHostFailure
  sentence: string
  onReconnect: (() => void) | undefined
}): JSX.Element {
  return (
    <>
      <p data-host-reason>{sentence}</p>
      {failure.lastLine !== undefined && failure.lastLine !== '' && (
        <p data-host-last-line className="font-mono text-[10.5px] break-all select-text">
          {failure.lastLine}
        </p>
      )}
      {failure.retrying && onReconnect !== undefined && <TryAgainButton onClick={onReconnect} className="mt-1" />}
    </>
  )
}

/**
 * Under a host on another computer whose scan found nothing: the empty-state
 * pattern, offering New workspace there, and only once it is live - it has
 * listed its sessions. Before then the phase line above says what it waits
 * for, and this draws nothing. While its folders cannot be read it says
 * Unknown and why instead, never that it has none.
 */
function RemoteEmpty({
  host,
  onNewWorkspace,
  onRescan
}: {
  host: TreeHost
  onNewWorkspace: (host: string) => void
  onRescan: (host: string) => void
}): JSX.Element | null {
  if (host.phase.kind !== 'live') return null
  if (host.scanError !== undefined) {
    return (
      <EmptyWell
        name={`host-unknown:${host.id}`}
        size="list"
        icon={<ServerIcon width={18} height={18} />}
        title="Unknown"
        actions={<TryAgainButton onClick={() => onRescan(host.id)} />}
      >
        {`Floti could not read the folders on ${host.name}. ${host.scanError}`}
      </EmptyWell>
    )
  }
  if (host.discovery === null) {
    return <p className="px-2 py-3 text-center text-[12px] text-fg-subtle">Scanning&hellip;</p>
  }
  return (
    <EmptyWell
      name={`host-empty:${host.id}`}
      size="list"
      icon={<ServerIcon width={18} height={18} />}
      title={`No workspaces on ${host.name} yet`}
      action={{ label: 'New workspace', onClick: () => onNewWorkspace(host.id) }}
    >
      {`Its sessions run on ${host.name}.`}
    </EmptyWell>
  )
}

/** One host's pinned projects, workspace groups and Elsewhere, under the shared filter. */
function HostTree({
  discovery,
  scanError,
  selectedPath,
  pinnedPaths,
  onTogglePin,
  sessionsByPath,
  elsewhere,
  onSelect,
  onLaunch,
  launchBackends,
  onLaunchOn,
  launchingPath,
  onOpenSession,
  peekingRow,
  query,
  reveal,
  empty
}: {
  discovery: DiscoveryResult | null
  scanError: string | undefined
  selectedPath: string | null
  pinnedPaths: readonly string[]
  onTogglePin: (path: string) => void
  sessionsByPath: ReadonlyMap<string, readonly TreeSession[]>
  elsewhere: readonly TreeSession[]
  onSelect: (project: Project) => void
  onLaunch: (project: Project) => void
  launchBackends: readonly InstalledBackend[] | undefined
  onLaunchOn: ((project: Project, backend: string) => void) | undefined
  launchingPath: string | null
  onOpenSession: (id: string) => void
  peekingRow: string | null
  query: string
  reveal: TreeReveal | null
  /** What it says when it has nothing to list; null while the line above its group says what it waits for. */
  empty: JSX.Element | null
}): JSX.Element {
  const [foldedGroups, setFoldedGroups] = useState<ReadonlySet<string>>(new Set())
  const [foldedProjects, setFoldedProjects] = useState<ReadonlySet<string>>(new Set())
  // A parent folds the sessions it started the way a project folds its own, and
  // for the same reason is absent-means-open: a child that starts after this
  // render should show, not hide behind a key nothing has written yet.
  const [foldedFamilies, setFoldedFamilies] = useState<ReadonlySet<string>>(new Set())
  const noticeActions = useContext(TreeNoticeContext)
  const [pinsFolded, setPinsFolded] = useState(false)
  const groups = useMemo(() => groupProjects(discovery, pinnedPaths), [discovery, pinnedPaths])
  const pins = useMemo(() => resolvePins(discovery, pinnedPaths), [discovery, pinnedPaths])

  const sessionsOf = (path: string): readonly TreeSession[] =>
    sessionsByPath.get(path.toLowerCase()) ?? []

  /*
   * A row asked for is unfolded while rendering, on the change of the request,
   * rather than in an effect - the same render then draws it, and the tree's
   * effect finds it to scroll to. The filter is left alone: what somebody typed
   * there is theirs, and a row it hides stays hidden.
   */
  const [revealedSeq, setRevealedSeq] = useState<number | null>(null)
  if (reveal !== null && reveal.seq !== revealedSeq) {
    const key =
      reveal.kind === 'project'
        ? reveal.path.toLowerCase()
        : ([...sessionsByPath].find(([, rows]) => withNested(rows).some((row) => row.id === reveal.id))?.[0] ??
          null)
    const group =
      key === null
        ? undefined
        : groups.find(
            (each) =>
              each.root?.path.toLowerCase() === key ||
              each.members.some((member) => member.path.toLowerCase() === key)
          )
    const pinned = key !== null && pins.some((pin) => pin.path.toLowerCase() === key)
    // A row not listed yet (a window just opened, its scan still running) keeps
    // the request pending: it is carried out on the render that lists it, and a
    // newer request replaces it.
    if (key !== null && (group !== undefined || pinned)) {
      setRevealedSeq(reveal.seq)
      const unfold = (current: ReadonlySet<string>, item: string): ReadonlySet<string> => {
        if (!current.has(item)) return current
        const next = new Set(current)
        next.delete(item)
        return next
      }
      if (reveal.kind === 'session') {
        // A session folded away under the one that started it opens that one too.
        const above = ancestorsOf([...sessionsByPath.values(), elsewhere], reveal.id) ?? []
        if (above.some((parent) => foldedFamilies.has(parent))) {
          setFoldedFamilies((current) => above.reduce(unfold, current))
        }
      }
      setFoldedProjects((current) => unfold(current, key))
      if (group !== undefined) setFoldedGroups((current) => unfold(current, group.key))
      if (pinned) setPinsFolded(false)
    }
  }

  // A project matches on its name, its path, or the name of anything running
  // in it - "where is the session called accruals" is a question this filter
  // has to answer, and the project it is in is the answer.
  const matches = (project: Project): boolean =>
    matchesText(project.name, query) ||
    matchesText(project.path, query) ||
    withNested(sessionsOf(project.path)).some((session) => matchesText(session.label, query))

  const filtered = groups
    .map((group) => ({
      ...group,
      // A workspace root that does not match itself is kept as long as one of
      // its repos does, so filtering never orphans a visible child.
      root: group.root && matches(group.root) ? group.root : null,
      members: group.members.filter(matches)
    }))
    .filter((group) => group.root !== null || group.members.length > 0)

  // Before the folders are read, a pin cannot be said gone: could not look is not nothing there.
  const shownPins = discovery === null ? [] : pins.filter(
    (pin) =>
      matchesText(pin.name, query) ||
      matchesText(pin.path, query) ||
      (pin.project !== null && matches(pin.project))
  )
  const shownElsewhere = elsewhere.filter((session) =>
    withNested([session]).some((row) => matchesText(row.label, query))
  )

  const toggle = (
    setter: (update: (current: ReadonlySet<string>) => ReadonlySet<string>) => void,
    key: string
  ): void =>
    setter((current) => {
      const next = new Set(current)
      if (!next.delete(key)) next.add(key)
      return next
    })

  // A filter that hides its own matches looks broken, so searching opens
  // everything it matched.
  const groupOpen = (key: string): boolean => query !== '' || !foldedGroups.has(key)
  const projectOpen = (path: string): boolean =>
    query !== '' || !foldedProjects.has(path.toLowerCase())
  const familyOpen = (id: string): boolean => query !== '' || !foldedFamilies.has(id)
  const pinsOpen = query !== '' || !pinsFolded

  /**
   * A session's row and, while it is open, the sessions it started under it,
   * each a step in (`FAMILY_STEP_PX`) whatever folder it runs in and joined to
   * its parent by a hairline guide. `guide` is the row's own, absent at the top.
   */
  const renderSession = (session: TreeSession, indent: number, guide?: SessionGuide): JSX.Element => {
    const started = session.nested ?? []
    const expanded = started.length === 0 ? null : familyOpen(session.id)
    // The rules of the ancestors further out run on through this row's
    // children while the ancestors have more children below this branch.
    const through = guide === undefined ? [] : [...guide.through, !guide.last]
    // A limit notice stands under the last child, so that child's rule runs on
    // down to it instead of ending at its elbow.
    const noticeBelow = session.notice !== undefined && expanded !== false
    return (
      <Fragment key={session.id}>
        <SessionRow
          id={session.id}
          label={session.label}
          state={session.state}
          note={session.note}
          hint={session.hint}
          outside={session.outside}
          shown={session.shown}
          parentName={session.parentName}
          agent={session.agent}
          indent={indent}
          onOpen={onOpenSession}
          guide={guide}
          expanded={expanded}
          onToggle={() => toggle(setFoldedFamilies, session.id)}
          summary={mostUrgent(withNested(started))}
          command={session.command}
          plain={session.plain}
          backend={session.backend}
          peeks={session.peeks === true}
          peeking={session.id === peekingRow}
          needs={started.filter((child) => child.state === 'waiting').length}
        />
        {expanded === true &&
          started.map((child, at) =>
            renderSession(child, indent + FAMILY_STEP_PX, {
              last: at === started.length - 1 && !noticeBelow,
              through
            })
          )}
        {session.notice !== undefined && noticeBelow && (
          <LimitNotice
            text={session.notice.text}
            detail={session.notice.detail}
            allowMore={session.notice.allowMore}
            indent={indent + FAMILY_STEP_PX}
            onAllowMore={() => noticeActions.onAllowMore(session.notice!.key)}
            onSettings={noticeActions.onSettings}
            onDismiss={() => noticeActions.onDismiss(session.notice!.key)}
          />
        )}
      </Fragment>
    )
  }

  const renderProject = (project: Project, indent: number, pinned: boolean): JSX.Element => {
    const sessions = sessionsOf(project.path)
    const expanded = sessions.length === 0 ? null : projectOpen(project.path)
    return (
      <div key={project.path}>
        <ProjectRow
          project={project}
          selected={project.path === selectedPath}
          onSelect={onSelect}
          indent={indent}
          expanded={expanded}
          onToggle={() => toggle(setFoldedProjects, project.path.toLowerCase())}
          summary={mostUrgent(withNested(sessions))}
          pinned={pinned}
          onTogglePin={(p) => onTogglePin(p.path)}
          onLaunch={onLaunch}
          launchBackends={launchBackends}
          onLaunchOn={onLaunchOn}
          launching={launchingPath === project.path}
        />
        {expanded === true && sessions.map((session) => renderSession(session, indent + 32))}
      </div>
    )
  }

  return (
    <>
      {scanError !== undefined && (
        <p className="mx-0.5 mb-2 rounded-raised border border-danger/30 bg-danger/10 px-2 py-1.5 text-[11px] text-danger">
          {scanError}
        </p>
      )}

      {shownPins.length > 0 && (
        <section data-pinned-section aria-label="Pinned" className="mb-1">
          <Caption
            icon={<PinIcon width={9} height={9} />}
            label="Pinned"
            count={shownPins.length}
            fold={{
              open: pinsOpen,
              onToggle: () => setPinsFolded((folded) => !folded),
              name: `Pinned, ${String(shownPins.length)} project${shownPins.length === 1 ? '' : 's'}`
            }}
          />
          {pinsOpen &&
            shownPins.map((pin) =>
              pin.project === null ? (
                <MissingProjectRow
                  key={pin.path}
                  path={pin.path}
                  indent={22}
                  onTogglePin={onTogglePin}
                />
              ) : (
                renderProject(pin.project, 22, true)
              )
            )}
        </section>
      )}

      {filtered.length === 0 && shownPins.length === 0 && shownElsewhere.length === 0
        ? empty
        : filtered.map((group, index) => {
            const projects = group.root ? [group.root, ...group.members] : group.members
            const running = projects.reduce((n, p) => n + withNested(sessionsOf(p.path)).length, 0)
            const open = groupOpen(group.key)
            const name = group.workspace?.name ?? 'Folders'
            return (
              <section key={group.key} className="mb-1">
                {(index > 0 || shownPins.length > 0) && (
                  <div aria-hidden className="island-rule mx-2 my-2 opacity-60" />
                )}
                <button
                  type="button"
                  onClick={() => toggle(setFoldedGroups, group.key)}
                  aria-expanded={open}
                  aria-label={`${name}, ${String(projects.length)} project${projects.length === 1 ? '' : 's'}`}
                  className="flex h-line w-full items-center gap-1.5 rounded-raised pr-2 pl-1 text-left transition-colors hover:bg-hover"
                >
                  <span className="grid size-4 shrink-0 place-items-center text-fg-subtle">
                    <CaretIcon
                      width={10}
                      height={10}
                      className={cn('transition-transform', open && 'rotate-90')}
                    />
                  </span>
                  <span className="min-w-0 truncate text-[10.5px] font-semibold tracking-[.07em] text-fg uppercase">
                    {name}
                  </span>
                  <span className="text-[11px] tabular-nums text-fg-subtle">{projects.length}</span>
                  {/* What the workspace was built from, which the manifest records
                      as provenance - on the workspace's own line, the one place in
                      the tree that is about the workspace rather than a project. */}
                  {group.workspace?.template ? (
                    <span
                      data-project-meta={group.workspace.template}
                      className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-fg-subtle"
                    >
                      {group.workspace.template}
                    </span>
                  ) : (
                    <span className="flex-1" />
                  )}
                  {running > 0 && (
                    <span
                      title={`${String(running)} session${running === 1 ? '' : 's'} running here`}
                      className="flex shrink-0 items-center gap-1 text-[10.5px] tabular-nums text-accent-text"
                    >
                      <TerminalIcon width={10} height={10} />
                      {running}
                    </span>
                  )}
                </button>
                {open && projects.map((project) => renderProject(project, 22, false))}
              </section>
            )
          })}

      {shownElsewhere.length > 0 && (
        <section data-elsewhere-section className="mb-1">
          {(filtered.length > 0 || shownPins.length > 0) && (
            <div aria-hidden className="island-rule mx-2 my-2 opacity-60" />
          )}
          <Caption label="Elsewhere" count={withNested(shownElsewhere).length} />
          {shownElsewhere.map((session) => renderSession(session, 22))}
        </section>
      )}
    </>
  )
}

/**
 * A section label that is not a group: `fg-subtle` where a workspace header sits
 * at `fg`, at the caption's smaller size. A section that looked like a workspace
 * would read as a pinnable workspace, and workspaces are not pinnable.
 *
 * Given `fold`, it folds its section away as a workspace header does - the same
 * caret in the same column, so every caret in the tree's top level lines up -
 * and stays a caption in every other respect.
 */
function Caption({
  icon,
  label,
  count,
  fold
}: {
  icon?: JSX.Element | undefined
  label: string
  count: number
  fold?: { open: boolean; onToggle: () => void; name: string } | undefined
}): JSX.Element {
  const content = (
    <>
      {icon !== undefined && <span className="shrink-0">{icon}</span>}
      <span className="text-[10px] leading-[13px] font-semibold tracking-[.07em] uppercase">
        {label}
      </span>
      <span className="text-[10px] leading-[13px] tabular-nums">{count}</span>
    </>
  )
  if (fold === undefined) {
    return <div className="flex items-center gap-1.5 px-2 pt-2 pb-1 text-fg-subtle">{content}</div>
  }
  return (
    <button
      type="button"
      onClick={fold.onToggle}
      aria-expanded={fold.open}
      aria-label={fold.name}
      className="flex h-line w-full items-center gap-1.5 rounded-raised pr-2 pl-1 text-left text-fg-subtle transition-colors hover:bg-hover hover:text-fg-muted"
    >
      <span className="grid size-4 shrink-0 place-items-center">
        <CaretIcon width={10} height={10} className={cn('transition-transform', fold.open && 'rotate-90')} />
      </span>
      {content}
    </button>
  )
}

/**
 * This PC's tree with nothing in it: still scanning, nothing matched, its
 * folders could not be read (Unknown, never its empty state), or nothing has
 * started yet - the empty-state pattern, offering New session.
 */
function ScanEmpty({
  scanning,
  filtering,
  unknown,
  hostName,
  onNewSession,
  onRescan
}: {
  scanning: boolean
  filtering: boolean
  /** The scan failed: the line above the tree says why. */
  unknown: boolean
  hostName: string
  onNewSession: () => void
  onRescan: (() => void) | undefined
}): JSX.Element {
  if (filtering) {
    return <p className="px-2 py-6 text-center text-[12px] text-fg-subtle">No match.</p>
  }
  if (unknown) {
    return (
      <EmptyWell
        name="sessions-unknown"
        size="list"
        icon={<TerminalIcon width={18} height={18} />}
        title="Unknown"
        actions={onRescan === undefined ? undefined : <TryAgainButton onClick={onRescan} />}
      >
        {`Floti could not read the folders on ${hostName}.`}
      </EmptyWell>
    )
  }
  if (scanning) {
    return <p className="px-2 py-6 text-center text-[12px] text-fg-subtle">Scanning&hellip;</p>
  }
  return (
    <EmptyWell
      name="sessions-empty"
      size="list"
      icon={<TerminalIcon width={18} height={18} />}
      title="No sessions yet"
      action={{ label: 'New session', keys: shortcutLabel('N'), onClick: onNewSession }}
    >
      Start a session in one of your workspaces.
    </EmptyWell>
  )
}
