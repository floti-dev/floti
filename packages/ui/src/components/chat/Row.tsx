import { Fragment, memo, useLayoutEffect, useRef, useState, useSyncExternalStore, type JSX, type ReactNode } from 'react'
import {
  answeredWhat,
  changedAt,
  CALLS,
  clip,
  countsSpoken,
  fileOf,
  glyphOf,
  OUTPUT,
  parse,
  pathOf,
  picturesOf,
  SAID,
  startedSays,
  take,
  THOUGHT,
  totalOf,
  unitsOf,
  verbOf,
  within,
  type Gap,
  type Row,
  type ToolBlock
} from '@floti/core/chat'
import type { FileEdit } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { formatMoment } from '../../lib/time'
import { ArtifactIcon, BackendIcon, CaretIcon, CheckIcon, CloseIcon, WorkflowIcon } from '../icons'
import { StateMark } from '../StateMark'
import { useChatWorld } from './context'
import { Counts, FileLink, Files } from './Diff'
import { Line } from './Line'
import { Markdown, TodoMark } from './Markdown'
import { More, useWhole } from './More'
import { Thumbs } from './Pictures'
import type { Reading } from './useReading'

interface RowProps {
  row: Row
  gap: Gap
  /** Whether the agent's name is over it. */
  named: boolean
  /** It is drawn from the start: it is where the reader is. */
  first: boolean
  watch: Reading['watch']
}

const GAPS: Record<RowProps['gap'], string> = { none: '', toAct: 'pt-2', fromAct: 'pt-2', apart: 'pt-[18px]' }

/** One row of the chat, drawn while it is near what is on show. */
export const RowSlot = memo(function RowSlot({ row, gap, named, first, watch }: RowProps): JSX.Element {
  const { place } = useChatWorld()
  const ref = useRef<HTMLDivElement>(null)
  // One that was never drawn has no height to hold its place with.
  const [drawn, setDrawn] = useState(() => first || place.heightOf(row.key) === undefined)
  useLayoutEffect(() => (ref.current === null ? undefined : watch(row.key, { element: ref.current, show: setDrawn })), [row.key, watch])
  return (
    <div ref={ref} data-row={row.key} data-drawn={drawn} style={drawn ? undefined : { height: place.heightOf(row.key) }} className={drawn ? GAPS[gap] : undefined}>
      {drawn && <RowView row={row} named={named} />}
    </div>
  )
})

function RowView({ row, named }: Pick<RowProps, 'row' | 'named'>): JSX.Element {
  const { enters } = useChatWorld()
  const [entering] = useState(() => enters(row.key))
  const pictures = picturesOf(row)
  const said = row.kind === 'text' && row.block.kind === 'user'
  const alone = row.kind === 'text' && row.block.text.trim() === ''
  return (
    <div className={entering ? 'animate-rise motion-reduce:animate-none' : undefined}>
      {named && row.kind === 'text' && <Named at={row.block.at} />}
      {contentOf(row)}
      {pictures.length > 0 && (
        <div className={alone ? undefined : 'pt-2'}>
          <Thumbs pictures={pictures} atEnd={said} />
        </div>
      )}
    </div>
  )
}

/** Who answers, and when. */
function Named({ at }: { at: number }): JSX.Element {
  const { agent } = useChatWorld()
  return (
    <div className="mb-1.5 flex items-center gap-[9px]">
      <BackendIcon backend={agent.backend} width={16} height={16} className="shrink-0" />
      <span className="truncate text-heading">{agent.name}</span>
      <time dateTime={new Date(at).toISOString()} title={formatMoment(at)} className="shrink-0 text-meta text-fg-subtle tabular-nums">
        {timeOf(at)}
      </time>
    </div>
  )
}

/** The time alone today, and with its day on any other. */
function timeOf(at: number): string {
  const then = new Date(at)
  const time = then.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
  return then.toDateString() === new Date().toDateString() ? time : `${then.toLocaleDateString(undefined, { day: 'numeric', month: 'short' })}, ${time}`
}

function contentOf(row: Row): JSX.Element | null {
  switch (row.kind) {
    case 'text':
      switch (row.block.kind) {
        case 'user':
          // A message can be pictures alone.
          return row.block.text.trim() === '' ? null : <Said id={row.key} text={row.block.text} />
        case 'assistant':
          return <Answer id={row.key} text={row.block.text} />
        case 'thinking':
          return <Thinking id={row.key} text={row.block.text} />
      }
      return null
    case 'tools': {
      const [only] = row.tools
      return row.tools.length === 1 && only ? <ToolLine tool={only} /> : <ToolRun id={row.key} tools={row.tools} />
    }
    case 'edit':
      return <EditLine tool={row.tool} />
    case 'artifact':
      return <ArtifactLine id={row.artifact.id} version={row.artifact.version} />
    case 'started':
      return <StartedLine id={row.key} names={row.children} />
    case 'todos':
      return <Todos todos={row.calls.at(-1)?.todos ?? []} />
    case 'answered': {
      const { prompt, answer } = row.answered
      return <AnsweredLine denied={answer === 'deny'} prompt={prompt} />
    }
  }
}

/** Around what the user says, at the right. */
export function Bubble({ children }: { children: ReactNode }): JSX.Element {
  return <div className="ml-auto w-fit max-w-[85%] rounded-sheet bg-fill px-[15px] py-2.5 break-words whitespace-pre-wrap select-text">{children}</div>
}

function Said({ id, text }: { id: string; text: string }): JSX.Element {
  const start = clip(text, SAID)
  const { whole, more } = useWhole(`said ${id}`, start.more)
  return (
    <Bubble>
      {whole ? text : start.text}
      {more !== null && <More {...more} className="mt-1 -ml-2 flex" />}
    </Bubble>
  )
}

function Answer({ id, text }: { id: string; text: string }): JSX.Element {
  const { revealing, actions } = useChatWorld()
  // Every other answer reads null, and is not drawn again.
  const units = useSyncExternalStore(revealing.subscribe, () => {
    const now = revealing.get()
    return now?.id === id ? now.units : null
  })
  const blocks = parse(text)
  const partly = units !== null && units < unitsOf(blocks)
  return (
    // A press shows the rest at once. It is nothing to a keyboard: the rest comes by itself.
    <div className="select-text" onClick={partly ? actions.onShowAll : undefined}>
      <Markdown id={id} blocks={partly ? take(blocks, units) : blocks} />
    </div>
  )
}

function Thinking({ id, text }: { id: string; text: string }): JSX.Element {
  return (
    <Line id={id} label="Thought" under={() => <Thought id={id} text={text} />}>
      Thought
    </Line>
  )
}

function Thought({ id, text }: { id: string; text: string }): JSX.Element {
  const start = clip(text, THOUGHT)
  const { whole, more } = useWhole(`thought ${id}`, start.more)
  return (
    <div className="text-secondary break-words whitespace-pre-wrap text-fg-muted select-text">
      {whole ? text : start.text}
      {more !== null && <More {...more} className="mt-1 -ml-2 flex" />}
    </div>
  )
}

/** The mark of a call that runs or failed, with how many of a run's did. */
function CallState({ state, count }: { state: ToolBlock['state']; count?: number | undefined }): JSX.Element | null {
  if (state === 'done') return null
  if (state === 'running') return <StateMark state="busy" className="animate-spin motion-reduce:animate-none" />
  return (
    <span className="flex shrink-0 items-center gap-1.5 text-danger">
      <StateMark state="error" />
      {count !== undefined && `${String(count)} failed`}
    </span>
  )
}

/** What a run of calls did, in a few words: how many files were read where that is all of it. */
function runTitle(tools: readonly ToolBlock[]): string {
  const [glyph, ...others] = new Set(tools.map(({ name }) => glyphOf(name)))
  const count = String(tools.length)
  if (others.length > 0) return `Used ${count} tools`
  if (glyph === 'file') return `Read ${count} files`
  if (glyph === 'terminal') return `Ran ${count} commands`
  return glyph === 'search' ? `Searched ${count} times` : `Used ${count} tools`
}

function ToolRun({ id, tools }: { id: string; tools: readonly ToolBlock[] }): JSX.Element {
  const failed = tools.filter(({ state }) => state === 'failed').length
  const running = tools.some(({ state }) => state === 'running')
  const title = runTitle(tools)
  const names = [...new Set(tools.map(({ name }) => name))].join(', ')
  return (
    <Line id={`run ${id}`} label={[title, names, running ? 'running' : failed > 0 && `${String(failed)} failed`].filter(Boolean).join(', ')} under={() => <Calls id={id} tools={tools} />}>
      <span className="truncate">{title}</span>
      <CallState state={running ? 'running' : failed > 0 ? 'failed' : 'done'} count={failed} />
    </Line>
  )
}

/** The calls of a run, from its latest. */
function Calls({ id, tools }: { id: string; tools: readonly ToolBlock[] }): JSX.Element {
  const from = Math.max(0, tools.length - CALLS)
  const { whole, more } = useWhole(`calls ${id}`, from === 0 ? null : `Show ${String(from)} earlier`)
  return (
    <div>
      {more !== null && <More {...more} className="-ml-2" />}
      {(whole ? tools : tools.slice(from)).map((tool) => (
        <ToolLine key={tool.id} tool={tool} />
      ))}
    </div>
  )
}

function ToolLine({ tool }: { tool: ToolBlock }): JSX.Element {
  const { folder } = useChatWorld()
  const { id, name, summary, state } = tool
  const on = within(summary, folder)
  const file = fileOf(tool)
  return (
    <Line id={id} title={summary} label={[name, on, state === 'done' ? null : state].filter(Boolean).join(', ')} under={() => <Output tool={tool} />}>
      <span className="max-w-[50%] shrink-0 truncate">{name}</span>
      {file === null ? (
        <span className="min-w-0 truncate font-mono text-meta">{on}</span>
      ) : (
        <FileLink path={file} className="truncate font-mono text-meta">
          {on}
        </FileLink>
      )}
      <CallState state={state} />
    </Line>
  )
}

function Output({ tool: { id, summary, state, output } }: { tool: ToolBlock }): JSX.Element {
  const start = clip(output?.text ?? '', OUTPUT)
  const { whole, more } = useWhole(`output ${id}`, start.more)
  const text = 'm-0 font-mono text-meta break-words whitespace-pre-wrap select-text'
  return (
    <div className="flex flex-col gap-1.5">
      {summary !== '' && <pre className={cn(text, 'text-soft')}>{summary}</pre>}
      {output === null ? (
        <p className="text-meta text-fg-subtle">{state === 'running' ? 'Still running' : 'No output'}</p>
      ) : (
        <pre className={cn(text, 'text-fg-muted')}>{whole ? output.text : start.text}</pre>
      )}
      {more !== null && <More {...more} className="-ml-2" />}
      {more === null && output?.truncated === true && <p className="text-meta text-fg-subtle">Output shortened</p>}
    </div>
  )
}

const nameOf = ({ path, movedTo }: FileEdit): string => (movedTo ?? path).split(/[\\/]/).at(-1) ?? path

/** A call that changed files, which opens onto their diffs. */
function EditLine({ tool: { id, state, edits = [] } }: { tool: ToolBlock }): JSX.Element {
  const { folder } = useChatWorld()
  const verb = verbOf(edits)
  const total = totalOf(edits)
  const what = edits.length > 2 ? `${String(edits.length)} files` : edits.map(nameOf).join(' and ')
  const running = state === 'running'
  return (
    <Line
      id={id}
      title={edits.map((edit) => pathOf(edit, folder)).join('\n')}
      label={[verb, what, countsSpoken(total), running && 'running'].filter(Boolean).join(', ')}
      under={() => (
        <div className="overflow-hidden rounded-field bg-fill-faint pb-1">
          <Files id={id} edits={edits} />
        </div>
      )}
    >
      <span className="shrink-0">{verb}</span>
      {edits.length > 2 ? (
        <span className="min-w-0 truncate">{what}</span>
      ) : (
        edits.map((edit, index) => (
          // One call can change a file twice.
          <Fragment key={index}>
            {index > 0 && <span className="shrink-0">and</span>}
            <FileLink path={edit.movedTo ?? edit.path} line={changedAt(edit)} className="truncate">
              {nameOf(edit)}
            </FileLink>
          </Fragment>
        ))
      )}
      <Counts {...total} />
      {running && <CallState state="running" />}
    </Line>
  )
}

/** What the user allowed or denied from here. */
function AnsweredLine({ denied, prompt }: { denied: boolean; prompt: Parameters<typeof answeredWhat>[0] }): JSX.Element {
  const { folder } = useChatWorld()
  const what = answeredWhat(prompt, folder)
  return (
    <p className="flex min-h-[29px] min-w-0 items-center gap-1.5 text-secondary text-fg-muted">
      {denied ? <CloseIcon width={12} height={12} className="shrink-0 text-danger" /> : <CheckIcon width={12} height={12} className="shrink-0" />}
      <span className="shrink-0">{denied ? 'Denied' : 'Allowed'}</span>
      <span title={what} className="truncate font-mono text-meta">
        {what}
      </span>
    </p>
  )
}

/** The artifact a call published, which opens at that version. */
function ArtifactLine({ id, version }: { id: string; version: number }): JSX.Element {
  const { artifacts, actions } = useChatWorld()
  const deleted = artifacts !== null && !artifacts.has(id)
  const title = deleted ? 'Deleted' : (artifacts?.get(id) ?? 'Artifact')
  return (
    <button
      type="button"
      disabled={deleted}
      aria-label={`${title}, version ${String(version)}`}
      onClick={() => actions.onOpenArtifact({ id, version })}
      className="-mx-1.5 flex h-9 w-[calc(100%+12px)] min-w-0 items-center gap-2.5 rounded-raised px-1.5 text-left transition-colors enabled:hover:bg-fill-faint enabled:active:bg-fill disabled:text-off"
    >
      <ArtifactIcon width={16} height={16} className="shrink-0" />
      <span className="truncate text-strong">{title}</span>
      <span className="shrink-0 text-secondary text-fg-muted">Version {version}</span>
      {!deleted && <CaretIcon width={12} height={12} className="ml-auto shrink-0 text-fg-muted" />}
    </button>
  )
}

/** The child sessions the agent started: the one there is to go to, or a line that opens onto them. */
function StartedLine({ id, names }: { id: string; names: readonly string[] }): JSX.Element {
  const says = startedSays(names.length)
  const [only] = names
  if (names.length === 1 && only !== undefined) return <ChildLine name={only} says={says} />
  return (
    <Line id={`started ${id}`} label={says} under={() => names.map((name) => <ChildLine key={name} name={name} />)}>
      <span className="truncate">{says}</span>
    </Line>
  )
}

/** One child session, which a press goes to while there is one of that name. */
function ChildLine({ name, says }: { name: string; says?: string }): JSX.Element {
  const { childSessions, actions } = useChatWorld()
  const child = childSessions.get(name)
  const label = child?.label ?? name
  const line = 'flex min-h-[29px] min-w-0 items-center gap-1.5 text-left text-secondary text-fg-muted'
  const words = (
    <>
      <WorkflowIcon width={13} height={13} className="shrink-0" />
      {says !== undefined && <span className="shrink-0">{says}</span>}
      <span className={cn('truncate', child !== undefined && 'text-fg')}>{label}</span>
    </>
  )
  if (child === undefined) return <p className={line}>{words}</p>
  return (
    <button
      type="button"
      aria-label={says === undefined ? label : `${says} ${label}`}
      onClick={() => actions.onOpenChild(child.id)}
      className={cn(line, '-mx-1.5 w-[calc(100%+12px)] rounded-raised px-1.5 transition-colors hover:bg-fill-faint active:bg-fill')}
    >
      {words}
    </button>
  )
}

/** The agent's to-do list as it stands. */
function Todos({ todos }: { todos: NonNullable<ToolBlock['todos']> }): JSX.Element {
  const done = todos.filter(({ state }) => state === 'done').length
  return (
    <div className="text-secondary">
      <p className="mb-0.5 flex gap-2">
        <span className="text-label text-fg-muted">To-dos</span>
        <span className="text-fg-subtle tabular-nums">
          {done} of {todos.length} done
        </span>
      </p>
      <ul className="m-0 list-none p-0">
        {todos.map(({ text, state }, index) => (
          // By its place: two may say the same.
          <li key={index} className={cn('flex gap-2 py-1', state === 'done' ? 'text-fg-subtle' : state === 'now' ? 'text-fg' : 'text-fg-muted')}>
            <span role="img" aria-label={state === 'done' ? 'Done' : state === 'now' ? 'Now' : 'To do'} className="grid h-[18px] w-4 shrink-0 place-items-center">
              <TodoMark done={state === 'done'} now={state === 'now'} />
            </span>
            <span className={cn('min-w-0 break-words', state === 'done' && 'line-through')}>{text}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}
