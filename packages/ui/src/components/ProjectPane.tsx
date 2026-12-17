import { useRef, useState, type JSX, type ReactNode } from 'react'
import type { AgentWorktree, AgentWorktreeRemoval, Workspace, LiveSession, Project } from '@floti/core'
import type { BackendInventory, ClaudeInventory, InstalledBackend } from '@floti/core/types'
import { cn } from '../lib/cn'
import { showInFileManager } from '../lib/platform'
import type { PopupAnchor } from '../lib/popup'
import { GitChip } from './GitChip'
import { Menu, type MenuEntry } from './Menu'
import {
  BackendIcon,
  agentCliName,
  CaretIcon,
  DocIcon,
  CloseIcon,
  LayersIcon,
  SparkIcon,
  TerminalIcon,
  WarnIcon
} from './icons'

const KIND_LABEL = {
  workspace: 'Workspace',
  repo: 'Repo',
  folder: 'Folder'
} as const

/** DESIGN.md 2's caps label, named once because `Panel` renders it two ways. */
const LABEL = 'text-[9.5px] font-semibold tracking-[.08em] text-fg-subtle uppercase'

export interface ProjectPaneProps {
  project: Project
  /**
   * The workspace this pane is *about*, when the project is a workspace root.
   *
   * Only for its `template:`, which is provenance and lives in the manifest
   * rather than on the project row discovery builds. Absent for every other
   * kind of project, and for a workspace whose manifest names no template.
   */
  workspace?: Workspace | null | undefined
  /** Shows the folder in this PC's file manager; absent for a folder on another computer. */
  onReveal?: ((path: string) => void) | undefined
  /**
   * The host on another computer the folder is on, by name. Its path is that
   * host's, and everything started from here runs there. Absent for this PC.
   */
  host?: string | undefined
  /**
   * Starts a session with this project as the working directory, on the
   * agent CLI the host picks for a start that names none (its default).
   */
  onLaunch: (project: Project) => void
  /**
   * The agent CLIs installed on the folder's host, in the order the "+" menu
   * lists them (`sessionBackends`): first the one a start that names none
   * runs on, which the button names. With more than one, its chevron lists
   * each. Absent or empty while they are read, the button names none.
   */
  backends?: readonly InstalledBackend[] | undefined
  /** The chevron's pick: a session here on that agent CLI, by its backend id. */
  onLaunchOn?: ((project: Project, backend: string) => void) | undefined
  /** Shown in place of the button while a launch is in flight. */
  launching?: boolean | undefined
  /** Why the last launch failed, if it did. */
  launchError?: string | null | undefined
  /**
   * The live sessions whose working directory is this folder - Floti's own and
   * everybody else's.
   *
   * Reduced by the window with `liveSessionsIn`, which is `samePath`'s
   * comparison, so this list and the sidebar's grouping cannot disagree about
   * whether two paths are the same folder.
   */
  liveHere?: readonly LiveSession[] | undefined
  /** Opens the profile editor seeded with this project as the root. */
  onSaveAsProfile?: ((project: Project) => void) | undefined
  /**
   * Freezes this workspace's layout into a template.
   *
   * Passed **only for a workspace**, which is the only kind of project that has a
   * layout to freeze - a repo is somebody else's tree and a folder is not a
   * scaffold. A peer of "Save as profile" rather than a panel of its own: both
   * turn what is on screen into something reusable, neither touches the folder,
   * and the dialog that opens states everything it would copy before it copies
   * any of it.
   */
  onSaveAsTemplate?: ((project: Project) => void) | undefined
  /** Shows this project in the Files view. */
  onOpenFiles?: ((project: Project) => void) | undefined
  /**
   * Takes this folder out of the scan roots. Passed **only for a project whose
   * own path is a root**, which is the whole of what can be removed: a repo
   * found inside a scanned folder is not something Floti was told about, and
   * offering to remove it would be offering to remove its parent.
   *
   * Absent for every other project, so the panel below is absent too rather
   * than disabled - a control that is never usable on most of the panes it
   * appears on is a control that teaches people to ignore it.
   */
  onRemoveRoot?: ((project: Project) => void) | undefined
  /**
   * The checkouts the host made under this repository's `.floti/worktrees` for
   * its agents. Passed **only where sessions run in this PC's host**, and the
   * section is absent when the list is absent or empty: a project with no agent
   * worktrees has nothing to say about them.
   */
  agentWorktrees?: readonly AgentWorktree[] | undefined
  /**
   * Asks the host to remove one. The host answers with data either way: gone,
   * or the sentence saying why it stays, which the row shows.
   */
  onRemoveAgentWorktree?: ((worktree: AgentWorktree) => Promise<AgentWorktreeRemoval>) | undefined
}

/**
 * Everything discovery knows about one project, and the button that turns it
 * into a session.
 *
 * The inventory table is the argument for the button: it is the same count the
 * sidebar chips carry, laid out so the number that matters - how much this
 * project would contribute to a session - is readable rather than glanceable.
 *
 * The pane is also the project's **hub**. The Files view is a global entry
 * point in the sidebar and stays one - DESIGN.md 5b says why, and nothing here
 * changes it: a destination reachable only through a project pane would be a
 * destination a collapsed tree could hide. What the link here adds is the
 * *scope*. From the sidebar Files opens on whatever root it last had and the
 * user picks this project out of a list; from here it opens on it already. A
 * second route to a view that is still reachable without it is not the failure
 * that rule is about.
 */
export function ProjectPane({
  project,
  workspace = null,
  onReveal,
  onLaunch,
  backends = [],
  onLaunchOn,
  launching = false,
  launchError = null,
  liveHere,
  onSaveAsProfile,
  onSaveAsTemplate,
  onOpenFiles,
  onRemoveRoot,
  agentWorktrees,
  onRemoveAgentWorktree,
  host
}: ProjectPaneProps): JSX.Element {
  const { inventory } = project

  return (
    // On the pane's own surface (DESIGN.md 3): sections under faded rules.
    <div
      // The pane is on screen. Every other handle here hangs off a panel that a
      // project may not have, so a driver asking "did the pane paint" needs one
      // that does not depend on what the project turned out to be (`data-settings-pane`
      // is the same handle for the same reason).
      data-project-pane
      className="h-full overflow-y-auto"
    >
      <div className="px-6 py-5">
        <header className="flex items-baseline gap-3">
          <h1 className="shrink-0 truncate text-[21px] leading-tight font-medium tracking-tight text-fg">
            {project.name}
          </h1>
          {onReveal === undefined ? (
            <span data-project-path title={project.path} className="min-w-0 truncate font-mono text-[11px] text-fg-subtle">
              {project.path}
            </span>
          ) : (
            <button
              type="button"
              onClick={() => onReveal(project.path)}
              title={showInFileManager()}
              className="min-w-0 truncate text-left font-mono text-[11px] text-fg-subtle transition-colors hover:text-accent-text"
            >
              {project.path}
            </button>
          )}
          {host !== undefined && (
            <span data-project-host className="shrink-0 text-[11px] text-fg-subtle">
              on <span className="font-mono">{host}</span>
            </span>
          )}
          <span className="ml-auto shrink-0 self-center rounded-full border border-border-strong px-2.5 py-0.5 text-[10px] text-fg-muted">
            {KIND_LABEL[project.kind]}
          </span>
        </header>

        {/* The template this workspace was built from, and nothing more is made
            of it: it is a record of where the directory came from, not a
            relationship Floti maintains. Nothing re-applies a template and
            nothing compares against one - the workspace belongs to whoever works
            in it from the moment it exists. */}
        {workspace?.template && (
          <p className="mt-1.5 text-[11px] leading-[1.55] text-fg-subtle">
            Created from the{' '}
            <span data-workspace-template-name className="font-mono text-fg-muted">
              {workspace.template}
            </span>{' '}
            template.
          </p>
        )}

        <div className="mt-4 flex flex-wrap items-center gap-2.5">
<StartButton
            project={project}
            backends={backends}
            launching={launching}
            onLaunch={onLaunch}
            onLaunchOn={onLaunchOn}
          />
          {onSaveAsProfile && (
            <button
              type="button"
              onClick={() => onSaveAsProfile(project)}
              className={cn(
                'flex items-center gap-2 rounded-well border border-border-strong px-3.5 py-1.5',
                'text-[12px] text-fg transition-colors hover:bg-hover'
              )}
            >
              <LayersIcon width={14} height={14} className="text-accent" />
              Save as profile
            </button>
          )}
          {onSaveAsTemplate && (
            <button
              type="button"
              data-project-save-template
              onClick={() => onSaveAsTemplate(project)}
              title={`Save ${project.name} as a template`}
              className={cn(
                'flex items-center gap-2 rounded-well border border-border-strong px-3.5 py-1.5',
                'text-[12px] text-fg transition-colors hover:bg-hover'
              )}
            >
              <SparkIcon width={14} height={14} className="text-accent" />
              Save as template
            </button>
          )}
          <span className="text-[11px] text-fg-subtle">
            {`Runs ${backends[0]?.name ?? 'the default agent CLI'} with this folder as the working directory.`}
          </span>
          {/* Pushed to the far end, and a ghost rather than an outline: it goes
              somewhere, the two on the left do something. One more bordered
              control in the row would read as a toolbar and bury the launch
              button in it - the same call the title bar's settings button makes
              beside the theme toggle. It carries the sidebar's own icon, so the
              link and its destination are the same object. */}
          {onOpenFiles && (
            <span className="ml-auto flex shrink-0 items-center gap-1">
              <PaneLink
                mark="files"
                onClick={() => onOpenFiles(project)}
                title={`Show ${project.name} in the Files view`}
                icon={<DocIcon width={13} height={13} />}
              >
                Files
              </PaneLink>
            </span>
          )}
        </div>

        <AlreadyRunning sessions={liveHere ?? []} />

        {launchError !== null && (
          <p
            role="alert"
            className="mt-3 rounded-raised border border-danger/30 bg-danger/10 px-3 py-2 text-[12px] text-danger"
          >
            {launchError}
          </p>
        )}

        <div className="mt-6 grid gap-x-8 gap-y-6 sm:grid-cols-2">
          <Panel title="Git">
            {project.git ? (
              <div className="flex flex-col gap-2">
                <GitChip git={project.git} />
                <dl className="flex flex-wrap gap-x-7 gap-y-2 text-[11px]">
                  <Stat label="changed" value={project.git.dirty} />
                  <Stat label="ahead" value={project.git.ahead} />
                  <Stat label="behind" value={project.git.behind} />
                </dl>
              </div>
            ) : (
              <Muted>Not a git repository.</Muted>
            )}
          </Panel>

          <Panel title="Configuration">
            {inventory.backends === undefined || inventory.backends === null ? (
              <ClaudeShapeFlags hasClaudeDir={project.hasClaudeDir} inventory={inventory} />
            ) : inventory.backends.length === 0 ? (
              <Muted>No agent CLI keeps anything in this folder.</Muted>
            ) : (
              <div className="flex flex-col gap-3">
                {inventory.backends.map((kept) => (
                  <BackendFiles key={kept.backend} kept={kept} all={inventory.backends ?? []} />
                ))}
              </div>
            )}
          </Panel>
        </div>

        <Panel title="What sessions can use from this project" className="mt-6">
          <Contribution inventory={inventory} />
        </Panel>

        {agentWorktrees !== undefined && agentWorktrees.length > 0 && (
          <AgentWorktrees worktrees={agentWorktrees} onRemove={onRemoveAgentWorktree} />
        )}

        {onRemoveRoot && <ScannedFolder project={project} onRemove={onRemoveRoot} />}
      </div>
    </div>
  )
}

/**
 * The checkouts Floti made for this repository's agents, and a way to clear one.
 *
 * A worktree outlives its child because its branch holds the work, so they pile
 * up; this is where somebody looking at the repository sees them and tidies.
 *
 * **Remove asks nothing first.** Removing a clean worktree loses nothing: the
 * host takes the checkout away with git and keeps its `agent/<name>` branch, and
 * it refuses one with uncommitted changes or a running child. That refusal is the
 * protection, so it is said on the row where the press happened and the row
 * stays, rather than a confirmation in front of every press.
 */
function AgentWorktrees({
  worktrees,
  onRemove
}: {
  worktrees: readonly AgentWorktree[]
  onRemove: ((worktree: AgentWorktree) => Promise<AgentWorktreeRemoval>) | undefined
}): JSX.Element {
  const [removing, setRemoving] = useState<ReadonlySet<string>>(new Set())
  const [refusals, setRefusals] = useState<ReadonlyMap<string, string>>(new Map())

  const remove = async (worktree: AgentWorktree): Promise<void> => {
    if (onRemove === undefined) return
    setRemoving((current) => new Set(current).add(worktree.folder))
    setRefusals((current) => {
      const next = new Map(current)
      next.delete(worktree.folder)
      return next
    })
    let sentence: string | null
    try {
      const removal = await onRemove(worktree)
      sentence = removal.removed ? null : (removal.refusal ?? 'The host did not remove it.')
    } catch (err) {
      sentence = err instanceof Error ? err.message : String(err)
    }
    setRemoving((current) => {
      const next = new Set(current)
      next.delete(worktree.folder)
      return next
    })
    if (sentence !== null) {
      const refusal = sentence
      setRefusals((current) => new Map(current).set(worktree.folder, refusal))
    }
  }

  return (
    <Panel title="Agent worktrees" mark="agent-worktrees" className="mt-6">
      <ul className="flex flex-col">
        {worktrees.map((worktree) => (
          <AgentWorktreeRow
            key={worktree.folder}
            worktree={worktree}
            busy={removing.has(worktree.folder)}
            refusal={refusals.get(worktree.folder) ?? null}
            onRemove={onRemove === undefined ? undefined : () => void remove(worktree)}
          />
        ))}
      </ul>
    </Panel>
  )
}

function AgentWorktreeRow({
  worktree,
  busy,
  refusal,
  onRemove
}: {
  worktree: AgentWorktree
  busy: boolean
  refusal: string | null
  onRemove: (() => void) | undefined
}): JSX.Element {
  const { child } = worktree
  return (
    <li
      data-agent-worktree={worktree.name}
      className="border-t border-border py-2 first:border-t-0 first:pt-0"
    >
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
        <div className="flex min-w-0 grow basis-72 flex-col gap-0.5">
          <div className="flex min-w-0 items-baseline gap-2 font-mono text-[11.5px]">
            <span data-agent-worktree-name className="shrink-0 text-fg">
              {worktree.name}
            </span>
            <span data-agent-worktree-branch className="min-w-0 truncate text-fg-subtle">
              {worktree.branch ?? 'detached'}
            </span>
          </div>
          <div className="flex flex-wrap items-baseline gap-x-2 text-[11px] text-fg-subtle">
            {child === null ? (
              <span data-agent-worktree-child>No session worked here</span>
            ) : (
              <span data-agent-worktree-child>
                <span className="font-mono text-fg-muted">{child.name}</span>{' '}
                {child.running ? 'is running' : 'ended'}
              </span>
            )}
            {worktree.uncommitted === true && (
              <span data-agent-worktree-uncommitted className="text-warn">
                Uncommitted changes
              </span>
            )}
            {worktree.uncommitted === null && (
              <span data-agent-worktree-unchecked>Changes not checked</span>
            )}
          </div>
        </div>
        {onRemove !== undefined && (
          <button
            type="button"
            data-agent-worktree-remove={worktree.name}
            onClick={onRemove}
            disabled={busy}
            aria-label={`Remove the ${worktree.name} worktree`}
            title="Git removes the working folder and keeps the branch."
            className={cn(
              'shrink-0 rounded-well border border-border-strong px-3 py-1 text-[11.5px] text-fg-muted',
              'transition-colors',
              busy ? 'cursor-default opacity-60' : 'hover:bg-hover hover:text-fg active:bg-active'
            )}
          >
            {busy ? 'Removing…' : 'Remove'}
          </button>
        )}
      </div>
      {refusal !== null && (
        <p
          role="alert"
          data-agent-worktree-refusal
          className="mt-1.5 text-[11px] leading-[1.55] text-danger"
        >
          {refusal}
        </p>
      )}
    </li>
  )
}

/**
 * "A session is already running here", said before the button is pressed.
 *
 * This is the single highest-value thing the sessions surface produces, and it
 * is smaller than the pane it came with: one sentence, at the moment it
 * matters, naming what is already in this working tree. It is what stops two
 * agents editing one checkout at the same time - the failure that costs a
 * morning and that neither of them can see happening.
 *
 * Three decisions in it, and each would be easy to undo by accident.
 *
 * **It is a sentence beside the button, not a dialog in front of it.** DESIGN.md
 * 5's launch disclosure is explicit that such a sentence "is on screen *before*
 * the button is pressed", and that is the right shape here for a reason beyond
 * consistency: sharing a working tree is sometimes exactly what somebody means
 * to do - a second session to read while the first writes - and a confirmation
 * that has to be dismissed every time is a confirmation people learn to dismiss
 * without reading. A warning that is simply *true* on screen costs nothing to
 * ignore deliberately and cannot be clicked through by habit.
 *
 * **It names them, and it says which ones are not Floti's.** "A session is
 * running here" is not actionable; "cart work is running here, and one session
 * outside Floti" tells somebody whether the thing in the way is a tab they can
 * look at or a terminal they have to go and find. The second half is the whole
 * reason the listing behind it is machine-wide.
 *
 * **`warn`, never `danger`.** Nothing has gone wrong. This is the system's
 * attention tone doing what it does on the tab's own `waiting` dot: pulling
 * somebody back to a fact before they act on it.
 */
function AlreadyRunning({ sessions }: { sessions: readonly LiveSession[] }): JSX.Element | null {
  if (sessions.length === 0) return null

  const named = sessions.map((session) => session.name ?? `pid ${String(session.pid)}`)
  const outside = sessions.filter((session) => session.hostSessionId === null).length

  return (
    <p
      role="note"
      data-already-running={sessions.length}
      className={cn(
        'mt-3 flex items-start gap-2 rounded-raised border border-warn/30 bg-warn/10 px-3 py-2',
        'text-[11.5px] leading-[1.6] text-warn'
      )}
    >
      <WarnIcon width={13} height={13} className="mt-[2px] shrink-0" />
      <span className="min-w-0">
        {sessions.length === 1 ? 'A session is' : `${String(sessions.length)} sessions are`} already
        running in this folder: <span className="text-fg">{named.join(', ')}</span>.
        {outside > 0 && (
          <>
            {' '}
            {outside === sessions.length
              ? outside === 1
                ? 'It was not started by Floti, so it has no tab here.'
                : 'None of them was started by Floti, so they have no tabs here.'
              : outside === 1
                ? 'One of them was not started by Floti, so it has no tab here.'
                : `${String(outside)} of them were not started by Floti, so they have no tabs here.`}
          </>
        )}{' '}
        <span className="text-fg-muted">
          Both sessions could edit the same files.
        </span>
      </span>
    </p>
  )
}

function Panel({
  title,
  mark,
  children,
  className
}: {
  title: string
  /** `data-project-panel`, so a driver can scope a read to one panel. */
  mark?: string
  children: ReactNode
  className?: string | undefined
}): JSX.Element {
  return (
    // A section of the page under a faded rule, not a card: the pane is the
    // island (DESIGN.md 3), and a raised card per panel was a box inside it.
    <section
      {...(mark === undefined ? {} : { 'data-project-panel': mark })}
      className={cn('min-w-0', className)}
    >
      <div aria-hidden className="island-rule mb-4" />
      {/* A bare `h2`, not a flex row: a flex item does not wrap the way a block
          does, and the longest of these labels held a 300px docked pane wider
          than itself. */}
      <h2 className={cn('mb-2.5', LABEL)}>{title}</h2>
      {children}
    </section>
  )
}

/**
 * The panel for a folder that is one of Floti's scan roots, and its way out.
 *
 * The bug this answers was two bugs in one report: adding a folder listed its
 * subdirectories instead of itself, and *nothing anywhere could undo the add*.
 * The Settings pane could, and had been able to since first run landed - but a
 * list of roots in a settings page is not where somebody looking at a folder
 * they want gone goes looking, and a surface with no way back is a surface that
 * punishes trying it.
 *
 * It sits here rather than on the row for the reason DESIGN.md 5 gives: a row
 * carries no buttons, and everything else about the thing on it is one click
 * away on a pane with room to say it. This action needs that room - "remove"
 * over a folder is exactly the word somebody reads as *delete*, so the sentence
 * that says nothing on disk is touched has to be next to the button rather than
 * inside a tooltip, and it names what else goes with it, which for a folder of
 * repositories is every project underneath.
 *
 * `CloseIcon` for the same reason, matching the Settings pane's own remove: the
 * trash can is the glyph for destroying a thing, and this destroys nothing.
 */
function ScannedFolder({
  project,
  onRemove
}: {
  project: Project
  onRemove: (project: Project) => void
}): JSX.Element {
  return (
    <Panel title="Scanned folder" mark="scan-root" className="mt-6">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <button
          type="button"
          data-project-remove-root={project.path}
          onClick={() => onRemove(project)}
          aria-label={`Remove ${project.name} from Floti`}
          className={cn(
            // A secondary button that finds the danger tone under the pointer,
            // rather than a Danger button (DESIGN.md 4) resting in it. The tone
            // is a warning about what the click does, and what this one does is
            // reversible in two clicks and touches nothing outside Floti - a
            // control that shouts at rest would be overstating its own stakes.
            'flex shrink-0 items-center gap-2 rounded-well border border-border-strong px-3 py-1.5',
            'text-[12px] text-fg transition-colors',
            'hover:border-danger/45 hover:bg-danger/10 hover:text-danger active:bg-active'
          )}
        >
          <CloseIcon width={12} height={12} />
          Remove from Floti
        </button>
        {/* `basis-80` rather than `flex-1`, so the sentence takes its own line
            the moment the row cannot hold both. Left to flex-1 it kept its
            place beside the button and turned into a six-line column 180px
            wide - which is what a docked pane at 370px does to it. */}
        <p className="min-w-0 grow basis-80 text-[11px] leading-[1.55] text-fg-subtle">
          Floti scans this folder. Removing it hides this folder and the projects Floti found inside
          it from the launcher. <span className="text-fg-muted">Nothing on disk is deleted</span>
          , and adding it again brings them back.
        </p>
      </div>
    </Panel>
  )
}

/**
 * A link out of this pane and into another one, scoped to this project.
 *
 * A **secondary button** (DESIGN.md 4), the same shape as "Save as profile"
 * beside it. It was a ghost first, on the reasoning that four outlined controls
 * in one row read as a toolbar - and that was the wrong trade. Strip the
 * outline and what is left is two words that happen to sit at the end of a row
 * of prose, which is a different object from a ghost in the title bar, where
 * everything around it is a control too.
 *
 * The first version of this argument leaned on nothing in the app having a
 * pointer cursor. Everything clickable does now (DESIGN.md 4, "Affordance"),
 * and the call still goes the same way - the outline was carrying the shape,
 * not the cursor.
 *
 * What separates these from the two actions is the gap, not the weight: they
 * are pushed to the far end of the row, and the launch button keeps the only
 * accent outline on screen. Weight was being asked to carry a distinction that
 * position already carried, and it cost the affordance.
 */
function PaneLink({
  mark,
  onClick,
  title,
  icon,
  children
}: {
  /** `data-project-link`, so a driver can reach the link by where it goes. */
  mark: string
  onClick: () => void
  title: string
  icon: ReactNode
  children: ReactNode
}): JSX.Element {
  return (
    <button
      type="button"
      data-project-link={mark}
      onClick={onClick}
      title={title}
      className={cn(
        'flex items-center gap-2 rounded-well border border-border-strong px-3 py-1.5',
        'text-[12px] text-fg transition-colors hover:bg-hover active:bg-active'
      )}
    >
      <span className="text-accent">{icon}</span>
      {children}
    </button>
  )
}

function Stat({
  label,
  value,
  large = false
}: {
  label: string
  value: number
  large?: boolean | undefined
}): JSX.Element {
  return (
    <div>
      <dd
        className={cn(
          // Weight stops at 500: hierarchy is size and space, not boldness
          // (DESIGN.md "no heading weight past 500").
          'tabular-nums',
          large ? 'text-[21px] leading-tight font-medium' : 'text-[13px] font-medium',
          value === 0 ? 'text-fg-subtle' : 'text-fg'
        )}
      >
        {value}
      </dd>
      <dt className="text-[11px] text-fg-subtle">{label}</dt>
    </div>
  )
}

/**
 * The Configuration panel from a host before protocol 4.11, which says only
 * what the folder holds in Claude's shape and the shared one, not which
 * agent CLI keeps what.
 */
function ClaudeShapeFlags({
  hasClaudeDir,
  inventory
}: {
  hasClaudeDir: boolean
  inventory: ClaudeInventory
}): JSX.Element {
  return (
    <ul className="flex flex-col gap-1 text-[12px]">
      <Flag on={hasClaudeDir}>.claude/</Flag>
      <Flag on={inventory.claudeMd}>CLAUDE.md</Flag>
      {/* The shared shape is named only where it is there, so a folder in
          Claude's shape reads as it always has. */}
      {inventory.agentsDir === true && <Flag on>.agents/</Flag>}
      {inventory.agentsMd === true && <Flag on>AGENTS.md</Flag>}
      <Flag on={inventory.settings}>settings.json</Flag>
      <Flag on={inventory.hooks}>hooks/</Flag>
      <Flag on={inventory.mcp}>.mcp.json</Flag>
    </ul>
  )
}

/** An agent CLI's name with its mark, heading what the folder holds for it. */
function BackendHeading({ backend }: { backend: string }): JSX.Element {
  return (
    <div className="flex items-center gap-1.5 text-[11px] text-fg-muted">
      <BackendIcon backend={backend} width={12} height={12} />
      {agentCliName(backend)}
    </div>
  )
}

/**
 * One agent CLI's project files that the folder holds: only those there. A
 * file another CLI keeps too (`AGENTS.md` and `.agents/`, which Codex and
 * Antigravity both read) says which.
 */
function BackendFiles({
  kept,
  all
}: {
  kept: BackendInventory
  all: readonly BackendInventory[]
}): JSX.Element {
  const sharedWith = (file: string): string[] =>
    all
      .filter((other) => other.backend !== kept.backend && other.files.includes(file))
      .map((other) => agentCliName(other.backend))
  return (
    <div data-project-backend={kept.backend} className="flex flex-col gap-1">
      <BackendHeading backend={kept.backend} />
      <ul className="flex flex-col gap-1 text-[12px]">
        {kept.files.map((file) => {
          const others = sharedWith(file)
          return (
            <Flag key={file} on note={others.length > 0 ? `shared with ${others.join(', ')}` : undefined}>
              {file}
            </Flag>
          )
        })}
      </ul>
    </div>
  )
}

/**
 * What a session would be given from the project. Per agent CLI where the
 * host says what each keeps, each counting only what that CLI takes from a
 * project (Codex takes skills and no commands or subagents); the totals in
 * Claude's shape from a host before protocol 4.11.
 */
function Contribution({ inventory }: { inventory: ClaudeInventory }): JSX.Element {
  const kept = inventory.backends
  const groups: { backend: string | null; stats: [string, number][] }[] =
    kept === undefined || kept === null
      ? [
          {
            backend: null,
            stats: [
              ['skills', inventory.skills],
              ['agents', inventory.agents],
              ['commands', inventory.commands]
            ]
          }
        ]
      : kept.map((each) => ({
          backend: each.backend,
          stats: (
            [
              ['skills', each.skills],
              ['agents', each.agents],
              ['commands', each.commands]
            ] as const
          ).flatMap(([label, value]): [string, number][] => (value === null ? [] : [[label, value]]))
        }))
  const nothing = groups.every((group) => group.stats.every(([, value]) => value === 0))
  // The heading names the CLI only where more than one is counted: a folder
  // one CLI keeps reads as it always has.
  const named = groups.length > 1
  return (
    <>
      <div className="flex flex-col gap-4">
        {groups.map((group) => (
          <div
            key={group.backend ?? ''}
            {...(group.backend === null ? {} : { 'data-contribution-backend': group.backend })}
            className="flex flex-col gap-1.5"
          >
            {named && group.backend !== null && <BackendHeading backend={group.backend} />}
            {/* Clustered, not spread: a stat group reads as one phrase, and
                justifying three numbers across a wide card breaks it into three. */}
            <dl className="flex flex-wrap gap-x-11 gap-y-3">
              {group.stats.map(([label, value]) => (
                <Stat key={label} large label={label} value={value} />
              ))}
            </dl>
          </div>
        ))}
      </div>
      {nothing && (
        <Muted className={groups.length === 0 ? undefined : 'mt-3'}>
          There’s nothing here to load into another session.
        </Muted>
      )}
    </>
  )
}

function Flag({
  on,
  note,
  children
}: {
  on: boolean
  /** What else to say of it, after its name. */
  note?: string | undefined
  children: ReactNode
}): JSX.Element {
  return (
    <li className={cn('flex items-center gap-2', on ? 'text-fg' : 'text-fg-subtle')}>
      <span
        aria-hidden
        className={cn(
          'size-1.5 shrink-0 rounded-full',
          on ? 'bg-success' : 'bg-fg-subtle opacity-50'
        )}
      />
      <span className="font-mono text-[11px]">{children}</span>
      {note !== undefined && <span className="text-[11px] text-fg-subtle">{note}</span>}
      <span className="sr-only">{on ? 'present' : 'absent'}</span>
    </li>
  )
}

function Muted({
  children,
  className
}: {
  children: ReactNode
  className?: string | undefined
}): JSX.Element {
  return <p className={cn('text-[12px] text-fg-subtle', className)}>{children}</p>
}

/**
 * The page's Start: a split button. The main part starts a session on the
 * agent CLI a start that names none runs on, and names it ("Start Codex
 * here") with its mark; the chevron, drawn only while the host has more than
 * one installed, lists each with its mark and starts the one picked.
 */
function StartButton({
  project,
  backends,
  launching,
  onLaunch,
  onLaunchOn
}: {
  project: Project
  backends: readonly InstalledBackend[]
  launching: boolean
  onLaunch: (project: Project) => void
  onLaunchOn: ((project: Project, backend: string) => void) | undefined
}): JSX.Element {
  const [menu, setMenu] = useState<PopupAnchor | null>(null)
  const groupRef = useRef<HTMLDivElement | null>(null)
  const chevronRef = useRef<HTMLButtonElement | null>(null)
  const first = backends[0]
  const choosing = backends.length > 1 && onLaunchOn !== undefined
  // Outlined in the accent, never filled (DESIGN.md "no solid accent fills") -
  // the tint arrives on hover, not at rest.
  const part = cn(
    'flex items-center text-[12px] font-medium text-accent-text transition-colors',
    launching ? 'cursor-default opacity-60' : 'hover:bg-accent-soft active:bg-active'
  )
  return (
    <div ref={groupRef} data-start-session className="flex items-stretch rounded-well border border-accent">
      <button
        type="button"
        onClick={() => onLaunch(project)}
        disabled={launching}
        data-start-backend={first?.id}
        className={cn(part, 'gap-2 px-3.5 py-1.5', choosing ? 'rounded-l-[inherit]' : 'rounded-[inherit]')}
      >
        {first === undefined ? <TerminalIcon width={14} height={14} /> : <BackendIcon backend={first.id} width={14} height={14} />}
        {launching ? 'Starting…' : first === undefined ? 'Start session here' : `Start ${first.name} here`}
      </button>
      {choosing && (
        <>
          <span aria-hidden className="w-px bg-accent" />
          <button
            ref={chevronRef}
            type="button"
            aria-label="Start a session on another agent CLI"
            aria-haspopup="menu"
            aria-expanded={menu !== null}
            disabled={launching}
            data-start-choices
            onClick={() => {
              if (menu !== null) {
                setMenu(null)
                return
              }
              const rect = groupRef.current?.getBoundingClientRect()
              if (rect !== undefined) setMenu({ below: rect })
            }}
            className={cn(part, 'rounded-r-[inherit] px-2')}
          >
            <CaretIcon width={9} height={9} className="rotate-90" />
          </button>
        </>
      )}
      {menu !== null && choosing && (
        <Menu
          label="Start a session on"
          at={menu}
          anchorRef={chevronRef}
          entries={backends.map(
            (backend): MenuEntry => ({
              kind: 'item',
              id: backend.id,
              label: backend.name,
              icon: <BackendIcon backend={backend.id} width={13} height={13} />
            })
          )}
          onSelect={(id) => {
            setMenu(null)
            onLaunchOn?.(project, id)
          }}
          onDismiss={() => setMenu(null)}
        />
      )}
    </div>
  )
}
