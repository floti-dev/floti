import type { JSX, KeyboardEvent } from 'react'
import { useContext, useEffect, useId, useMemo, useRef, useState } from 'react'
import {
  backendName,
  CLAUDE_CODE_BACKEND,
  DEFAULT_SETTINGS,
  historyTitle,
  isProjectPinned,
  listedLocalModels,
  liveSessionsIn,
  LOCAL_MODEL_PREFIX,
  modelList,
  modelName,
  type EffortLevel,
  type HistorySession,
  type InstalledBackend,
  type LaunchAgents,
  type LiveSession,
  type PermissionMode,
  type Profile,
  type Project
} from '@floti/core/types'
import { cn } from '../lib/cn'
import { isHTMLElement, useOwnWindow } from '../lib/ownWindow'
import { hasPrimaryModifier, isMac, shortcutLabel } from '../lib/platform'
import {
  homePath,
  launchSentence,
  profileFor,
  profilesInOrder,
  rankProjects,
  type ProjectMatch
} from '../lib/launcher'
import {
  agentOptions,
  agentValuesNote,
  sandboxNote,
  PLAIN_TERMINAL_NOTE,
  resolveLaunch,
  runnableAgent,
  worktreePlan,
  type Touched
} from '../lib/launchAgent'
import { PROJECT_KIND_ICON } from '../lib/projectIcons'
import { ROW_SELECTED } from '../lib/rows'
import { formatAge, formatMoment } from '../lib/time'
import { AgentPicker } from './AgentPicker'
import { Button } from './Button'
import { IconButton } from './IconButton'
import { BackendIcon, FolderPlusIcon, HistoryIcon, LayersIcon, RefreshIcon, TerminalIcon, WorkspaceIcon } from './icons'
import { MissingPin, ProjectActions, type LauncherProjectActions } from './LauncherProjects'
import { LaunchSentence, RunningHere } from './LaunchNotes'
import { LocalModelsContext } from './LocalModelsContext'
import { ModelPicker } from './ModelPicker'
import { KeyButton } from './KeyButton'
import { Overlay } from './Overlay'
import { Picker } from './Picker'
import { Segmented } from './Segmented'

/** What was on screen when the session was asked for. */
export interface LaunchChoice {
  project: Project
  profileId: number | null
  permissionMode: PermissionMode | null
  /** The conversation to reopen, or null for a new one. */
  resume: HistorySession | null
  /** In the pane beside the focused one. */
  beside: boolean
  /** The agent to start it as, or null for none. */
  agent?: string | null
  /** The agent backend to run, or null for the host's choice. */
  backend?: string | null
  /** The model and effort shown, each null for Default: what is sent is what was shown. */
  chosen?: { model: string | null; effort: EffortLevel | null }
}

export interface NewSessionDialogProps {
  projects: readonly Project[]
  /** When each folder was last worked in, by lower-cased path: the order with nothing typed. */
  recency: ReadonlyMap<string, number>
  /** Every live session on the machine, for "2 running" and the launch warning. */
  live: readonly LiveSession[]
  profiles: readonly Profile[]
  /** For writing paths from `~`. */
  home: string | null
  /** The folder highlighted when it opens - the one in front, usually. */
  initialPath: string | null
  /** The agent picked when it opens: an agent's page's Start a session… names its own. Absent for No agent. */
  initialAgent?: string | null | undefined
  /** Conversations that can be reopened, by lower-cased folder path. Absent means not read yet. */
  resumable: ReadonlyMap<string, readonly HistorySession[]>
  /** The folders on screen, so theirs can be read before the highlight reaches them. */
  onShowing: (paths: readonly string[]) => void
  /** A launch is in flight. */
  busy: boolean
  /** Why the last launch failed. */
  error: string | null
  now: number
  onStart: (choice: LaunchChoice) => void
  /**
   * A plain terminal in the highlighted folder instead of a session (Alt+Enter),
   * beside the focused pane with Ctrl. Absent, the launcher offers none.
   */
  onTerminal?: ((project: Project, beside: boolean) => void) | undefined
  onDismiss: () => void
  /**
   * The hosts it can start on, this PC first, while more than one is
   * connected. The launcher names the one it starts on (`host`) and offers a
   * switch to the others; what it lists (`projects`, `profiles`, `recency`) is
   * that host's. Absent, it names no host: there is only this PC.
   */
  hosts?: readonly LauncherHost[] | undefined
  /** The id of the host it starts on, one of `hosts`. */
  host?: string | undefined
  /** Another host was chosen: the caller lists that host's folders and profiles instead. */
  onHostChange?: ((host: string) => void) | undefined
  /**
   * The agents of the host it starts on and its installed agent backends, for
   * the Agent and Backend pickers; null while they are being read, or when
   * they could not be, which offers No agent alone.
   */
  agents?: LaunchAgents | null | undefined
  /** What can be done with a project besides starting there with the pickers. */
  projectActions?: LauncherProjectActions | undefined
  /** The folders the host scans: how the scan stands, and what adds to it. */
  folders?: LauncherFolders | undefined
  /**
   * The default agent CLI (the `defaultBackend` setting): the backend it
   * starts on until one is picked, where the host has it.
   */
  defaultBackend?: string | undefined
}

export interface LauncherFolders {
  scanning: boolean
  /** Why they could not be read. */
  error?: string | undefined
  onRescan: () => void
  /** Adds a folder to scan. Absent where one cannot be picked from here. */
  onAdd?: (() => void) | undefined
  onNewWorkspace: () => void
}

/** A host the launcher can start a session on. */
export interface LauncherHost {
  id: string
  name: string
  /** A host on another computer, whose name is set in mono. */
  remote: boolean
}

/** The folders whose conversations are read before the highlight reaches them. */
const READ_AHEAD = 6
/** Conversations offered under the highlighted folder. */
const RESUMES = 3

const key = (path: string): string => path.toLowerCase()

/** One row of the list, in the order the arrow keys walk it. */
type Row =
  | { kind: 'project'; id: string; match: ProjectMatch }
  | { kind: 'resume'; id: string; project: Project; session: HistorySession }

/** Which row is highlighted, by identity, so a list that changes keeps it where it can. */
interface Cursor {
  path: string
  resume: string | null
}

/**
 * Ctrl+N: a folder, an agent, a profile, a model, an effort and a permission
 * mode, or a conversation to reopen there - and Enter.
 *
 * Starting sessions is most of what Floti is used for, so this is built for the
 * keyboard: type to narrow the folders, the arrows to move, Tab to the agent,
 * then the profile and the rest, Enter to start and Ctrl+Enter to start beside. Nothing here
 * launches on a click; a click highlights, which is what puts the launch
 * sentence for that row on screen *before* anything runs (DESIGN.md's launch
 * disclosure). A double click, or the Start button, then starts it.
 *
 * **The conversations sit under their folder**, not in a section of their own.
 * They belong to one folder, and a section at the foot of the list could only
 * be reached by arrowing through every other folder on the way - each of which
 * would take the section over as the highlight passed. Under the highlighted
 * folder they are the next rows down.
 *
 * **The profile follows the folder until it is chosen.** Each folder starts
 * with the profile most about it (`profileFor`); once somebody picks one, that
 * is the choice for whatever they move to next. The model, effort and
 * permission mode work the same way against the profile, so each shows the
 * profile's until it is changed - and what is shown is exactly what is sent.
 *
 * **An agent fills the pickers nobody touched** (`resolveLaunch`): its model
 * and effort for the backend, its permission and its profile, each still the
 * person's to change, with a line saying whose they are. The Backend picker is
 * drawn only while the host has more than one agent backend, narrowed to the
 * agent's. An agent that works in a worktree names it in the sentence, and
 * outside a git repository the sentence is the refusal and Start is off.
 */
export function NewSessionDialog({
  projects,
  recency,
  live,
  profiles,
  home,
  initialPath,
  initialAgent = null,
  resumable,
  onShowing,
  busy,
  error,
  now,
  onStart,
  onTerminal,
  onDismiss,
  hosts,
  host,
  onHostChange,
  agents = null,
  projectActions,
  folders,
  defaultBackend = DEFAULT_SETTINGS.defaultBackend
}: NewSessionDialogProps): JSX.Element {
  const ids = useId()
  const view = useOwnWindow()
  const inputRef = useRef<HTMLInputElement>(null)
  /**
   * Where focus was, to hand it back when this closes without starting
   * anything. Read while rendering, because by the first effect the field
   * has already taken it.
   */
  const [returnTo] = useState(() => view.document.activeElement)
  const [query, setQuery] = useState('')
  const [cursor, setCursor] = useState<Cursor | null>(
    initialPath === null ? null : { path: initialPath, resume: null }
  )
  /** The agent picked. Not remembered: every opening starts at No agent (A17), or at the agent whose page opened it. */
  const [chosenAgent, setChosenAgent] = useState<string | null>(initialAgent)
  /** The pickers the person changed: the rest follow the folder and the agent. */
  const [touched, setTouched] = useState<Touched>({})
  const hostName = hosts?.find((each) => each.id === host)?.name ?? 'This PC'

  const dismiss = (): void => {
    if (isHTMLElement(returnTo) && returnTo.isConnected) returnTo.focus()
    onDismiss()
  }

  const isFiltering = query.trim() !== ''
  const pinnedPaths = projectActions?.pinned
  const { pinned, rest } = useMemo(() => {
    const ranked = rankProjects(projects, query, recency)
    if (isFiltering) return { pinned: [], rest: ranked }
    // With nothing typed, the pinned ones lead, by name, and then the folder it was opened on.
    const isPinned = ({ project }: ProjectMatch): boolean => isProjectPinned(pinnedPaths ?? [], project.path)
    const isInitial = ({ project }: ProjectMatch): boolean => initialPath !== null && key(project.path) === key(initialPath)
    const others = ranked.filter((match) => !isPinned(match))
    return {
      pinned: ranked.filter(isPinned).sort((a, b) => a.project.name.localeCompare(b.project.name, undefined, { sensitivity: 'base' })),
      rest: [...others.filter(isInitial), ...others.filter((match) => !isInitial(match))]
    }
  }, [projects, query, isFiltering, recency, initialPath, pinnedPaths])
  const shown = useMemo(() => [...pinned, ...rest], [pinned, rest])
  /** Pinned folders the scan does not find, once it has looked. */
  const missing =
    isFiltering || projects.length === 0
      ? []
      : (pinnedPaths ?? []).filter((path) => !projects.some((project) => key(project.path) === key(path)))

  const selected =
    shown.find((match) => cursor !== null && key(match.project.path) === key(cursor.path))?.project ??
    shown[0]?.project ??
    null
  const resumes = selected === null ? [] : (resumable.get(key(selected.path)) ?? []).slice(0, RESUMES)

  // Ids by position: a path may hold a space, and an id may not.
  const rows: Row[] = shown.flatMap((match, index): Row[] => [
    { kind: 'project', id: `${ids}-p${String(index)}`, match },
    ...(match.project === selected
      ? resumes.map(
          (session): Row => ({
            kind: 'resume',
            id: `${ids}-r-${session.sessionId}`,
            project: match.project,
            session
          })
        )
      : [])
  ])
  const highlighted =
    rows.find((row) =>
      row.kind === 'resume'
        ? cursor?.resume === row.session.sessionId
        : cursor !== null &&
          cursor.resume === null &&
          key(row.match.project.path) === key(cursor.path)
    ) ??
    rows.find((row) => row.kind === 'project' && row.match.project === selected) ??
    null

  const selectedPath = selected?.path
  const readAhead = shown.slice(0, READ_AHEAD).map((match) => match.project.path)
  const shownKey = [...new Set([...readAhead, ...(selectedPath === undefined ? [] : [selectedPath])])].join('\n')
  useEffect(() => {
    onShowing(shownKey === '' ? [] : shownKey.split('\n'))
  }, [shownKey, onShowing])

  // The highlighted row stays in view as the arrows move it.
  const highlightedId = highlighted?.id ?? null
  useEffect(() => {
    if (highlightedId === null) return
    view.document.getElementById(highlightedId)?.scrollIntoView?.({ block: 'nearest' })
  }, [highlightedId, view])

  // Another host's agents (A25): the agent picked stays only where that
  // host has one by its name, and the line under the pickers says when it
  // does not.
  const dropped =
    chosenAgent !== null && agents !== null && !agents.agents.some((each) => each.name === chosenAgent)
      ? chosenAgent
      : null

  const sortedProfiles = useMemo(() => profilesInOrder(profiles), [profiles])
  const agent = runnableAgent(agents, chosenAgent)
  const resume = highlighted?.kind === 'resume' ? highlighted.session : null
  const launch = resolveLaunch({
    agent,
    installed: agents?.backends ?? [],
    profiles,
    folderProfile: selected === null ? null : profileFor(selected.path, profiles),
    touched,
    defaultBackend,
    // A conversation reopens on the backend that recorded it, and the
    // pickers show what that backend takes.
    resumeBackend: resume === null ? null : (resume.backend ?? CLAUDE_CODE_BACKEND)
  })
  const { profile, mode, model, effort } = launch
  const here = selected === null ? [] : liveSessionsIn(live, selected.path)
  const plan =
    selected === null || resume !== null
      ? null
      : worktreePlan(agent, selected, selected.name, homePath(selected.path, home))
  const refused = plan?.kind === 'refused' ? plan.reason : null
  const note = agent === null ? null : agentValuesNote(agent.name, launch.fromAgent)
  const options = agentOptions(agents, hostName)
  const plain = launch.command !== null
  // Before the host's backends are read nothing is offered: the launch goes
  // to the default, and the sentence names it rather than any other.
  const startOn = launch.backend ?? defaultBackend
  const sandboxLine = plain ? null : sandboxNote(launch.backends.find((each) => each.id === startOn) ?? null, mode)
  const launchedOn = { id: startOn, name: launch.backends.find((each) => each.id === startOn)?.name ?? backendName(startOn) }
  // A conversation reopens on the backend that ran it, as its descriptor says.
  const resumedOn = (session: HistorySession): { id: string; name: string; resumeCommand?: string | undefined } => {
    const id = session.backend ?? CLAUDE_CODE_BACKEND
    const found = launch.backends.find((each) => each.id === id)
    return { id, name: found?.name ?? backendName(id), resumeCommand: found?.resumeCommand }
  }

  const start = (beside: boolean): void => {
    if (busy || selected === null || refused !== null) return
    onStart({
      project: selected,
      profileId: profile?.id ?? null,
      permissionMode: mode,
      resume,
      beside,
      agent: agent?.name ?? null,
      // The host reopens a conversation with the backend it is given.
      backend: resume === null ? startOn : resumedOn(resume).id,
      chosen: { model, effort }
    })
  }

  const terminal = (beside: boolean): void => {
    if (busy || selected === null || onTerminal === undefined) return
    onTerminal(selected, beside)
  }

  const move = (step: 1 | -1): void => {
    if (rows.length === 0) return
    const at = highlighted === null ? -1 : rows.indexOf(highlighted)
    const next = rows[Math.max(0, Math.min(rows.length - 1, at + step))]
    if (next === undefined) return
    setCursor(
      next.kind === 'project'
        ? { path: next.match.project.path, resume: null }
        : { path: next.project.path, resume: next.session.sessionId }
    )
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const target = event.target as HTMLElement
    // Enter presses a button. On a picker it starts, the model's too.
    const onButton = target.tagName === 'BUTTON' && target.getAttribute('role') !== 'combobox'
    if (event.key === 'Enter' && event.altKey && !event.shiftKey && !onButton) {
      event.preventDefault()
      terminal(hasPrimaryModifier(event))
      return
    }
    if (event.key === 'Enter' && !event.altKey && !event.shiftKey && !onButton) {
      event.preventDefault()
      start(hasPrimaryModifier(event))
      return
    }
    // The arrows belong to the field. On a picker they change its value.
    if (target !== inputRef.current) return
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      move(event.key === 'ArrowDown' ? 1 : -1)
    }
  }

  // A local model's id says little, so the sentence has its name.
  const local = useContext(LocalModelsContext)
  const saidModel =
    local === null || model?.startsWith(LOCAL_MODEL_PREFIX) !== true
      ? model
      : modelName(modelList(launch.descriptor, listedLocalModels(local.state)), model)

  const sentence =
    selected === null || refused !== null
      ? null
      : launchSentence({
          cwd: selected.path,
          home,
          profile,
          permissionMode: mode,
          resume: resume === null ? null : historyTitle(resume),
          model: saidModel,
          effort,
          agent,
          rules: 'flags',
          worktree: plan?.kind === 'made' ? plan : null,
          command: launch.command,
          backend: resume === null ? launchedOn : resumedOn(resume)
        })

  const severalPrograms = launch.backends.length > 1
  const modelPicker = (
    <>
      <label
        htmlFor={`${ids}-model`}
        className={cn('text-secondary text-fg-muted', severalPrograms ? 'ml-2.5 w-[41px]' : 'w-[52px]')}
      >
        Model
      </label>
      <ModelPicker
        id={`${ids}-model`}
        size="sm"
        program={launch.descriptor}
        value={model}
        onChange={(chosen) => setTouched((was) => ({ ...was, model: { model: chosen, backend: launch.backend } }))}
        className={severalPrograms ? 'w-[170px]' : 'w-[118px]'}
      />
    </>
  )

  // The rows of the pinned projects, with their conversations, and then the others'.
  const firstOther = ((): number => {
    const at = rest[0] === undefined ? -1 : rows.findIndex((row) => row.kind === 'project' && row.match === rest[0])
    return at === -1 ? rows.length : at
  })()
  const option = (row: Row): JSX.Element =>
    row.kind === 'project' ? (
      <ProjectOption
        key={row.id}
        id={row.id}
        match={row.match}
        home={home}
        running={liveSessionsIn(live, row.match.project.path).length}
        highlighted={row === highlighted}
        actions={
          projectActions === undefined ? null : (
            <ProjectActions project={row.match.project} actions={projectActions} backends={agents?.backends ?? []} busy={busy} />
          )
        }
        onPick={() => setCursor({ path: row.match.project.path, resume: null })}
        onStart={() => start(false)}
      />
    ) : (
      <ResumeOption
        key={row.id}
        id={row.id}
        session={row.session}
        now={now}
        highlighted={row === highlighted}
        onPick={() => setCursor({ path: row.project.path, resume: row.session.sessionId })}
        onStart={() => start(false)}
      />
    )

  return (
    <Overlay
      aria-label="New session"
      align="top"
      className="max-w-[620px]"
      onDismiss={dismiss}
      onKeyDown={onKeyDown}
    >
      <header className="flex h-[50px] shrink-0 items-center gap-2.5 border-b border-border px-4">
        {/* Drawn at the end, and before the field for the keyboard, so that Tab goes from the field to Role. */}
        <span className="order-last flex shrink-0 items-center gap-1">
          {folders !== undefined && (
            <>
              <IconButton size="sm" label="Rescan" disabled={folders.scanning} onClick={folders.onRescan}>
                <RefreshIcon width={14} height={14} className={cn(folders.scanning && 'animate-spin')} />
              </IconButton>
              <IconButton size="sm" label="New workspace" onClick={folders.onNewWorkspace}>
                <WorkspaceIcon width={14} height={14} />
              </IconButton>
              {folders.onAdd !== undefined && (
                <IconButton size="sm" label="Add folder" onClick={folders.onAdd}>
                  <FolderPlusIcon width={14} height={14} />
                </IconButton>
              )}
            </>
          )}
        </span>
        <TerminalIcon width={17} height={17} className="shrink-0 text-fg-muted" />
        <input
          ref={inputRef}
          autoFocus
          value={query}
          onChange={(event) => {
            setQuery(event.target.value)
            setCursor(null)
          }}
          role="combobox"
          aria-label="Folder"
          aria-expanded="true"
          aria-controls={`${ids}-list`}
          aria-activedescendant={highlighted?.id}
          aria-autocomplete="list"
          spellCheck={false}
          placeholder="Search projects"
          // The field is the whole header, so it carries no well of its own:
          // a box drawn inside the palette's own top edge would be two frames
          // around one thing.
          className="min-w-0 flex-1 field-bare text-title font-normal focus:outline-none"
        />
        {hosts !== undefined && hosts.length > 1 && (
          <Segmented
            label="Host"
            mark="data-launcher-host"
            options={hosts}
            chosen={host ?? null}
            onChoose={(id) => onHostChange?.(id)}
          />
        )}
      </header>

      <div
        id={`${ids}-list`}
        role="listbox"
        aria-label="Folders"
        // Out of the tab order: Chromium makes a scrolling box focusable when
        // nothing in it is, and Tab is the way to the profile.
        tabIndex={-1}
        className="max-h-[330px] min-h-0 overflow-y-auto px-1.5 pt-1.5 pb-1 outline-none"
      >
        {pinned.length + missing.length > 0 && <div className={cn(LABEL, 'px-2.5 pt-2 pb-[5px]')}>Pinned</div>}
        {rows.slice(0, firstOther).map(option)}
        {missing.map((path) => (
          <MissingPin key={path} path={path} onTogglePin={(gone) => projectActions?.onTogglePin(gone)} />
        ))}
        {(rows.length > firstOther || rows.length === 0) && (
          <div className={cn(LABEL, 'px-2.5 pt-2 pb-[5px]')}>Projects</div>
        )}
        {rows.slice(firstOther).map(option)}
        {rows.length === 0 && (
          <p className="px-2.5 pt-1 pb-3 text-secondary text-fg-muted">
            {folders?.error !== undefined
              ? `The folders could not be read. ${folders.error}`
              : projects.length === 0
              ? folders?.scanning === true
                ? 'Scanning…'
                : 'No folders yet.'
              : `No folders match “${query.trim()}”.`}
          </p>
        )}
      </div>

      <div className="flex shrink-0 flex-col gap-2.5 border-t border-border px-4 pt-3.5 pb-2">
        <div className="flex flex-wrap items-center gap-2">
          <label htmlFor={`${ids}-agent`} className="w-[52px] text-secondary text-fg-muted">
            Role
          </label>
          <AgentPicker
            id={`${ids}-agent`}
            value={agent?.name ?? null}
            options={options}
            onChange={setChosenAgent}
            className="w-[190px]"
          />
          {!plain && (
            <>
              <label htmlFor={`${ids}-profile`} className="ml-2.5 text-secondary text-fg-muted">
                Profile
              </label>
              <Picker
                id={`${ids}-profile`}
                icon={<LayersIcon width={13} height={13} className="text-fg-muted" />}
                value={profile === null ? '' : String(profile.id)}
                onChange={(value) =>
                  setTouched((was) => ({ ...was, profile: { id: value === '' ? null : Number(value) } }))
                }
                className="w-[170px]"
              >
                <option value="">No profile</option>
                {sortedProfiles.map((candidate) => (
                  <option key={candidate.id} value={String(candidate.id)}>
                    {candidate.name}
                  </option>
                ))}
              </Picker>
            </>
          )}
        </div>
        {dropped !== null && (
          <p data-agent-dropped className="-mt-1 pl-[60px] text-meta leading-[1.5] text-fg-muted">
            {hostName} has no role called {dropped}.
          </p>
        )}
        {/* Above the choices it decides, with the model, whose names are long
            where there are several programs. */}
        {severalPrograms && (
          <div className="flex items-center gap-2">
            <label htmlFor={`${ids}-backend`} className="w-[52px] text-secondary text-fg-muted">
              Program
            </label>
            <BackendPicker
              id={`${ids}-backend`}
              value={launch.backend}
              backends={launch.backends}
              onChange={(id) => setTouched((was) => ({ ...was, backend: { id } }))}
              className="w-[190px]"
            />
            {modelPicker}
          </div>
        )}
        {plain ? (
          <p data-plain-command className="-mt-1 pl-[60px] text-meta leading-[1.5] text-fg-subtle">
            {PLAIN_TERMINAL_NOTE}
          </p>
        ) : (
        <div className="flex flex-wrap items-center gap-2">
          {!severalPrograms && modelPicker}
          <label
            htmlFor={`${ids}-effort`}
            className={cn('text-secondary text-fg-muted', severalPrograms ? 'w-[52px]' : 'ml-2.5')}
          >
            Effort
          </label>
          <Picker
            id={`${ids}-effort`}
            value={effort ?? ''}
            onChange={(value) =>
              setTouched((was) => ({
                ...was,
                effort: { effort: value === '' ? null : (value as EffortLevel), backend: launch.backend }
              }))
            }
            className="w-[110px]"
          >
            <option value="">Default</option>
            {launch.efforts.map((level) => (
              <option key={level} value={level}>
                {level}
              </option>
            ))}
          </Picker>
          <label htmlFor={`${ids}-mode`} className="ml-2.5 text-secondary text-fg-muted">
            Permissions
          </label>
          <Picker
            id={`${ids}-mode`}
            value={mode ?? ''}
            onChange={(value) =>
              setTouched((was) => ({ ...was, mode: { mode: value === '' ? null : (value as PermissionMode) } }))
            }
            className="w-[128px]"
          >
            <option value="">Default</option>
            {launch.modes.map((choice) => (
              <option key={choice.mode} value={choice.mode}>
                {choice.label}
              </option>
            ))}
          </Picker>
        </div>
        )}
        {note !== null && (
          <p data-agent-note className="-mt-1 pl-[60px] text-meta leading-[1.5] text-fg-subtle">
            {note}
          </p>
        )}
        {sandboxLine !== null && (
          <p data-sandbox-note className="-mt-1 pl-[60px] text-meta leading-[1.5] text-fg-subtle">
            {sandboxLine}
          </p>
        )}

        {sentence !== null && <LaunchSentence parts={sentence} />}
        {refused !== null && (
          <p data-launch-refused role="alert" className="text-secondary text-danger">
            {refused}
          </p>
        )}

        <RunningHere sessions={here} />

        {error !== null && (
          <p role="alert" className="text-secondary text-danger">
            {error}
          </p>
        )}
      </div>

      <footer className="flex shrink-0 items-center gap-1 px-4 pt-1 pb-3.5 text-meta text-fg-subtle">
        <Button
          kind="main"
          onMouseDown={keepFocus}
          onClick={() => start(false)}
          disabled={busy || selected === null || refused !== null}
          className="mr-1.5"
        >
          <span className="font-mono font-normal opacity-70">↵</span>
          {busy ? 'Starting…' : 'Start'}
        </Button>
        <KeyButton
          keys={shortcutLabel('↵', { separator: ' ' })}
          onClick={() => start(true)}
          disabled={busy || selected === null || refused !== null}
        >
          Open beside
        </KeyButton>
        {onTerminal !== undefined && (
          <KeyButton keys={isMac() ? '⌥↵' : 'Alt ↵'} onClick={() => terminal(false)} disabled={busy || selected === null}>
            Terminal
          </KeyButton>
        )}
        <span className="px-1.5">
          <span className="font-mono text-fg-muted">Tab</span> Role
        </span>
        <span className="flex-1" />
        <KeyButton keys="Esc" onClick={dismiss}>
          Close
        </KeyButton>
      </footer>
    </Overlay>
  )
}

/**
 * The Backend picker the launchers share: the backends a launch can run on,
 * by name, with the chosen one's brand mark beside its value. A launcher
 * draws it only while there is more than one to choose.
 */
export function BackendPicker({
  id,
  value,
  backends,
  onChange,
  className
}: {
  id: string
  value: string | null
  backends: readonly InstalledBackend[]
  onChange: (id: string) => void
  className: string
}): JSX.Element {
  return (
    <Picker
      id={id}
      icon={<BackendIcon backend={value ?? backends[0]?.id} width={13} height={13} className="text-fg-muted" />}
      value={value ?? ''}
      onChange={onChange}
      className={className}
    >
      {backends.map((backend) => (
        <option key={backend.id} value={backend.id}>
          {backend.name}
        </option>
      ))}
    </Picker>
  )
}

/** What names the rows under it. */
const LABEL = 'text-label text-fg-muted'

/**
 * A row is chosen with the pointer without taking focus from the field, so the
 * arrows and Enter go on working from wherever the pointer left the highlight.
 */
const keepFocus = (event: { preventDefault: () => void }): void => event.preventDefault()

function ProjectOption({
  id,
  match,
  home,
  running,
  highlighted,
  actions,
  onPick,
  onStart
}: {
  id: string
  match: ProjectMatch
  home: string | null
  running: number
  highlighted: boolean
  /** Its own actions, drawn while the pointer or the highlight is on it. */
  actions: JSX.Element | null
  onPick: () => void
  onStart: () => void
}): JSX.Element {
  const { project, hit } = match
  const Icon = PROJECT_KIND_ICON[project.kind]
  return (
    <div
      id={id}
      role="option"
      aria-selected={highlighted}
      aria-label={project.name}
      title={project.path}
      onMouseDown={keepFocus}
      onClick={onPick}
      onDoubleClick={onStart}
      className={cn(
        'group/project flex h-[38px] items-center gap-2.5 rounded-raised px-2.5 transition-colors',
        highlighted ? ROW_SELECTED : 'hover:bg-fill-faint'
      )}
    >
      <Icon width={15} height={15} className="shrink-0 text-fg-muted" />
      <span className="min-w-[150px] shrink-0 truncate text-body text-fg">
        {hit === null ? (
          project.name
        ) : (
          <>
            <span className="text-fg-muted">{project.name.slice(0, hit[0])}</span>
            <span className="text-accent-text">{project.name.slice(hit[0], hit[1])}</span>
            <span className="text-fg-muted">{project.name.slice(hit[1])}</span>
          </>
        )}
      </span>
      <span className="min-w-0 flex-1 truncate font-mono text-meta text-fg-muted">
        {homePath(project.path, home)}
      </span>
      {running > 0 && (
        <span className="shrink-0 text-meta text-fg-muted">{running} running</span>
      )}
      {actions !== null && (
        <span className={highlighted ? 'contents' : 'hidden group-hover/project:contents'}>{actions}</span>
      )}
    </div>
  )
}

function ResumeOption({
  id,
  session,
  now,
  highlighted,
  onPick,
  onStart
}: {
  id: string
  session: HistorySession
  now: number
  highlighted: boolean
  onPick: () => void
  onStart: () => void
}): JSX.Element {
  const title = historyTitle(session)
  return (
    <div
      id={id}
      role="option"
      aria-selected={highlighted}
      aria-label={`Resume ${title}`}
      onMouseDown={keepFocus}
      onClick={onPick}
      onDoubleClick={onStart}
      className={cn(
        // Indented to the folder's name: these belong to the row above.
        'flex h-[34px] items-center gap-2.5 rounded-raised pr-2.5 pl-[35px] transition-colors',
        highlighted ? ROW_SELECTED : 'hover:bg-fill-faint'
      )}
    >
      <HistoryIcon width={14} height={14} className="shrink-0 text-fg-subtle" />
      <span className={cn('min-w-0 flex-1 truncate text-body', highlighted ? 'text-fg' : 'text-fg-muted')}>
        {title}
      </span>
      <span className="shrink-0 text-meta text-fg-muted" title={formatMoment(session.lastAt)}>
        {formatAge(session.lastAt, now)}
      </span>
    </div>
  )
}
