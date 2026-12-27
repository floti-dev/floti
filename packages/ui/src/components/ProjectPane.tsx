import { useRef, useState, type JSX, type ReactNode } from 'react'
import type { AgentWorktree, AgentWorktreeRemoval, Workspace, LiveSession, Project } from '@floti/core'
import type { BackendInventory, ClaudeInventory, InstalledBackend } from '@floti/core/types'
import { cn } from '../lib/cn'
import { showInFileManager } from '../lib/platform'
import type { PopupAnchor } from '../lib/popup'
import { Button, buttonClass } from './Button'
import { GitChip } from './GitChip'
import { Menu, type MenuEntry } from './Menu'
import {
  BackendIcon,
  agentCliName,
  CaretIcon,
  FolderIcon,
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
   * The agent CLIs installed on the folder's host, in the order a
   * start offers them (`startOrder`): first the one a start that names none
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
  /** Opens this project's folder tree. */
  onOpenFiles?: ((project: Project) => void) | undefined
  /** Opens a terminal in this folder. */
  onOpenTerminal?: ((project: Project) => void) | undefined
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
  onOpenTerminal,
  onRemoveRoot,
  agentWorktrees,
  onRemoveAgentWorktree,
  host
}: ProjectPaneProps): JSX.Element {
  const { inventory } = project

  return (
    // On the pane's own ground (DESIGN.md 3): sections, each under a line.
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
          <h1 className="shrink-0 truncate text-page text-fg">
            {project.name}
          </h1>
          {onReveal === undefined ? (
            <span data-project-path title={project.path} className="min-w-0 truncate font-mono text-meta text-fg-subtle">
              {project.path}
            </span>
          ) : (
            <button
              type="button"
              onClick={() => onReveal(project.path)}
              title={showInFileManager()}
              className="min-w-0 truncate text-left font-mono text-meta text-fg-subtle transition-colors hover:text-fg"
            >
              {project.path}
            </button>
          )}
          {host !== undefined && (
            <span data-project-host className="shrink-0 text-meta text-fg-subtle">
              on <span className="font-mono">{host}</span>
            </span>
          )}
          <span className="ml-auto shrink-0 text-secondary text-fg-subtle">
            {KIND_LABEL[project.kind]}
          </span>
        </header>

        {/* The template this workspace was built from, and nothing more is made
            of it: it is a record of where the directory came from, not a
            relationship Floti maintains. Nothing re-applies a template and
            nothing compares against one - the workspace belongs to whoever works
            in it from the moment it exists. */}
        {workspace?.template && (
          <p className="mt-1.5 text-meta text-fg-subtle">
            Created from the{' '}
            <span data-workspace-template-name className="font-mono text-fg-muted">
              {workspace.template}
            </span>{' '}
            template.
          </p>
        )}

        <div className="mt-4 flex flex-wrap items-center gap-2">
          <StartButton
            project={project}
            backends={backends}
            launching={launching}
            onLaunch={onLaunch}
            onLaunchOn={onLaunchOn}
          />
          {onSaveAsProfile && (
            <Button icon={<LayersIcon width={16} height={16} />} onClick={() => onSaveAsProfile(project)}>
              Save as profile
            </Button>
          )}
          {onSaveAsTemplate && (
            <Button
              icon={<SparkIcon width={16} height={16} />}
              data-project-save-template
              onClick={() => onSaveAsTemplate(project)}
              title={`Save ${project.name} as a template`}
            >
              Save as template
            </Button>
          )}
          <span className="ml-1 text-meta text-fg-subtle">
            {`Runs ${backends[0]?.name ?? 'the default program'} in this folder.`}
          </span>
          {/* Pushed to the far end, and quiet: they open a panel of this
              folder, the ones on the left start or make something. */}
          <span className="ml-auto flex shrink-0 items-center gap-1">
            {onOpenTerminal && (
              <Button
                kind="quiet"
                icon={<TerminalIcon width={16} height={16} />}
                data-project-link="terminal"
                onClick={() => onOpenTerminal(project)}
                title={`Open a terminal in ${project.name}`}
              >
                Terminal
              </Button>
            )}
            {onOpenFiles && (
              <Button
                kind="quiet"
                icon={<FolderIcon width={16} height={16} />}
                data-project-link="files"
                onClick={() => onOpenFiles(project)}
                title={`Open the files of ${project.name}`}
              >
                Files
              </Button>
            )}
          </span>
        </div>

        <AlreadyRunning sessions={liveHere ?? []} />

        {launchError !== null && (
          <p
            role="alert"
            className="mt-3 rounded-field bg-danger/10 px-3 py-2 text-secondary text-danger"
          >
            {launchError}
          </p>
        )}

        <div className="mt-6 grid gap-x-8 gap-y-6 sm:grid-cols-2">
          <Panel title="Git">
            {project.git ? (
              <div className="flex flex-col gap-2">
                <GitChip git={project.git} />
                <dl className="flex flex-wrap gap-x-7 gap-y-2">
                  <Stat label="changed" value={project.git.dirty} />
                  <Stat label="ahead" value={project.git.ahead} />
                  <Stat label="behind" value={project.git.behind} />
                </dl>
              </div>
            ) : (
              <Muted>Not a Git repository</Muted>
            )}
          </Panel>

          <Panel title="Configuration">
            {inventory.backends === undefined || inventory.backends === null ? (
              <ClaudeShapeFlags hasClaudeDir={project.hasClaudeDir} inventory={inventory} />
            ) : inventory.backends.length === 0 ? (
              <Muted>No program has configuration here.</Muted>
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
          <div className="flex min-w-0 items-baseline gap-2 font-mono text-code">
            <span data-agent-worktree-name className="shrink-0 text-fg">
              {worktree.name}
            </span>
            <span data-agent-worktree-branch className="min-w-0 truncate text-fg-subtle">
              {worktree.branch ?? 'detached'}
            </span>
          </div>
          <div className="flex flex-wrap items-baseline gap-x-2 text-meta text-fg-subtle">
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
          <Button
            kind="quiet-danger"
            size="sm"
            data-agent-worktree-remove={worktree.name}
            onClick={onRemove}
            disabled={busy}
            aria-label={`Remove the ${worktree.name} worktree`}
            title="Git removes the working folder and keeps the branch."
          >
            {busy ? 'Removing…' : 'Remove'}
          </Button>
        )}
      </div>
      {refusal !== null && (
        <p
          role="alert"
          data-agent-worktree-refusal
          className="mt-1.5 text-meta text-danger"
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
 * outside Floti" tells somebody whether the thing in the way is a panel they can
 * look at or a terminal they have to go and find. The second half is the whole
 * reason the listing behind it is machine-wide.
 *
 * **`warn`, never `danger`.** Nothing has gone wrong. This is the system's
 * attention tone doing what it does on the panel's own `waiting` dot: pulling
 * somebody back to a fact before they act on it.
 */
function AlreadyRunning({ sessions }: { sessions: readonly LiveSession[] }): JSX.Element | null {
  if (sessions.length === 0) return null

  const named = sessions.map((session) => session.name ?? `pid ${String(session.pid)}`)

  return (
    <p
      role="note"
      data-already-running={sessions.length}
      className="mt-3 flex items-start gap-2 rounded-field bg-warn/10 px-3 py-2 text-secondary text-warn"
    >
      <WarnIcon width={14} height={14} className="mt-[2px] shrink-0" />
      <span className="min-w-0">
        Already running here: <span className="text-fg">{named.join(', ')}</span>.{' '}
        <span className="text-fg-muted">Another one could edit the same files.</span>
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
    // A section of the page under a line, not a card: the page stands on the
    // pane's own ground (DESIGN.md 3), and a card per panel is a box inside it.
    <section
      {...(mark === undefined ? {} : { 'data-project-panel': mark })}
      className={cn('min-w-0', className)}
    >
      <div aria-hidden className="island-rule mb-4" />
      {/* A bare `h2`, not a flex row: a flex item does not wrap the way a block
          does, and the longest of these labels held a 300px docked pane wider
          than itself. */}
      <h2 className="mb-2.5 text-heading text-fg">{title}</h2>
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
        {/* An ordinary button that finds the danger tone under the pointer,
            rather than a danger one (DESIGN.md 4) resting in it. The tone is a
            warning about what the click does, and what this one does is
            reversible in two clicks and touches nothing outside Floti. */}
        <Button
          icon={<CloseIcon width={14} height={14} />}
          data-project-remove-root={project.path}
          onClick={() => onRemove(project)}
          aria-label={`Remove ${project.name} from Floti`}
          className="hover:text-danger"
        >
          Remove from Floti
        </Button>
      </div>
    </Panel>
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
          'tabular-nums',
          large ? 'text-page' : 'text-strong',
          value === 0 ? 'text-fg-subtle' : 'text-fg'
        )}
      >
        {value}
      </dd>
      <dt className="text-meta text-fg-subtle">{label}</dt>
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
    <ul className="flex flex-col gap-1">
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
    <div className="flex items-center gap-1.5 text-secondary text-fg-muted">
      <BackendIcon backend={backend} width={14} height={14} />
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
      <ul className="flex flex-col gap-1">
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
              ['roles', inventory.agents],
              ['commands', inventory.commands]
            ]
          }
        ]
      : kept.map((each) => ({
          backend: each.backend,
          stats: (
            [
              ['skills', each.skills],
              ['roles', each.agents],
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
      <span className="font-mono text-meta">{children}</span>
      {note !== undefined && <span className="text-meta text-fg-subtle">{note}</span>}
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
  return <p className={cn('text-secondary text-fg-subtle', className)}>{children}</p>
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
  // The page's one main button (DESIGN.md 4). Its two parts are parted by the
  // ground showing between them.
  const part = buttonClass('main')
  return (
    <div ref={groupRef} data-start-session className="flex items-stretch gap-px">
      <button
        type="button"
        onClick={() => onLaunch(project)}
        disabled={launching}
        data-start-backend={first?.id}
        className={cn(part, choosing && 'rounded-r-none')}
      >
        {first === undefined ? <TerminalIcon width={16} height={16} /> : <BackendIcon backend={first.id} width={16} height={16} />}
        {launching ? 'Starting…' : first === undefined ? 'Start session here' : `Start ${first.name} here`}
      </button>
      {choosing && (
        <button
          ref={chevronRef}
          type="button"
          aria-label="Start a session on another program"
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
          className={cn(part, 'rounded-l-none px-2')}
        >
          <CaretIcon width={10} height={10} className="rotate-90" />
        </button>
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
