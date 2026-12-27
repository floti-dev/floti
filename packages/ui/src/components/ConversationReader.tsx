import type { JSX } from 'react'
import { useEffect, useMemo, useRef, useState } from 'react'
import type { ArchiveMessage, ArchivedConversation, HistoryCommand, HistoryPrompt, HistorySession } from '@floti/core'
import { HISTORY_NAME_MAX } from '@floti/core/types'
import { cn } from '../lib/cn'
import { isHTMLElement } from '../lib/ownWindow'
import { showInFileManager } from '../lib/platform'
import { clock, commandWord, endedWord, historyMoment, marks, paletteName, queryWords } from '../lib/historyPalette'
import { formatMoment } from '../lib/time'
import { AgentTag } from './AgentTag'
import { buttonClass } from './Button'
import { ICON_BUTTON } from '../lib/page'
import { agentCliName, FolderIcon, PencilIcon, ResumeIcon, SearchIcon } from './icons'

/**
 * A conversation from History, read-only on a page (H7): named by its title,
 * opened at the line it was asked for, with Find and its count in the bar
 * beside Rename, Show in Explorer and Resume, and a status line that says it
 * is read only. The page's header carries the title, so the bar starts with the facts.
 * Turns run down a centred column, the user's on a fill of their own, and a
 * run of tool calls is one mono line. Only an archived
 * conversation is drawn here: a live one is served to clients from the agent's
 * records on `session:conversation`, which this page does not follow. Where the
 * archive has none, what the user typed is shown instead.
 */
export interface ConversationReaderProps {
  title: string
  agent?: string | undefined
  /** The backend that recorded it, by the host's id; absent where the host did not say. */
  backend?: string | undefined
  /** The folder it ran in, and the facts after it: branch, profile, span, prompts. */
  project: string
  facts: readonly string[]
  /** The archived conversation; null when the archive has none; undefined while it is read. */
  conversation: ArchivedConversation | null | undefined
  /** The read failed, with the host's sentence. */
  error?: string | null | undefined
  /** What was typed, shown when the archive has no conversation. */
  prompts?: readonly HistoryPrompt[] | null | undefined
  /** The message to open at, by its id. */
  at?: string | null | undefined
  /** What Find starts with: the words searched for in History. */
  find?: string | undefined
  /** Absent when it cannot be resumed. */
  onResume?: (() => void) | undefined
  /**
   * Shows the session running this conversation now. Given while it runs,
   * Resume becomes Show: a second resume would start a second process.
   */
  onShow?: (() => void) | undefined
  /** A resume is in flight: Resume waits for it. */
  resuming?: boolean | undefined
  onRename: (name: string | null) => void
  /** Absent when its folder cannot be shown from here. */
  onReveal?: (() => void) | undefined
  resumeError?: string | null | undefined
  /**
   * What a parent started: its children and the commands it ran, listed
   * before its conversation (H7). The host's sentence when they could not be
   * read; null or absent while they are read.
   */
  family?: ConversationFamily | null | undefined
  /** Opens a child's conversation; absent where it cannot be opened from here. */
  onReadChild?: ((child: HistorySession) => void) | undefined
  /** Whether a child runs now: Floti shows no part of a running conversation, so it is not opened. */
  childRuns?: ((child: HistorySession) => boolean) | undefined
}

/** A parent's children and commands, or why they could not be read. */
export type ConversationFamily =
  | { children: readonly HistorySession[]; commands: readonly HistoryCommand[] }
  | { error: string }

const TOOL_MARKER = /^\[tool(?::\s*(.+))?\]$/

/** A message that is nothing but tool calls, as the archive stores them (`[tool: Name]`), or null. */
function toolNames(text: string): string[] | null {
  const names: string[] = []
  for (const part of text.split('\n\n')) {
    const matched = TOOL_MARKER.exec(part.trim())
    if (matched === null) return null
    names.push(matched[1] ?? 'tool')
  }
  return names.length > 0 ? names : null
}

type Turn = { kind: 'message'; message: ArchiveMessage } | { kind: 'tools'; key: string; names: string[] }

/** The messages, with each run of tool calls folded into one line. */
export function readAsTurns(messages: readonly ArchiveMessage[]): Turn[] {
  const turns: Turn[] = []
  for (const message of messages) {
    const names = toolNames(message.text)
    if (names === null) {
      turns.push({ kind: 'message', message })
      continue
    }
    const previous = turns.at(-1)
    if (previous?.kind === 'tools') previous.names.push(...names)
    else turns.push({ kind: 'tools', key: message.uuid, names })
  }
  return turns
}

/** `Read ×3 · Bash`: consecutive repeats counted rather than listed. */
export function summariseTools(names: readonly string[]): string {
  const runs: { name: string; n: number }[] = []
  for (const name of names) {
    const last = runs.at(-1)
    if (last?.name === name) last.n++
    else runs.push({ name, n: 1 })
  }
  return runs.map((run) => (run.n === 1 ? run.name : `${run.name} ×${String(run.n)}`)).join(' · ')
}

function matchesQuery(text: string, words: readonly string[]): boolean {
  const lower = text.toLowerCase()
  return words.length > 0 && words.every((word) => lower.includes(word))
}

export function ConversationReader(props: ConversationReaderProps): JSX.Element {
  const { conversation, at } = props
  const [find, setFind] = useState(props.find ?? '')
  const [renaming, setRenaming] = useState<string | null>(null)
  const turns = useMemo(
    () => (conversation === null || conversation === undefined ? [] : readAsTurns(conversation.messages)),
    [conversation]
  )
  const words = useMemo(() => queryWords(find), [find])
  const hits = useMemo(
    () =>
      turns.flatMap((turn) => (turn.kind === 'message' && matchesQuery(turn.message.text, words) ? [turn.message.uuid] : [])),
    [turns, words]
  )
  // Opened at the line it was asked for (that match, else the first) until
  // Find is stepped or changed.
  const [stepped, setStepped] = useState<number | null>(null)
  const atHit = at === null || at === undefined ? -1 : hits.indexOf(at)
  const current = stepped ?? Math.max(0, atHit)
  const setCurrent = (index: number): void => setStepped(index)
  const shownHit = hits[Math.min(current, Math.max(0, hits.length - 1))]
  // A line asked for that Find does not match is still where it opens.
  const opensAt = stepped === null && atHit < 0 ? (at ?? undefined) : undefined
  const target = opensAt ?? shownHit

  const column = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (target === undefined) return
    const node = column.current?.querySelector(`[data-message="${CSS.escape(target)}"]`)
    if (isHTMLElement(node)) node.scrollIntoView?.({ block: 'center' })
  }, [target, turns])

  const step = (by: number): void => {
    if (hits.length === 0) return
    // From a line Find does not match, Next goes to the first match and Previous to the last.
    const from = opensAt === undefined ? Math.min(current, hits.length - 1) : by > 0 ? -1 : 0
    setCurrent((from + by + hits.length) % hits.length)
  }

  const facts = (
    <span className="min-w-0 truncate font-mono text-[11.5px] text-fg-subtle">
      <span className="text-fg-muted">{props.project}</span>
      {props.facts.map((fact) => ` · ${fact}`).join('')}
    </span>
  )

  return (
    <div data-conversation className="flex h-full min-h-0 flex-col">
      <div className="flex min-h-strip shrink-0 flex-wrap items-center gap-x-1.5 gap-y-1 border-b border-border py-1 pr-2.5 pl-4">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {renaming === null ? (
            <h2 className="sr-only">{props.title}</h2>
          ) : (
            <input
              autoFocus
              aria-label="Name"
              data-conversation-rename
              value={renaming}
              maxLength={HISTORY_NAME_MAX}
              onChange={(event) => setRenaming(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  const name = renaming.trim()
                  props.onRename(name === '' ? null : name)
                  setRenaming(null)
                } else if (event.key === 'Escape') {
                  event.stopPropagation()
                  setRenaming(null)
                }
              }}
              onBlur={() => setRenaming(null)}
              className="field h-7 min-w-0 flex-1 rounded-well px-2 text-body text-fg outline-none"
            />
          )}
          {props.agent !== undefined && <AgentTag name={props.agent} />}
          {facts}
        </div>
        <label className="field flex h-7 w-[230px] items-center gap-1.5 rounded-well px-2">
          <SearchIcon width={14} height={14} className="shrink-0 text-fg-subtle" />
          <input
            aria-label="Find in the conversation"
            data-conversation-find
            value={find}
            onChange={(event) => {
              setFind(event.target.value)
              setCurrent(0)
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') step(event.shiftKey ? -1 : 1)
            }}
            spellCheck={false}
            placeholder="Find"
            className="field-bare flex-1 text-secondary outline-none"
          />
          {words.length > 0 && (
            <span data-conversation-count className="shrink-0 text-meta text-fg-subtle tabular-nums">
              {hits.length === 0 || opensAt !== undefined ? String(hits.length) : `${String(Math.min(current, hits.length - 1) + 1)} of ${String(hits.length)}`}
            </span>
          )}
        </label>
        <button type="button" aria-label="Previous match" className={ICON_BUTTON} onClick={() => step(-1)} disabled={hits.length === 0}>
          ‹
        </button>
        <button type="button" aria-label="Next match" className={ICON_BUTTON} onClick={() => step(1)} disabled={hits.length === 0}>
          ›
        </button>
        <button type="button" aria-label="Rename" title="Rename" className={ICON_BUTTON} onClick={() => setRenaming(props.title)}>
          <PencilIcon width={15} height={15} />
        </button>
        {props.onReveal !== undefined && (
          <button
            type="button"
            data-conversation-reveal
            aria-label={showInFileManager()}
            title={showInFileManager()}
            onClick={props.onReveal}
            className={ICON_BUTTON}
          >
            <FolderIcon width={15} height={15} />
          </button>
        )}
        {props.onShow !== undefined ? (
          <button
            type="button"
            data-conversation-show
            onClick={props.onShow}
            className={buttonClass('main', 'sm')}
          >
            Show
          </button>
        ) : (
          props.onResume !== undefined && (
            <button
              type="button"
              data-conversation-resume
              disabled={props.resuming === true}
              onClick={props.onResume}
              className={buttonClass('main', 'sm')}
            >
              <ResumeIcon width={14} height={14} />
              Resume
            </button>
          )
        )}
      </div>
      {props.resumeError !== null && props.resumeError !== undefined && (
        <p role="alert" className="border-b border-border px-4 py-1.5 text-secondary text-danger">
          {props.resumeError}
        </p>
      )}

      <div ref={column} className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[760px] px-[26px] py-[18px]">
          {props.family !== null && props.family !== undefined && (
            <Family family={props.family} onReadChild={props.onReadChild} childRuns={props.childRuns} />
          )}
          <Body {...props} turns={turns} words={words} current={opensAt === undefined ? shownHit : undefined} />
        </div>
      </div>

      <footer className="flex h-7 shrink-0 items-center gap-4 border-t border-border px-4 text-meta text-fg-subtle">
        <span className="text-fg-muted">Read only</span>
        {conversation !== null && conversation !== undefined && (
          <>
            <span>
              {conversation.messageCount} {conversation.messageCount === 1 ? 'message' : 'messages'}
            </span>
            <span title={conversation.capturedAt}>archived {historyMoment(Date.parse(conversation.capturedAt))}</span>
          </>
        )}
      </footer>
    </div>
  )
}

const FAMILY_LABEL = 'px-2 pt-1 pb-0.5 text-label text-fg-subtle'
const FAMILY_ROW = 'flex h-[30px] min-w-0 items-center gap-2 rounded-raised px-2 text-left text-secondary'

/** What a parent started, before its conversation: children by title and agent, then commands in mono. */
function Family({
  family,
  onReadChild,
  childRuns
}: {
  family: ConversationFamily
  onReadChild: ((child: HistorySession) => void) | undefined
  childRuns: ((child: HistorySession) => boolean) | undefined
}): JSX.Element | null {
  if ('error' in family) {
    return (
      <p role="alert" data-conversation-family className="mb-3.5 text-secondary text-danger">
        Could not load the sessions it started. {family.error}
      </p>
    )
  }
  if (family.children.length === 0 && family.commands.length === 0) return null
  return (
    <section
      data-conversation-family
      aria-label="What it started"
      className="-mx-2 mb-5 flex flex-col"
    >
      {family.children.length > 0 && (
        <>
          <h3 className={FAMILY_LABEL}>
            {family.children.length} {family.children.length === 1 ? 'child' : 'children'}
          </h3>
          {family.children.map((child) => {
            const runs = childRuns?.(child) === true
            const ended = runs ? { text: 'running', danger: false } : endedWord(child)
            const inner = (
              <>
                <span className="min-w-0 truncate text-fg">{paletteName(child).text}</span>
                {child.agent !== undefined && <AgentTag name={child.agent} />}
                <span className="flex-1" />
                {ended !== null && (
                  <span className={cn('shrink-0 text-meta', ended.danger ? 'text-danger' : 'text-fg-subtle')}>{ended.text}</span>
                )}
              </>
            )
            return onReadChild === undefined || runs ? (
              <div key={child.sessionId} data-conversation-child={child.sessionId} className={FAMILY_ROW}>
                {inner}
              </div>
            ) : (
              <button
                key={child.sessionId}
                type="button"
                data-conversation-child={child.sessionId}
                title="Read its conversation"
                onClick={() => onReadChild(child)}
                className={cn(FAMILY_ROW, 'transition-colors hover:bg-fill-faint active:bg-fill')}
              >
                {inner}
              </button>
            )
          })}
        </>
      )}
      {family.commands.length > 0 && (
        <>
          <h3 className={FAMILY_LABEL}>
            {family.commands.length} {family.commands.length === 1 ? 'command' : 'commands'}
          </h3>
          {family.commands.map((command, index) => {
            const word = commandWord(command)
            return (
              <div key={`${String(command.startedAt)}-${String(index)}`} data-conversation-command className={FAMILY_ROW}>
                <span className="min-w-0 truncate font-mono text-[11.5px] text-fg">{command.command}</span>
                <span className="flex-1" />
                {word !== null && (
                  <span className={cn('shrink-0 text-meta', word.danger ? 'text-danger' : 'text-fg-subtle')}>{word.text}</span>
                )}
                <span className="shrink-0 font-mono text-[11.5px] text-fg-subtle" title={formatMoment(command.startedAt)}>
                  {clock(command.startedAt)}
                </span>
              </div>
            )
          })}
        </>
      )}
    </section>
  )
}

function Body({
  conversation,
  error,
  prompts,
  backend,
  turns,
  words,
  current
}: ConversationReaderProps & { turns: Turn[]; words: readonly string[]; current: string | undefined }): JSX.Element {
  if (error !== null && error !== undefined) {
    return (
      <p role="alert" className="text-secondary text-danger">
        The conversation could not be read: {error}
      </p>
    )
  }
  if (conversation === undefined) return <p className="text-secondary text-fg-subtle">Reading the conversation…</p>
  if (conversation === null || conversation.state !== 'archived') {
    const why =
      conversation?.state === 'evicted'
        ? 'Deleted to stay under the limit in Settings › Archive. Only what you typed is left.'
        : 'Not archived. Only what you typed is left.'
    return (
      <div className="flex flex-col gap-3">
        <p className="text-secondary text-fg-muted">{why}</p>
        {(prompts ?? []).map((prompt) => (
          <Turn key={prompt.seq} mine at={prompt.at} text={prompt.text} words={words} current={false} id={String(prompt.seq)} />
        ))}
      </div>
    )
  }
  return (
    <div data-transcript={conversation.sessionId} className="flex flex-col gap-4">
      {turns.map((turn) =>
        turn.kind === 'tools' ? (
          <div
            key={turn.key}
            data-transcript-tools={String(turn.names.length)}
            className="flex items-center gap-2 px-0.5 font-mono text-[11.5px] text-fg-subtle select-text"
          >
            <span>{summariseTools(turn.names)}</span>
          </div>
        ) : (
          <Turn
            key={turn.message.uuid}
            id={turn.message.uuid}
            mine={turn.message.role === 'user'}
            at={turn.message.at}
            text={turn.message.text}
            words={words}
            current={turn.message.uuid === current}
            speaker={backend === undefined ? undefined : agentCliName(backend)}
          />
        )
      )}
    </div>
  )
}

function Turn({
  id,
  mine,
  at,
  text,
  words,
  current,
  speaker
}: {
  id: string
  mine: boolean
  /** Who answers: the backend's name, or "Agent" where none is known. */
  speaker?: string | undefined
  at: number
  text: string
  words: readonly string[]
  current: boolean
}): JSX.Element {
  return (
    <div
      data-message={id}
      data-transcript-message={mine ? 'user' : 'assistant'}
      data-current-match={current ? '' : undefined}
      className={cn(
        'rounded-[15px]',
        mine && 'bg-fill-faint px-3.5 py-2.5',
        // The line it stands at reads as one thing: the fill needs room round it.
        !mine && current && words.length === 0 && 'px-3.5 py-2.5',
        // With nothing to find, the line it was opened at is the turn itself.
        current && words.length === 0 && 'bg-chosen'
      )}
    >
      <div className="mb-0.5 text-meta text-fg-subtle" title={formatMoment(at)}>
        {mine ? 'You' : (speaker ?? 'Agent')} · {clock(at)}
      </div>
      <div className="text-body leading-[1.55] break-words whitespace-pre-wrap text-fg select-text">
        {words.length === 0
          ? text
          : marks(text, words.join(' ')).map((part, index) =>
              part.hit ? (
                <mark
                  key={index}
                  className={cn('rounded-[2px] bg-transparent font-medium text-accent-text', current && 'bg-chosen')}
                >
                  {part.text}
                </mark>
              ) : (
                <span key={index}>{part.text}</span>
              )
            )}
      </div>
    </div>
  )
}
