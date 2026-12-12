import type { JSX } from 'react'
import { useMemo, useRef, useState } from 'react'
import { DEFAULT_SETTINGS, type InstalledBackend, type Profile, type Project } from '@floti/core/types'
import { folderName, homePath, profilesInOrder, rankProjects } from '../lib/launcher'
import { agentOptions } from '../lib/launchAgent'
import { shortcutLabel } from '../lib/platform'
import type { PopupAnchor } from '../lib/popup'
import { PROJECT_KIND_ICON } from '../lib/projectIcons'
import { AgentCardIcon, BackendIcon, ConsoleIcon, GlobeIcon, LayersIcon, TerminalIcon } from './icons'
import { Menu, type MenuEntry } from './Menu'
import type { LauncherHost } from './NewSessionDialog'
import { NewSessionPopover, type NewSessionPopoverProps } from './NewSessionPopover'

export interface NewTabMenuProps
  extends Omit<NewSessionPopoverProps, 'at' | 'anchorRef' | 'hostName' | 'initialAgent' | 'initialBackend'> {
  /** The `+` that was pressed. Everything here hangs from it. */
  anchor: HTMLElement
  /** One click on a profile starts it, in its own folder. */
  onProfile: (profile: Profile) => void
  /** A new, empty browser tab. */
  onBrowser: () => void
  /** A plain terminal in a folder - a shell, no `claude`. */
  onTerminal: (project: Project) => void
  /**
   * The hosts a session, a profile or a terminal can open on, this PC first,
   * while more than one is connected. The menu names the one it opens on
   * (`host`) and offers the others; the folders and profiles it is given are
   * that host's. Absent, it names no host: there is only this PC.
   */
  hosts?: readonly LauncherHost[] | undefined
  /** The id of the host it opens on, one of `hosts`. */
  host?: string | undefined
  /** Another host was chosen: the caller gives that host's folders and profiles instead. */
  onHostChange?: ((host: string) => void) | undefined
}

/** A host entry's id in the first step's list; no kind's id starts so. */
const HOST_ENTRY = 'host:'
/** A session row's id for one agent CLI, by its backend's id; no kind's id starts so. */
const BACKEND_ENTRY = 'backend:'

/**
 * The agent CLIs a session row is offered for, the default first and the rest
 * in the host's order. A default the host does not have leaves the host's
 * order as it is, so its first backend is the one Ctrl+N starts on.
 */
export function sessionBackends(installed: readonly InstalledBackend[], defaultBackend: string): InstalledBackend[] {
  const wanted = defaultBackend.toLowerCase()
  const first = installed.find((backend) => backend.id.toLowerCase() === wanted)
  return first === undefined ? [...installed] : [first, ...installed.filter((backend) => backend !== first)]
}

type Stage = 'kind' | 'session' | 'profile' | 'agent' | 'terminal'

/**
 * What a pane's `+` opens: first what kind of tab, then whatever that kind
 * needs - all of it hanging from the `+`, the way a browser's new-tab button
 * works, and all of it landing in the pane the `+` belongs to.
 *
 * - **Session** is one row per agent CLI installed on the host, by its name
 *   ("Claude Code", "Codex") and brand mark (`BackendIcon`), the default
 *   agent CLI first with Ctrl+N's hint.
 *   Each becomes the new-session popover (`NewSessionPopover`) on that
 *   backend. While the host's backends are being read, or where it listed
 *   none, it is one Session row, and the popover opens on the default.
 * - **Profile session** becomes the list of profiles; one click starts one in
 *   its own folder, which is the launch the Profiles view's rows make.
 * - **Agent session** becomes the host's agents, each with its description,
 *   one no backend here can run disabled with the reason; picking one becomes
 *   the session popover with that agent picked, in the pane's folder (A22). A
 *   file that cannot be loaded is left out here: the dialog lists it.
 * - **Browser tab** opens straight away: an empty page, its address bar taking
 *   the caret.
 * - **Terminal** becomes the list of folders, the pane's own first and then the
 *   ones worked in last; one click opens a plain shell there.
 *
 * Each step replaces the one before rather than stacking beside it, so there is
 * one popup at a time and Escape always means "none of this".
 */
export function NewTabMenu({
  anchor,
  profiles,
  onProfile,
  onBrowser,
  onTerminal,
  onDismiss,
  hosts,
  host,
  onHostChange,
  ...session
}: NewTabMenuProps): JSX.Element {
  const [stage, setStage] = useState<Stage>('kind')
  /** The agent Agent session's list picked, which the popover opens with. */
  const [pickedAgent, setPickedAgent] = useState<string | null>(null)
  /** The agent CLI a session row picked, which the popover opens on. */
  const [pickedBackend, setPickedBackend] = useState<string | null>(null)
  // Measured once, when it opens. A strip that moves under it closes it anyway:
  // a resize is a dismissal.
  const [at] = useState<PopupAnchor>(() => ({ below: anchor.getBoundingClientRect() }))
  const anchorRef = useRef<HTMLElement | null>(anchor)
  const sorted = useMemo(() => profilesInOrder(profiles), [profiles])
  const { projects, recency, initialPath, home } = session
  const folders = useMemo(() => {
    const ranked = rankProjects(projects, '', recency).map((match) => match.project)
    const own = initialPath?.toLowerCase()
    const first = ranked.find((project) => project.path.toLowerCase() === own)
    return first === undefined ? ranked : [first, ...ranked.filter((project) => project !== first)]
  }, [projects, recency, initialPath])

  const choosing = hosts !== undefined && hosts.length > 1
  const on = choosing ? hosts.find((each) => each.id === host) : undefined

  if (stage === 'session') {
    return (
      <NewSessionPopover
        {...session}
        profiles={profiles}
        at={at}
        anchorRef={anchorRef}
        onDismiss={onDismiss}
        hostName={on?.remote === true ? on.name : undefined}
        initialAgent={pickedAgent}
        initialBackend={pickedBackend}
      />
    )
  }

  const hostName = on?.remote === true ? on.name : 'This PC'
  const agentRows = agentOptions(session.agents ?? null, hostName).filter((option) => !option.bad)
  if (stage === 'agent') {
    const runnable = agentRows.filter((option) => !option.disabled)
    const cannot = agentRows.filter((option) => option.disabled)
    const toEntry = (option: (typeof agentRows)[number]): MenuEntry => ({
      kind: 'item',
      id: option.name,
      label: option.name,
      detail: option.detail,
      disabled: option.disabled,
      title: option.disabled ? option.detail : undefined
    })
    const place = folders[0]?.name
    return (
      <Menu
        label="Start an agent session"
        at={at}
        anchorRef={anchorRef}
        entries={[
          { kind: 'heading', id: 'agents', label: place === undefined ? 'Agent session' : `Agent session in ${place}` },
          ...runnable.map(toEntry),
          ...(cannot.length > 0 && runnable.length > 0 ? [{ kind: 'separator' as const, id: 'cannot' }] : []),
          ...cannot.map(toEntry)
        ]}
        stayOpen
        onSelect={(name) => {
          if (!runnable.some((option) => option.name === name)) return
          setPickedAgent(name)
          setStage('session')
        }}
        onDismiss={onDismiss}
      />
    )
  }

  if (stage === 'profile') {
    return (
      <Menu
        label="Start a profile"
        at={at}
        anchorRef={anchorRef}
        entries={sorted.map(
          (profile): MenuEntry => ({
            kind: 'item',
            id: String(profile.id),
            label: profile.name,
            icon: <LayersIcon width={13} height={13} />,
            hint: folderName(profile.root)
          })
        )}
        onSelect={(id) => {
          const profile = sorted.find((candidate) => String(candidate.id) === id)
          if (profile !== undefined) onProfile(profile)
        }}
        onDismiss={onDismiss}
      />
    )
  }

  if (stage === 'terminal') {
    return (
      <Menu
        label="Open a terminal in"
        at={at}
        anchorRef={anchorRef}
        entries={folders.map((project): MenuEntry => {
          const Icon = PROJECT_KIND_ICON[project.kind]
          return {
            kind: 'item',
            id: project.path,
            label: project.name,
            icon: <Icon width={13} height={13} />,
            title: homePath(project.path, home)
          }
        })}
        onSelect={(path) => {
          const project = folders.find((candidate) => candidate.path === path)
          if (project !== undefined) onTerminal(project)
        }}
        onDismiss={onDismiss}
      />
    )
  }

  const ctrlN = shortcutLabel('N', { separator: ' ' })
  const backends = sessionBackends(session.agents?.backends ?? [], session.defaultBackend ?? DEFAULT_SETTINGS.defaultBackend)
  const sessionRows: MenuEntry[] =
    backends.length === 0
      ? [{ kind: 'item', id: 'session', label: 'Session', icon: <TerminalIcon width={13} height={13} />, hint: ctrlN }]
      : backends.map(
          (backend, index): MenuEntry => ({
            kind: 'item',
            id: `${BACKEND_ENTRY}${backend.id}`,
            label: backend.name,
            icon: <BackendIcon backend={backend.id} width={13} height={13} />,
            ...(index === 0 ? { hint: ctrlN } : {})
          })
        )
  const kinds: MenuEntry[] = [
    ...sessionRows,
    {
      kind: 'item',
      id: 'profile',
      label: 'Profile session',
      icon: <LayersIcon width={13} height={13} />,
      disabled: sorted.length === 0,
      title: sorted.length === 0 ? 'No profiles yet. Make one from Profiles on the rail.' : undefined
    },
    {
      kind: 'item',
      id: 'agent',
      label: 'Agent session',
      icon: <AgentCardIcon width={13} height={13} />,
      disabled: agentRows.length === 0,
      // Not read yet is not the same as having none.
      title:
        session.agents == null
          ? `Reading ${hostName}'s agents…`
          : agentRows.length === 0
            ? `${hostName} has no agents yet.`
            : undefined
    },
    {
      kind: 'item',
      id: 'terminal',
      label: 'Terminal',
      icon: <ConsoleIcon width={13} height={13} />,
      disabled: folders.length === 0,
      title: folders.length === 0 ? 'No folders yet. Add one to scan from the sidebar.' : undefined
    },
    { kind: 'item', id: 'browser', label: 'Browser tab', icon: <GlobeIcon width={13} height={13} /> }
  ]
  // Which host a session, a profile or a terminal opens on, chosen here first
  // while there is more than one; the browser is this PC's whichever is ticked.
  const entries: MenuEntry[] = choosing
    ? [
        { kind: 'heading', id: 'hosts', label: 'Open on' },
        ...hosts.map(
          (each): MenuEntry => ({ kind: 'item', id: `${HOST_ENTRY}${each.id}`, label: each.name, checked: each.id === host })
        ),
        { kind: 'separator', id: 'kinds' },
        ...kinds
      ]
    : kinds

  return (
    <Menu
      label="New tab"
      at={at}
      anchorRef={anchorRef}
      entries={entries}
      // Choosing a kind moves on to its step rather than closing: the menu
      // closes itself only for the one that has no step.
      stayOpen
      onSelect={(id) => {
        if (id.startsWith(HOST_ENTRY)) {
          const chosen = id.slice(HOST_ENTRY.length)
          if (chosen !== host) onHostChange?.(chosen)
        } else if (id.startsWith(BACKEND_ENTRY)) {
          setPickedBackend(id.slice(BACKEND_ENTRY.length))
          setStage('session')
        } else if (id === 'browser') {
          onBrowser()
          onDismiss()
        } else {
          setStage(id === 'session' || id === 'terminal' || id === 'agent' ? id : 'profile')
        }
      }}
      onDismiss={onDismiss}
    />
  )
}
