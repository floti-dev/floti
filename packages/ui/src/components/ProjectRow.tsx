import { useState, type JSX } from 'react'
import type { Project } from '@floti/core'
import type { InstalledBackend } from '@floti/core/types'
import { cn } from '../lib/cn'
import type { PopupAnchor } from '../lib/popup'
import { PROJECT_KIND_ICON } from '../lib/projectIcons'
import { ROW_SELECTED_GROUP } from '../lib/rows'
import { SESSION_STATE_LABEL, commandTone, type SessionState } from '../lib/sessionstate'
import { AgentTag } from './AgentTag'
import { IconButton } from './IconButton'
import { rowClass } from './ListRow'
import { Menu, type MenuEntry } from './Menu'
import { StateMark } from './StateMark'
import { agentCliName, BackendIcon, CaretIcon, CommandChildIcon, FolderIcon, PinIcon, TerminalIcon } from './icons'

/** The caret's column: 16px, so a row with nothing to expand keeps its icon in line. */
const CARET_PX = 16

export interface ProjectRowProps {
  project: Project
  selected: boolean
  onSelect: (project: Project) => void
  /** Pixels from the row's left edge to its caret - its depth in the tree. */
  indent: number
  /** Whether its sessions are showing. Null for a project with none to show. */
  expanded: boolean | null
  onToggle?: (() => void) | undefined
  /**
   * The most pressing state among its sessions, painted beside the name while
   * they are folded away - so a collapsed project still says one of them needs
   * you.
   */
  summary?: SessionState | null | undefined
  /** In the Pinned section rather than under its workspace. */
  pinned?: boolean | undefined
  /** Omitted, the row carries no star at all. */
  onTogglePin?: ((project: Project) => void) | undefined
  /**
   * The terminal button that starts a session here without opening the
   * project's page, on the agent CLI the host picks for a start that names
   * none (its default).
   */
  onLaunch?: ((project: Project) => void) | undefined
  /**
   * The agent CLIs installed on the project's host, the one a start that
   * names none runs on first (`sessionBackends`). With more than one, the
   * terminal button's right-click menu offers "Start <CLI>" for each.
   */
  launchBackends?: readonly InstalledBackend[] | undefined
  /** That menu's pick: a session here on that agent CLI, by its backend id. */
  onLaunchOn?: ((project: Project, backend: string) => void) | undefined
  /** A session is starting here right now. */
  launching?: boolean | undefined
}

/**
 * One line: caret, kind, name, branch.
 *
 * It used to be two, the git chip under the name, because a single line had to
 * choose between truncating the name and dropping the branch. The tree is now
 * where sessions live as much as projects, and two lines per project doubled
 * the distance between a project and the sessions nested under it. The branch
 * keeps the line's right-hand end and gives way first; the rest of what git
 * says is on the project's page.
 *
 * The row's own action is the whole row: it opens the project's page. The caret
 * is a second, smaller target for folding its sessions away, and two controls
 * appear under the pointer - a terminal to start a session here directly, and the
 * star. They take the branch's place while they show rather than pushing
 * anything, so the name never moves under the pointer.
 *
 * `title` is deliberately on the main button and on nothing else in the tree:
 * the drivers reach the first project row with `aside nav button[title]`, and
 * the caret, the terminal button, the star and every session row carry `aria-label`
 * instead so that selector stays a project.
 */
export function ProjectRow({
  project,
  selected,
  onSelect,
  indent,
  expanded,
  onToggle,
  summary,
  pinned = false,
  onTogglePin,
  onLaunch,
  launchBackends = [],
  onLaunchOn,
  launching = false
}: ProjectRowProps): JSX.Element {
  const [launchMenu, setLaunchMenu] = useState<PopupAnchor | null>(null)
  const choosing = launchBackends.length > 1 && onLaunchOn !== undefined
  const KindIcon = PROJECT_KIND_ICON[project.kind]
  const branch = project.git?.branch ?? null
  const hasActions = onLaunch !== undefined || onTogglePin !== undefined

  return (
    <div className="group relative">
      <button
        type="button"
        onClick={() => onSelect(project)}
        title={project.path}
        aria-current={selected ? 'true' : undefined}
        style={{ paddingLeft: indent + CARET_PX + 2 }}
        className={cn(
          'relative flex h-line w-full items-center gap-1.5 rounded-raised pr-2 text-left transition-colors',
          // `group-hover` rather than `hover`, so the tint follows the row and
          // not the button: the caret, the terminal button and the star sit outside it,
          // and a row that went flat while the pointer was on one of them
          // would read as several controls rather than one row.
          selected ? ROW_SELECTED_GROUP : 'group-hover:bg-fill-faint group-active:bg-fill'
        )}
      >
        <KindIcon width={14} height={14} className={cn('shrink-0', selected ? 'text-fg' : 'text-fg-muted')} />
        <span className="min-w-0 flex-1 truncate text-body text-fg">{project.name}</span>
        {expanded === false && summary !== null && summary !== undefined && (
          <span aria-hidden data-project-summary={summary} className="grid shrink-0 place-items-center">
            <StateMark state={summary} />
          </span>
        )}
        {(branch !== null || launching) && (
          <span
            className={cn(
              'max-w-[45%] min-w-0 shrink truncate font-mono text-[11px] text-fg-subtle',
              hasActions && 'group-hover:invisible group-focus-within:invisible'
            )}
          >
            {launching ? 'starting…' : branch}
          </span>
        )}
      </button>

      {expanded !== null && onToggle !== undefined && (
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={expanded}
          aria-label={`${expanded ? 'Fold' : 'Unfold'} the sessions in ${project.name}`}
          style={{ left: indent }}
          className="absolute top-1/2 grid size-4 -translate-y-1/2 place-items-center rounded-mark text-fg-subtle transition-colors hover:text-fg"
        >
          <CaretIcon
            width={10}
            height={10}
            className={cn('transition-transform', expanded && 'rotate-90')}
          />
        </button>
      )}

      {hasActions && (
        <div
          className={cn(
            'absolute top-1/2 right-1 flex -translate-y-1/2 items-center gap-0.5',
            'opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100'
          )}
        >
          {onLaunch !== undefined && (
            <IconButton
              size="xs"
              data-launch-project={project.path}
              label={`Start a session in ${project.name}`}
              // Only the project's own button has a hover text in the tree.
              title={null}
              aria-haspopup={choosing ? 'menu' : undefined}
              disabled={launching}
              onClick={() => onLaunch(project)}
              onContextMenu={(event) => {
                if (!choosing) return
                event.preventDefault()
                // The tree's own right-click menu is not this one.
                event.stopPropagation()
                setLaunchMenu({ x: event.clientX, y: event.clientY })
              }}
            >
              <TerminalIcon width={13} height={13} />
            </IconButton>
          )}
          {launchMenu !== null && choosing && (
            <Menu
              label={`Start a session in ${project.name}`}
              at={launchMenu}
              entries={launchBackends.map(
                (backend): MenuEntry => ({
                  kind: 'item',
                  id: backend.id,
                  label: `Start ${backend.name}`,
                  icon: <BackendIcon backend={backend.id} width={13} height={13} />
                })
              )}
              onSelect={(id) => {
                setLaunchMenu(null)
                onLaunchOn?.(project, id)
              }}
              onDismiss={() => setLaunchMenu(null)}
            />
          )}
          {onTogglePin !== undefined && (
            <PinButton
              pinned={pinned}
              name={project.name}
              path={project.path}
              onToggle={() => onTogglePin(project)}
            />
          )}
        </div>
      )}
    </div>
  )
}

/**
 * A pinned path discovery no longer finds.
 *
 * Kept rather than dropped, and said out loud rather than painted as an
 * ordinary row. A pin is a deliberate act and an unplugged drive is not a
 * decision to un-pin, so the entry survives; but the tree must never offer a
 * launch that cannot happen, so this is **not a button**. The one thing still
 * worth doing to it - taking the pin off - is the star, shown outright because
 * it is the row's only control.
 *
 * "folder gone" is History's word for the same fact, deliberately: a
 * session whose project directory has vanished wears that badge, and a second
 * vocabulary for one condition is how two surfaces come to disagree about it.
 */
export function MissingProjectRow({
  path,
  indent,
  onTogglePin
}: {
  path: string
  indent: number
  onTogglePin?: ((path: string) => void) | undefined
}): JSX.Element {
  return (
    <div
      className="group relative flex h-line w-full items-center gap-1.5 rounded-raised pr-8"
      style={{ paddingLeft: indent + CARET_PX + 2 }}
      title={path}
    >
      <FolderIcon width={14} height={14} className="shrink-0 text-off" />
      <span className="min-w-0 truncate text-body text-fg-muted">
        {baseName(path)}
      </span>
      <span className="shrink-0 text-meta text-fg-subtle">
        folder gone
      </span>

      {onTogglePin && (
        <span className="absolute top-1/2 right-1 -translate-y-1/2">
          <PinButton
            pinned={true}
            name={baseName(path)}
            path={path}
            onToggle={() => onTogglePin(path)}
          />
        </span>
      )}
    </div>
  )
}

export interface SessionRowProps {
  /** `session:12` for one of Floti's, `live:<backend>:<key>` (`liveSessionId`) for one somebody else started. */
  id: string
  label: string
  /** Null for a session outside Floti that has not said what it is doing. */
  state: SessionState | null
  /** The short word at the right: "needs you", "4m", "idle". */
  note: string
  /** How long it has waited on work of its own, "10m": after `note` where the name leaves room, and always in the row's label. */
  waited?: string | undefined
  /** Hover text - where it is running, and the CLI's own sentence if it is waiting. */
  hint: string
  /**
   * Not one of Floti's: a `claude` started in a terminal, or one its agent
   * runs in the background, in this folder. Its `note` says which.
   */
  outside: boolean
  /** In front of the focused pane, in front of the other one, or neither. */
  shown: 'focused' | 'visible' | null
  indent: number
  onOpen: (id: string) => void
  /**
   * The name of the session that started this one, on a child drawn at the top
   * level because that session has ended. Said beside the name.
   */
  parentName?: string | undefined
  /**
   * The agent a person started this session as: its agent tag follows the
   * name, and the row's accessible name says "started as the <agent> agent".
   */
  agent?: string | undefined
  /**
   * Whether the sessions this one started are showing. Null for a session that
   * started none, which then has no caret.
   */
  expanded?: boolean | null | undefined
  onToggle?: (() => void) | undefined
  /**
   * The most pressing state among the sessions it started, painted beside the
   * name while they are folded away - so a folded parent still says one of its
   * children needs you.
   */
  summary?: SessionState | null | undefined
  /**
   * A command a session ran as a child (a test run, a build) rather than an
   * agent: its mark is a terminal glyph where a session has its state dot, since
   * a command has no conversation to be busy or waiting in.
   */
  command?: boolean | undefined
  /**
   * A plain tab: a command line run as a session of its own, on no agent. It
   * wears the terminal glyph a command child does, and its accessible name
   * says it is a plain tab rather than a status it has none of.
   */
  plain?: boolean | undefined
  /**
   * The agent CLI running it, by the host's backend id: its brand mark
   * (`BackendIcon`) leads the name, and its name is in the hover text and the
   * accessible name. Absent where the host did not say.
   */
  backend?: string | undefined
  /**
   * How many of the sessions it started need you, counted after its
   * name so a parent says who needs you before anyone opens it.
   */
  needs?: number | undefined
  /**
   * The child's peek is open, opened from this row: the row keeps the hover
   * fill and says `aria-expanded` while it is.
   */
  peeking?: boolean | undefined
  /**
   * Pressing this row opens the child's peek: it has nowhere on screen here.
   * Only such a row says `aria-haspopup`; a child with a tab or a card here
   * brings that forward when pressed.
   */
  peeks?: boolean | undefined
}

/** How far a child's mark sits in from its parent's: one step. */
export const FAMILY_STEP_PX = 16

/** A fold caret's 16px target ends a pixel before the mark's column. */
const CARET_LEFT_PX = 17

/**
 * A live session, under the project it is running in.
 *
 * The mark is the tab's (`StateMark`), and the session in front of the focused
 * pane has the chosen fill, so the tree and the pane agree about which session
 * you are looking at. The one in front of the *other* pane gets the plain
 * fill, the same split the two panes' tab strips make.
 *
 * A session Floti did not start is listed too, muted and saying so, because it
 * holds a working tree exactly as hard as one of Floti's does - the reason the
 * sessions pane is machine-wide. It has no tab, so it opens that pane instead.
 *
 * A session another session started is drawn under that one, a step in, whatever
 * folder it runs in: the step says whose it is, with no line drawn. A session that started
 * others has a triangle caret before its dot to fold them away, as a project
 * has for its sessions; the most pressing state among them shows beside its
 * name while they are folded, and a count says how many need you. A
 * command a session ran as a child wears a terminal glyph where a session has
 * its dot. A child whose parent has ended stands on its own and says whose it was.
 */
export function SessionRow({
  id,
  label,
  state,
  note,
  waited,
  hint,
  outside,
  shown,
  indent,
  onOpen,
  parentName,
  agent,
  expanded = null,
  onToggle,
  summary,
  command = false,
  plain = false,
  backend,
  needs = 0,
  peeking = false,
  peeks = false
}: SessionRowProps): JSX.Element {
  const waiting = state === 'waiting'
  // Only a child with nowhere on screen here opens a peek when pressed.
  const peekable = peeks && shown === null && !outside
  const folds = expanded !== null && onToggle !== undefined
  const runsOn = backend === undefined ? undefined : agentCliName(backend)
  return (
    // The hover text sits on a wrapper because this button is inside the
    // tree's `nav`: a `title` on it would make it one of the rows the drivers'
    // `aside nav button[title]` means as "a project". The wrapper is also what
    // the caret is placed against, so the row's own button holds nothing but
    // the row.
    <div title={runsOn === undefined ? hint : `${hint}
Runs on ${runsOn}`} className="relative">
      <button
        type="button"
        data-session-row={id}
        aria-current={shown === 'focused' ? 'true' : undefined}
        aria-haspopup={peekable ? 'dialog' : undefined}
        aria-expanded={peekable ? peeking : undefined}
        aria-label={`${label}, ${state === null ? 'state unknown' : (command || plain) && note !== '' ? note : SESSION_STATE_LABEL[state]}${waited === undefined ? '' : ` ${waited}`}${runsOn === undefined ? '' : `, on ${runsOn}`}${agent === undefined ? '' : `, started as the ${agent} role`}${outside ? `, ${note === '' ? 'outside Floti' : note}` : ''}${parentName === undefined ? '' : `, started by ${parentName}`}${needs === 0 ? '' : `, ${String(needs)} of its sessions ${needs === 1 ? 'needs' : 'need'} you`}`}
        onClick={() => onOpen(id)}
        style={{ paddingLeft: indent }}
        className={cn(
          rowClass('line', shown === 'focused'),
          'group/row',
          (shown === 'visible' || peeking) && 'bg-fill-faint hover:bg-fill'
        )}
      >
        {command || plain ? (
          <span
            aria-hidden
            data-session-command={state ?? 'unknown'}
            data-session-plain={plain ? 'true' : undefined}
            // It stands where a session's program does, so its name starts where theirs do.
            className={cn('mr-px ml-5 grid size-3 shrink-0 place-items-center', commandTone(state), outside && 'opacity-70')}
          >
            <CommandChildIcon />
          </span>
        ) : (
          <span
            aria-hidden
            data-session-dot={state ?? 'unknown'}
            className={cn('grid shrink-0 place-items-center', outside && 'opacity-70')}
          >
            <StateMark state={state} />
          </span>
        )}
        {backend !== undefined && (
          <BackendIcon
            backend={backend}
            width={13}
            height={13}
            data-session-backend={backend}
            className={cn('shrink-0', shown === 'focused' || waiting ? 'text-fg' : 'text-fg-muted', outside && 'opacity-70')}
          />
        )}
        <span
          className={cn(
            'min-w-0 truncate',
            shown === 'focused' || waiting ? 'text-fg' : outside ? 'text-fg-muted' : 'text-soft group-hover/row:text-fg'
          )}
        >
          {label}
          {parentName !== undefined && (
            <span data-session-parent={parentName} className="text-fg-subtle">
              {` · from ${parentName}`}
            </span>
          )}
        </span>
        {agent !== undefined && <AgentTag name={agent} className="max-w-[96px]" />}
        {expanded === false && summary !== null && summary !== undefined && (
          <span aria-hidden data-family-summary={summary} className="grid shrink-0 place-items-center">
            <StateMark state={summary} />
          </span>
        )}
        {needs > 0 && (
          <span
            aria-hidden
            data-session-needs={needs}
            className="flex shrink-0 items-center gap-1 text-meta text-warn tabular-nums"
          >
            <StateMark state="waiting" />
            {needs}
          </span>
        )}
        {note !== '' && (
          <span
            className={cn(
              'ml-auto text-meta tabular-nums',
              // One line that gives way before the name does, down to its word:
              // the time then wraps to a second line, which is not seen.
              waited === undefined
                ? 'shrink-0'
                : 'flex h-[1lh] min-w-min shrink-[9999] flex-wrap justify-end gap-x-[3px] overflow-hidden whitespace-nowrap',
              waiting ? 'text-warn' : state === 'failed' || ((command || plain) && state === 'error') ? 'text-danger' : shown === 'focused' ? 'text-fg-muted' : 'text-fg-subtle'
            )}
          >
            {waited === undefined ? (
              note
            ) : (
              <>
                <span>{note}</span>
                <span data-session-waited>{waited}</span>
              </>
            )}
          </span>
        )}
      </button>

      {folds && (
        <button
          type="button"
          data-session-fold={id}
          onClick={onToggle}
          aria-expanded={expanded}
          aria-label={`${expanded ? 'Fold' : 'Unfold'} the sessions started by ${label}`}
          style={{ left: indent - CARET_LEFT_PX }}
          className="absolute top-1/2 grid size-4 -translate-y-1/2 place-items-center rounded-mark text-fg-subtle transition-colors hover:text-fg"
        >
          <CaretIcon width={10} height={10} className={cn('transition-transform', expanded === true && 'rotate-90')} />
        </button>
      )}
    </div>
  )
}

/**
 * The star, revealed by opacity and never by mounting it on a hover state.
 *
 * DESIGN.md states the rule this is the exception to: a row's own action stays
 * the row, and a control that changes *which list the row is in* is not the
 * row's action. Two things depend on the element being there the whole time:
 * keyboard focus can reach it (`focus-within` shows it), and nothing has to
 * guess its width.
 */
function PinButton({
  pinned,
  name,
  path,
  onToggle
}: {
  pinned: boolean
  name: string
  path: string
  onToggle: () => void
}): JSX.Element {
  return (
    <button
      type="button"
      data-pin-project={path}
      aria-label={pinned ? `Unpin ${name}` : `Pin ${name}`}
      onClick={onToggle}
      className={cn(
        'grid size-5 place-items-center rounded-small transition-colors hover:bg-fill hover:text-fg active:bg-fill-strong',
        pinned ? 'text-fg' : 'text-fg-subtle'
      )}
    >
      <PinIcon width={13} height={13} />
    </button>
  )
}

/**
 * The last segment of a path, for a project no scan can name.
 *
 * Both separators, because a value typed into the setting by hand is still a
 * value this has to render; the whole path is on the row's `title` either way.
 */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]+/).filter((part) => part !== '')
  return parts[parts.length - 1] ?? path
}
