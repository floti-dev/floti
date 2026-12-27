import { useId, useState, type JSX, type ReactNode } from 'react'
import { cn } from '../../../lib/cn'
import { commandTone } from '../../../lib/sessionstate'
import { Button } from '../../Button'
import { IconButton } from '../../IconButton'
import { AgentIcon, CaretIcon, CommandChildIcon, DocIcon, ExternalIcon, ServerIcon, SplitIcon } from '../../icons'
import { rowFill } from '../../ListRow'
import { CapsuleRow, FinishedRow, QuietRow } from '../../panels/CapsuleRow'
import { StateMark } from '../../StateMark'
import { useChatWorld, useOpened } from '../context'
import { TodoList } from '../TodoList'
import { childRows, isRunning, itemState, itemWords, type SideActs, type SideHolds, type SideKind, type SideRun } from './sections'

/** How many changed files are listed at once. */
const FILES = 12

export interface SideProps {
  holds: SideHolds
  acts: SideActs
}

interface AsksProps extends SideProps {
  /** Whether the first that can be answered has the window's one main button. */
  main: boolean
}

/** The child sessions and commands that wait on the user, each with its answers. */
export function SideAsks({ holds: { asks }, acts, main }: AsksProps): JSX.Element {
  const { actions } = useChatWorld()
  const first = asks.find(({ request }) => request !== null && request.answers.length > 0)
  return (
    <ul aria-label="Child sessions that need you" className="@container m-0 flex list-none flex-col gap-1.5 p-0">
      {asks.map((ask) => (
        <CapsuleRow key={ask.id} capsule={ask} main={main && ask === first} onOpen={actions.onOpenChild} onAnswer={acts.onAnswer} />
      ))}
    </ul>
  )
}

interface SessionSideProps extends AsksProps {
  sections: readonly SideKind[]
  /** The session's own request, or null while it has none. */
  request: ReactNode
  onHide: () => void
}

/** What a session has beside its chat, where the chat is wide enough for both (DESIGN.md 5e). */
export function SessionSide({ sections, holds, acts, main, request, onHide }: SessionSideProps): JSX.Element {
  return (
    <aside aria-label="Beside the chat" data-chat-side className="relative w-[clamp(320px,29%,456px)] shrink-0 overflow-y-auto border-l border-border bg-canvas text-fg">
      <IconButton label="Hide side" size="sm" className="absolute top-3 right-3 z-1" onClick={onHide}>
        <SplitIcon width={16} height={16} />
      </IconButton>
      <div className="flex flex-col divide-y divide-border *:px-4 *:py-4">
        {(request !== null || holds.asks.length > 0) && (
          <section aria-label="Needs you">
            <h3 className="m-0 flex h-7 items-center px-1.5 text-heading">Needs you</h3>
            <div className="mt-1.5 flex flex-col gap-1.5">
              {request}
              {holds.asks.length > 0 && <SideAsks holds={holds} acts={acts} main={main && request === null} />}
            </div>
          </section>
        )}
        {sections.map((kind, index) => (
          <Section key={kind} kind={kind} holds={holds} acts={acts} first={index === 0 && request === null && holds.asks.length === 0} />
        ))}
      </div>
    </aside>
  )
}

const TITLES: Record<Exclude<SideKind, 'pages'>, string> = { todos: 'To-do', files: 'Changed files', runs: 'Running', children: 'Child sessions' }

function titleOf(kind: SideKind, { artifacts, pages, panels }: SideHolds): string {
  if (kind !== 'pages') return TITLES[kind]
  if (pages.length === 0 && panels.length === 0) return 'Artifacts'
  if (artifacts.length === 0) return panels.length === 0 ? 'Pages' : 'Pages and panels'
  return 'Artifacts and pages'
}

/** What stands after a section's title: how many, where all of them are known. */
function countOf(kind: SideKind, holds: SideHolds): string | null {
  switch (kind) {
    case 'todos':
      return itemWords(kind, holds)
    case 'files':
      return holds.allFiles ? String(holds.files.length) : null
    case 'pages':
      return String(holds.artifacts.length + holds.pages.length + holds.panels.length)
    case 'runs':
      return String(holds.runs.filter(isRunning).length || '') || null
    case 'children':
      return String(holds.children.length)
  }
}

interface SectionProps extends SideProps {
  kind: SideKind
  /** It is beside the button that hides the side. */
  first: boolean
}

function Section({ kind, holds, acts, first }: SectionProps): JSX.Element {
  const [folded, setFolded] = useOpened(`side folded ${kind}`)
  const body = useId()
  const title = titleOf(kind, holds)
  const count = countOf(kind, holds)
  return (
    <section aria-label={title}>
      <h3 className={cn('m-0 flex', first && 'mr-9')}>
        <button
          type="button"
          aria-expanded={!folded}
          aria-controls={body}
          onClick={({ currentTarget }) => setFolded(!folded, currentTarget)}
          className={cn('flex h-7 w-full min-w-0 items-center gap-2 rounded-small px-1.5 text-left', rowFill())}
        >
          <CaretIcon width={11} height={11} className={cn('shrink-0 text-fg-muted', !folded && 'rotate-90')} />
          <span className="truncate text-heading">{title}</span>
          {count !== null && <span className="shrink-0 text-secondary text-fg-muted tabular-nums">{count}</span>}
          {kind === 'files' && holds.allFiles && (
            <span className="ml-auto flex">
              <Lines {...sumOf(holds.files)} />
            </span>
          )}
        </button>
      </h3>
      <div id={body} hidden={folded} className="mt-1">
        {!folded && <SideList kind={kind} holds={holds} acts={acts} />}
      </div>
    </section>
  )
}

const sumOf = (files: SideHolds['files']): { added: number; removed: number } =>
  files.reduce((sum, { added, removed }) => ({ added: sum.added + added, removed: sum.removed + removed }), { added: 0, removed: 0 })

const LIST = '@container flex list-none flex-col gap-px p-0'
/** The same for a capsule's rows, which stand further in: their marks are under each other in every section. */
const CAPSULES = cn(LIST, '-mx-1.5')

/** Everything of one section, a line each. */
export function SideList({ kind, holds, acts }: SideProps & { kind: SideKind }): JSX.Element {
  switch (kind) {
    case 'todos':
      return (
        <div className="px-1.5 text-secondary">
          <TodoList todos={holds.todos} />
        </div>
      )
    case 'files':
      return <FileRows files={holds.files} />
    case 'pages':
      return (
        <ul className={CAPSULES}>
          {holds.artifacts.map(({ id, title, version, isPublic, open }) => (
            <li key={`artifact:${id}`}>
              <QuietRow
                name={title}
                icon={{ kind: 'artifact' }}
                what={`Version ${String(version)}`}
                said={['artifact', `version ${String(version)}`, isPublic ? 'public' : '']}
                isPublic={isPublic}
                open={open}
                onOpen={() => acts.onOpenArtifact(id)}
              />
            </li>
          ))}
          {holds.pages.map(({ page, name, site, picture, open }) => (
            <li key={`page:${String(page)}`}>
              <QuietRow name={name} icon={{ kind: 'page', picture }} what={site} said={['web page', site]} open={open} onOpen={() => acts.onOpenPage(page)} />
            </li>
          ))}
          {holds.panels.map(({ panel, name, icon, what, isPublic }) => (
            <li key={`panel:${panel}`}>
              <QuietRow name={name} icon={icon} what={what} said={[what, isPublic === true ? 'public' : '']} isPublic={isPublic} onOpen={() => acts.onOpenPanel(panel)} />
            </li>
          ))}
        </ul>
      )
    case 'runs':
      return (
        <ul className={LIST}>
          {holds.runs.map((run) => (
            <RunRow key={run.key} run={run} acts={acts} />
          ))}
        </ul>
      )
    case 'children':
      return <ChildRows holds={holds} acts={acts} />
  }
}

const ROW = 'flex min-h-line w-full min-w-0 items-center gap-2.5 rounded-raised px-1.5 text-left text-control transition-colors'

/** The lines added and removed, each in its own column down the list, and none at all left out. */
function Lines({ added, removed }: { added: number; removed: number }): JSX.Element {
  return (
    <span className="flex shrink-0 gap-1.5 text-right text-meta tabular-nums">
      <span className="text-success">{added > 0 && `+${String(added)}`}</span>
      <span className="min-w-7 text-danger">{removed > 0 && `−${String(removed)}`}</span>
    </span>
  )
}

function FileRows({ files }: { files: SideHolds['files'] }): JSX.Element {
  const { actions } = useChatWorld()
  const [all, setAll] = useOpened('side files')
  const more = files.length - FILES
  return (
    <>
      <ul className={LIST}>
        {(all ? files : files.slice(0, FILES)).map(({ path, added, removed, deleted, open }) => {
          const cut = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1
          const inside = (
            <>
              <DocIcon width={16} height={16} className="shrink-0 text-fg-muted" />
              <span className={cn('flex min-w-0 font-mono text-code', deleted && 'text-fg-muted line-through')}>
                <span className="truncate text-fg-muted">{path.slice(0, cut)}</span>
                <span className="max-w-full shrink-0 truncate">{path.slice(cut)}</span>
              </span>
              <span className="ml-auto flex shrink-0 items-center gap-2.5 text-meta text-fg-muted">
                {deleted ? 'Deleted' : open && 'Open'}
                <Lines added={added} removed={removed} />
              </span>
            </>
          )
          return (
            <li key={path}>
              {deleted ? (
                <div title={path} className={ROW}>
                  {inside}
                </div>
              ) : (
                <button
                  type="button"
                  title={path}
                  aria-label={[path, open && 'open', `${String(added)} added, ${String(removed)} removed`].filter(Boolean).join(', ')}
                  onClick={() => actions.onOpenFile(path, null)}
                  className={cn(ROW, rowFill())}
                >
                  {inside}
                </button>
              )}
            </li>
          )
        })}
      </ul>
      {!all && more > 0 && (
        <Button kind="quiet" size="xs" className="mt-1" onClick={({ currentTarget }) => setAll(true, currentTarget)}>
          Show {more} more
        </Button>
      )}
    </>
  )
}

const RUN_ICON = { command: CommandChildIcon, agent: AgentIcon, server: ServerIcon } as const

function RunRow({ run: { name, isLine, kind, state, says, age, port, child, open }, acts }: { run: SideRun; acts: SideActs }): JSX.Element {
  const { actions } = useChatWorld()
  const Icon = RUN_ICON[kind]
  const inside = (
    <>
      <Icon width={16} height={16} className={cn('shrink-0', commandTone(state === 'lost' ? null : state))} />
      <span className={cn('min-w-0 truncate', isLine && 'font-mono text-code')}>{name}</span>
      {says !== null && <span className={cn('shrink-0 text-secondary', state === 'failed' ? 'text-danger' : 'text-fg-muted')}>{says}</span>}
      <span className="ml-auto shrink-0 text-meta text-fg-muted tabular-nums">{open ? 'Open' : age}</span>
    </>
  )
  return (
    <li className="flex min-w-0 items-center gap-1">
      {child === null ? (
        <div title={name} className={cn(ROW, 'flex-1')}>
          {inside}
        </div>
      ) : (
        <button
          type="button"
          title={name}
          aria-label={[name, says ?? 'running', open && 'open', age].filter(Boolean).join(', ')}
          onClick={() => actions.onOpenChild(child)}
          className={cn(ROW, 'flex-1', rowFill())}
        >
          {inside}
        </button>
      )}
      {port !== null && (
        <Button
          kind="quiet"
          size="xs"
          aria-label={`Open localhost:${String(port.port)}`}
          className="font-mono text-meta"
          onClick={() => acts.onOpenPort(port.session, port.port)}
        >
          localhost:{port.port}
          <ExternalIcon width={12} height={12} />
        </Button>
      )}
    </li>
  )
}

function ChildRows({ holds, acts }: SideProps): JSX.Element {
  const { actions } = useChatWorld()
  const [open, setOpen] = useState(false)
  const { rows, finished } = childRows(holds.children)
  const draw = (child: SideHolds['children'][number]): JSX.Element => (
    <CapsuleRow key={child.id} capsule={child} main={false} onOpen={actions.onOpenChild} onAnswer={acts.onAnswer} />
  )
  return (
    <ul className={CAPSULES}>
      {rows.map(draw)}
      {finished.length > 0 && (
        <li>
          <FinishedRow count={finished.length} open={open} onPress={() => setOpen(!open)} />
        </li>
      )}
      {open && finished.map(draw)}
    </ul>
  )
}

interface SideLineProps extends SideProps {
  sections: readonly SideKind[]
  /** Brings the side back, or null where there is no room for it. */
  onShow: (() => void) | null
}

/** The side as one line over the message box. An item opens its list over the line, which stays where it is. */
export function SideLine({ sections, holds, acts, onShow }: SideLineProps): JSX.Element {
  const [chosen, setChosen] = useState<SideKind | null>(null)
  const open = chosen !== null && sections.includes(chosen) ? chosen : null
  const body = useId()
  return (
    <div data-chat-line className="flex min-w-0 flex-col">
      {open !== null && (
        <section id={body} aria-label={titleOf(open, holds)} className="max-h-[40cqh] overflow-y-auto pb-1.5">
          <SideList kind={open} holds={holds} acts={acts} />
        </section>
      )}
      <div className="flex min-w-0 items-center">
        <div className="-mx-1.5 flex min-w-0 flex-1 flex-wrap items-center gap-x-0.5">
          {sections.map((kind) => {
            const state = itemState(kind, holds)
            const words = itemWords(kind, holds)
            return (
              <button
                key={kind}
                type="button"
                aria-expanded={kind === open}
                aria-controls={kind === open ? body : undefined}
                aria-label={[kind === 'todos' && 'To-do', words, state !== null && STATE_WORDS[state]].filter(Boolean).join(', ')}
                onClick={() => setChosen(kind === open ? null : kind)}
                className={cn(
                  'flex h-7 items-center gap-1.5 rounded-small px-2 text-secondary whitespace-nowrap text-fg-muted transition-colors hover:text-fg aria-expanded:bg-fill aria-expanded:text-fg',
                  rowFill()
                )}
              >
                {state !== null && <StateMark state={state} />}
                {words}
              </button>
            )
          })}
        </div>
        {onShow !== null && (
          <IconButton label="Show side" size="sm" className="self-end" onClick={onShow}>
            <SplitIcon width={16} height={16} />
          </IconButton>
        )}
      </div>
    </div>
  )
}

const STATE_WORDS = { waiting: 'needs you', failed: 'failed', busy: 'working' } as const
