import type { FocusEvent, JSX, KeyboardEvent, RefObject } from 'react'
import { useEffect, useId, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import {
  backendName,
  CLAUDE_CODE_BACKEND,
  DEFAULT_SETTINGS,
  historyTitle,
  liveSessionsIn,
  type HistorySession,
  type LaunchAgents,
  type LiveSession,
  type Profile,
  type Project
} from '@floti/core/types'
import { cn } from '../lib/cn'
import { shortcutLabel } from '../lib/platform'
import { homePath, launchSentence, profileFor, profilesInOrder, rankProjects } from '../lib/launcher'
import {
  agentOptions,
  sandboxNote,
  PLAIN_TAB_NOTE,
  resolveLaunch,
  runnableAgent,
  worktreePlan,
  type AgentField,
  type ResolvedLaunch
} from '../lib/launchAgent'
import { usePopup, type PopupAnchor } from '../lib/popup'
import { PROJECT_KIND_ICON } from '../lib/projectIcons'
import { formatAge } from '../lib/time'
import { AgentPicker } from './AgentPicker'
import { HistoryIcon, LayersIcon } from './icons'
import { LaunchSentence, RunningHere } from './LaunchNotes'
import { Menu } from './Menu'
import { BackendPicker, type LaunchChoice } from './NewSessionDialog'
import { Picker } from './Picker'

export interface NewSessionPopoverProps {
  /** Under the `+` it hangs from. */
  at: PopupAnchor
  /** The `+` itself: a press on it is its own toggle, not a press outside. */
  anchorRef: RefObject<HTMLElement | null>
  projects: readonly Project[]
  /** When each folder was last worked in, by lower-cased path. */
  recency: ReadonlyMap<string, number>
  /** Every live session on the machine, for the launch warning. */
  live: readonly LiveSession[]
  profiles: readonly Profile[]
  /** For writing paths from `~`. */
  home: string | null
  /** The folder it opens on: the one the pane is about, when it is about one. */
  initialPath: string | null
  /** Conversations that can be reopened, by lower-cased folder path. Absent means not read yet. */
  resumable: ReadonlyMap<string, readonly HistorySession[]>
  /** The folder chosen, so its conversations are read before Resume is pressed. */
  onShowing: (paths: readonly string[]) => void
  /** A launch is in flight. */
  busy: boolean
  /** Why the last launch failed. */
  error: string | null
  now: number
  onStart: (choice: LaunchChoice) => void
  onDismiss: () => void
  /**
   * The host on another computer it starts on, by name; its folders and
   * profiles are the ones listed. Absent for this PC, which it does not name.
   */
  hostName?: string | undefined
  /** The agents of the host it starts on, for the Agent picker; null while they are read. */
  agents?: LaunchAgents | null | undefined
  /** The agent it opens with picked: a pane's + menu's Agent session. */
  initialAgent?: string | null | undefined
  /** The backend it opens with picked: a pane's + menu's row for that agent CLI. Absent for the default. */
  initialBackend?: string | null | undefined
  /**
   * The default agent CLI (the `defaultBackend` setting): the backend it
   * starts on until one is picked, where the host has it.
   */
  defaultBackend?: string | undefined
}

/**
 * The line that says the agent's values are left to Ctrl+N: "Model, effort
 * and permissions come from research-lead. Ctrl+N changes them." The
 * profile is the popover's own to pick, so it is not named.
 */
function ctrlNNote(agent: string, fields: readonly AgentField[]): string | null {
  const named = fields.filter((field) => field !== 'profile')
  if (named.length === 0) return null
  const words = named.length === 1 ? named[0]! : `${named.slice(0, -1).join(', ')} and ${named.at(-1)!}`
  const plural = named.length > 1 || named[0] === 'permissions'
  return `${words.charAt(0).toUpperCase()}${words.slice(1)} ${plural ? 'come' : 'comes'} from ${agent}. Ctrl+N changes ${plural ? 'them' : 'it'}.`
}

/** Recent folders offered at the foot. */
const RECENT = 3

/** The caps label (DESIGN.md "Section labels"). */
const CAPS = 'text-[10px] font-semibold tracking-[.07em] text-fg-subtle uppercase'

const BUTTON = 'h-[28px] rounded-well border text-[12.5px] transition-colors disabled:cursor-default disabled:opacity-50'

const key = (path: string): string => path.toLowerCase()

/** A select whose list is open: its keys are the list's, not the popover's. */
function isOpen(select: HTMLSelectElement): boolean {
  try {
    return select.matches(':open')
  } catch {
    // A DOM with no `:open` has no list of its own to be open.
    return false
  }
}

/**
 * A new session from a pane's `+`: the launcher as a popover anchored under the
 * button, where Ctrl+N's is a palette in the middle of the window.
 *
 * Built for the pointer, as the palette is for the keyboard. The folder and the
 * profile are selects rather than a field to type into, the folder opening on
 * the one the pane is about; the sentence under them says what Start will run
 * before it runs (DESIGN.md's launch disclosure); Resume lists the folder's
 * conversations that can be reopened; and the foot offers the folders worked in
 * last, one click each, with the profile each would start with.
 *
 * **The profile follows the folder until it is chosen**, as in the palette, and
 * the permission mode is the profile's. Choosing one is what Ctrl+N is for.
 *
 * **Agent sits between Folder and Profile** (A21). A picked agent gives the
 * session its model, effort and permissions, which a line says Ctrl+N
 * changes, and its tool rules, which the sentence names without spelling.
 * The Recent rows start with No agent.
 *
 * **Backend sits between Agent and Profile**, as Ctrl+N's picker and under
 * its rule: drawn only while more than one backend can run the launch. It
 * opens on the backend the + menu's row chose, otherwise on the default agent
 * CLI, and a Recent row starts on its profile's backend or the default.
 */
export function NewSessionPopover({
  at,
  anchorRef,
  projects,
  recency,
  live,
  profiles,
  home,
  initialPath,
  resumable,
  onShowing,
  busy,
  error,
  now,
  onStart,
  onDismiss,
  hostName,
  agents = null,
  initialAgent = null,
  initialBackend = null,
  defaultBackend = DEFAULT_SETTINGS.defaultBackend
}: NewSessionPopoverProps): JSX.Element {
  const ids = useId()
  const popupRef = useRef<HTMLDivElement>(null)
  const resumeRef = useRef<HTMLButtonElement>(null)
  const [chosenPath, setChosenPath] = useState<string | null>(null)
  const [chosenProfile, setChosenProfile] = useState<{ id: number | null } | null>(null)
  /** The agent picked; not remembered, so it opens at No agent unless the + menu chose one. */
  const [chosenAgent, setChosenAgent] = useState<string | null>(initialAgent)
  /** The backend picked, here or by the + menu's row; null while it follows the profile and the default. */
  const [chosenBackend, setChosenBackend] = useState<string | null>(initialBackend)
  const [resumeAt, setResumeAt] = useState<PopupAnchor | null>(null)

  /** Focus goes back to the `+` when this closes without starting anything. */
  const dismiss = (): void => {
    const anchor = anchorRef.current
    if (anchor?.isConnected === true) anchor.focus({ preventScroll: true })
    onDismiss()
  }

  const place = usePopup({ ref: popupRef, at, anchorRef, holdOpen: resumeAt !== null, onDismiss: dismiss })

  const folders = useMemo(
    () => rankProjects(projects, '', recency).map((match) => match.project),
    [projects, recency]
  )
  const sortedProfiles = useMemo(() => profilesInOrder(profiles), [profiles])
  /** Two folders with one name are told apart by where they are. */
  const shared = useMemo(() => {
    const seen = new Map<string, number>()
    for (const project of projects) seen.set(key(project.name), (seen.get(key(project.name)) ?? 0) + 1)
    return seen
  }, [projects])

  const find = (path: string | null): Project | undefined =>
    path === null ? undefined : folders.find((project) => key(project.path) === key(path))
  const selected = find(chosenPath) ?? find(initialPath) ?? folders[0] ?? null
  // The agent's model, effort and permissions are its own here: Ctrl+N is
  // where they are changed (A21). Only the profile is the person's to pick.
  const agent = runnableAgent(agents, chosenAgent)
  const installed = agents?.backends ?? []
  const resolve = (resume: HistorySession | null): ResolvedLaunch =>
    resolveLaunch({
      agent,
      installed,
      profiles,
      folderProfile: selected === null ? null : profileFor(selected.path, profiles),
      touched: {
        ...(chosenProfile === null ? {} : { profile: chosenProfile }),
        ...(chosenBackend === null ? {} : { backend: { id: chosenBackend } })
      },
      defaultBackend,
      // A conversation reopens on the backend that recorded it, with what
      // that backend takes.
      resumeBackend: resume === null ? null : (resume.backend ?? CLAUDE_CODE_BACKEND)
    })
  const launch = resolve(null)
  const { profile, mode, model, effort } = launch
  /** Before the host's backends are read nothing is offered, and a launch goes to the default. */
  const onBackend = (id: string | null): { id: string; name: string } => {
    const startOn = id ?? defaultBackend
    return { id: startOn, name: installed.find((each) => each.id === startOn)?.name ?? backendName(startOn) }
  }
  const launchedOn = onBackend(launch.backend)
  const sandboxLine = sandboxNote(launch.backends.find((each) => each.id === launchedOn.id) ?? null, mode)
  const place_ = hostName ?? 'This PC'
  const plan = selected === null ? null : worktreePlan(agent, selected, selected.name, homePath(selected.path, home))
  const refused = plan?.kind === 'refused' ? plan.reason : null
  const note = agent === null ? null : ctrlNNote(agent.name, launch.fromAgent)
  const resumes = selected === null ? undefined : resumable.get(key(selected.path))
  const recent = folders.filter((project) => recency.has(key(project.path))).slice(0, RECENT)

  const selectedPath = selected?.path ?? null
  useEffect(() => {
    if (selectedPath !== null) onShowing([selectedPath])
  }, [selectedPath, onShowing])

  // Focus moves in once it is placed - a hidden element refuses it - and onto
  // the folder, which is the first thing anybody changes.
  const placed = place !== null
  useEffect(() => {
    if (placed) document.getElementById(`${ids}-folder`)?.focus({ preventScroll: true })
  }, [placed, ids])

  const start = (resume: HistorySession | null): void => {
    if (busy || selected === null || (refused !== null && resume === null)) return
    const chosen = resume === null ? launch : resolve(resume)
    onStart({
      project: selected,
      profileId: chosen.profile?.id ?? null,
      permissionMode: chosen.mode,
      resume,
      beside: false,
      agent: agent?.name ?? null,
      // The host reopens a conversation with the backend it is given: the one that ran it.
      backend: resume === null ? launchedOn.id : (chosen.backend ?? resume.backend ?? CLAUDE_CODE_BACKEND),
      chosen: { model: chosen.model, effort: chosen.effort }
    })
  }

  /** A Recent row's launch: No agent, the folder's profile, and that profile's backend or the default. */
  const recentLaunch = (project: Project): { profile: Profile | null; backend: { id: string; name: string } } => {
    const its = profileFor(project.path, profiles)
    const resolved = resolveLaunch({ agent: null, installed, profiles, folderProfile: its, touched: {}, defaultBackend })
    return { profile: its, backend: onBackend(resolved.backend) }
  }

  const startRecent = (project: Project): void => {
    if (busy) return
    const { profile: its, backend } = recentLaunch(project)
    onStart({
      project,
      profileId: its?.id ?? null,
      permissionMode: its?.permissionMode ?? null,
      resume: null,
      beside: false,
      backend: backend.id
    })
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    // A list this opened has had the key already.
    if (event.defaultPrevented) return
    const target = event.target as HTMLElement
    const select = target.closest('select')
    if (select !== null && isOpen(select)) return
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      dismiss()
      return
    }
    if (
      event.key === 'Enter' &&
      !event.altKey &&
      !event.shiftKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      target.tagName !== 'BUTTON'
    ) {
      event.preventDefault()
      start(null)
    }
  }

  // Focus leaving for somewhere else closes it, as a press elsewhere does. A
  // list it opened is portalled outside it and still counts as inside, and
  // the `+` is where `dismiss` itself sends the focus.
  const onBlur = (event: FocusEvent<HTMLDivElement>): void => {
    const next = event.relatedTarget
    if (!(next instanceof Element)) return
    if (popupRef.current?.contains(next) || next.closest('[data-menu]') !== null) return
    if (anchorRef.current?.contains(next)) return
    onDismiss()
  }

  const sentence =
    selected === null || refused !== null
      ? null
      : launchSentence({
          cwd: selected.path,
          home,
          profile,
          permissionMode: mode,
          resume: null,
          model,
          effort,
          agent,
          rules: 'named',
          worktree: plan?.kind === 'made' ? plan : null,
          command: launch.command,
          backend: launchedOn
        })
  const KindIcon = selected === null ? null : PROJECT_KIND_ICON[selected.kind]

  return createPortal(
    <div
      ref={popupRef}
      role="dialog"
      aria-label="New session"
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onBlur={onBlur}
      data-new-session-popover
      style={{
        left: place?.left ?? 0,
        top: place?.top ?? 0,
        // Measured where it lands, then shown.
        visibility: place === null ? 'hidden' : undefined
      }}
      className="fixed z-50 w-[340px] rounded-well border border-border-strong bg-surface-raised p-3.5 text-fg outline-none"
    >
      <div className="mb-3 flex items-center">
        <span className="text-[13px] font-medium">New session</span>
        {hostName !== undefined && (
          <span data-popover-host className="ml-1.5 truncate text-[12px] text-fg-subtle">
            on <span className="font-mono">{hostName}</span>
          </span>
        )}
        <span className="flex-1" />
        <span
          title="Open New session"
          className="rounded-xs border border-border px-[5px] font-mono text-[10.5px] leading-4 text-fg-subtle"
        >
          {shortcutLabel('N', { separator: ' ' })}
        </span>
      </div>

      {selected === null ? (
        <p className="mb-3 text-[12px] text-fg-muted">No folders yet. Add one to scan from the sidebar.</p>
      ) : (
        <>
          <label htmlFor={`${ids}-folder`} className={cn(CAPS, 'mb-[5px] block')}>
            Folder
          </label>
          <Picker
            id={`${ids}-folder`}
            icon={KindIcon === null ? undefined : <KindIcon width={13} height={13} className="text-fg-muted" />}
            value={selected.path}
            onChange={setChosenPath}
            className="mb-2.5"
          >
            {folders.map((project) => (
              <option key={project.path} value={project.path}>
                {(shared.get(key(project.name)) ?? 0) > 1
                  ? `${project.name} (${homePath(project.path, home)})`
                  : project.name}
              </option>
            ))}
          </Picker>

          <label htmlFor={`${ids}-agent`} className={cn(CAPS, 'mb-[5px] block')}>
            Role
          </label>
          <AgentPicker
            id={`${ids}-agent`}
            value={agent?.name ?? null}
            options={agentOptions(agents, place_)}
            onChange={setChosenAgent}
            className="mb-2.5"
          />

          {launch.backends.length > 1 && (
            <>
              <label htmlFor={`${ids}-backend`} className={cn(CAPS, 'mb-[5px] block')}>
                Program
              </label>
              <BackendPicker
                id={`${ids}-backend`}
                value={launch.backend}
                backends={launch.backends}
                onChange={setChosenBackend}
                className="mb-2.5"
              />
            </>
          )}

          {launch.command === null && (
            <>
              <label htmlFor={`${ids}-profile`} className={cn(CAPS, 'mb-[5px] block')}>
                Profile
              </label>
              <Picker
                id={`${ids}-profile`}
                icon={<LayersIcon width={13} height={13} className="text-fg-muted" />}
                value={profile === null ? '' : String(profile.id)}
                onChange={(value) => setChosenProfile({ id: value === '' ? null : Number(value) })}
                className="mb-2.5"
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

          <div className="mb-3 flex flex-col gap-2">
            {sentence !== null && <LaunchSentence parts={sentence} />}
            {refused !== null && (
              <p data-launch-refused role="alert" className="text-[11.5px] leading-[1.55] text-danger">
                {refused}
              </p>
            )}
            {sandboxLine !== null && (
              <p data-sandbox-note className="-mt-1 text-[10.5px] leading-[1.5] text-fg-subtle">
                {sandboxLine}
              </p>
            )}
            {launch.command !== null && agent !== null && (
              <p data-plain-tab className="-mt-1 text-[10.5px] leading-[1.5] text-fg-subtle">
                {PLAIN_TAB_NOTE}
              </p>
            )}
            {note !== null && refused === null && (
              <p data-agent-note className="-mt-1 text-[10.5px] leading-[1.5] text-fg-subtle">
                {note}
              </p>
            )}
            <RunningHere sessions={liveSessionsIn(live, selected.path)} />
            {error !== null && (
              <p role="alert" className="text-[11.5px] leading-[1.55] text-danger">
                {error}
              </p>
            )}
          </div>
        </>
      )}

      <div className="flex items-center gap-2">
        <button
          ref={resumeRef}
          type="button"
          aria-haspopup="menu"
          aria-expanded={resumeAt !== null}
          disabled={busy || resumes === undefined || resumes.length === 0}
          title={
            selected === null
              ? undefined
              : resumes === undefined
                ? `Reading the conversations in ${selected.name}…`
                : resumes.length === 0
                  ? `No conversations to resume in ${selected.name}.`
                  : undefined
          }
          onClick={(event) =>
            setResumeAt(resumeAt === null ? { below: event.currentTarget.getBoundingClientRect() } : null)
          }
          className={cn(
            BUTTON,
            'border-border-strong px-3 text-fg hover:bg-hover disabled:hover:bg-transparent',
            resumeAt !== null && 'bg-hover'
          )}
        >
          Resume…
        </button>
        <span className="flex-1" />
        <button
          type="button"
          disabled={busy || selected === null || refused !== null}
          onClick={() => start(null)}
          className={cn(
            BUTTON,
            'border-accent px-3.5 font-medium text-accent-text hover:bg-accent-soft disabled:hover:bg-transparent'
          )}
        >
          {busy ? 'Starting…' : 'Start session'}
        </button>
      </div>

      {recent.length > 0 && (
        <>
          <div aria-hidden className="island-rule mt-3.5 mb-2.5" />
          <div id={`${ids}-recent`} className={cn(CAPS, 'mb-1')}>
            Recent
          </div>
          {/* Pulled out by its own padding, so the names line up under the
              label and the fill under the pointer reaches past them. */}
          <ul aria-labelledby={`${ids}-recent`} className="-mx-1.5">
            {recent.map((project) => {
              const { profile: its, backend } = recentLaunch(project)
              const sentenceText = launchSentence({
                cwd: project.path,
                home,
                profile: its,
                permissionMode: its?.permissionMode ?? null,
                resume: null,
                backend
              })
                .map((part) => part.text)
                .join('')
              return (
                <li key={project.path}>
                  <button
                    type="button"
                    disabled={busy}
                    title={sentenceText}
                    onClick={() => startRecent(project)}
                    className="flex h-7 w-full items-center gap-2 rounded-raised px-1.5 text-left text-[12.5px] transition-colors hover:bg-hover disabled:cursor-default disabled:opacity-50"
                  >
                    <span className="min-w-0 truncate text-fg">{project.name}</span>
                    {its !== null && (
                      <span className="min-w-0 truncate text-[11.5px] text-fg-subtle">{its.name}</span>
                    )}
                    <span className="flex-1" />
                    <span className="shrink-0 text-[11px] text-fg-subtle tabular-nums">
                      {formatAge(recency.get(key(project.path)) ?? now, now)}
                    </span>
                  </button>
                </li>
              )
            })}
          </ul>
        </>
      )}

      {resumeAt !== null && resumes !== undefined && (
        <Menu
          label="Resume a conversation"
          at={resumeAt}
          anchorRef={resumeRef}
          entries={resumes.map((session) => ({
            kind: 'item' as const,
            id: session.sessionId,
            label: historyTitle(session),
            icon: <HistoryIcon width={13} height={13} />,
            hint: formatAge(session.lastAt, now)
          }))}
          onSelect={(id) => {
            const session = resumes.find((candidate) => candidate.sessionId === id)
            if (session !== undefined) start(session)
          }}
          onDismiss={() => setResumeAt(null)}
        />
      )}
    </div>,
    document.body
  )
}
