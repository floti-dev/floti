import type {
  ConversationBlock,
  FileEdit,
  PromptAnswer,
  SessionPrompt
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { glyphOf } from './summary'

/** The version of an artifact that a call published. */
export interface Published {
  readonly id: string
  readonly version: number
}

export type ToolBlock = Extract<ConversationBlock, { kind: 'tool' }> & { artifact?: Published }
type TextBlock = Exclude<ConversationBlock, { kind: 'tool' }>

/** A prompt the user answered from this phone, which nothing else records. */
export interface Answered {
  readonly prompt: SessionPrompt
  readonly answer: PromptAnswer
  /** The last block there was at the time, or null when there was none. */
  readonly after: string | null
}

/** One row of the chat. Its key is the id of a block in it, so no two rows have the same. */
export type Row =
  | { readonly kind: 'text'; readonly key: string; readonly block: TextBlock }
  /** A run of tool calls with nothing said between them. */
  | { readonly kind: 'tools'; readonly key: string; readonly tools: readonly ToolBlock[] }
  /** A call that changed files. */
  | { readonly kind: 'edit'; readonly key: string; readonly tool: ToolBlock }
  /** A call that published an artifact. */
  | { readonly kind: 'artifact'; readonly key: string; readonly tool: ToolBlock; readonly artifact: Published }
  /** Calls that each started child sessions, with nothing between them. `children` are the names they were given, which their parent never gives again. */
  | { readonly kind: 'started'; readonly key: string; readonly tools: readonly ToolBlock[]; readonly children: readonly string[] }
  /** The latest to-do list. `calls` wrote it, all in one turn, and the last has it as it stands. */
  | { readonly kind: 'todos'; readonly key: string; readonly calls: readonly ToolBlock[] }
  | { readonly kind: 'answered'; readonly key: string; readonly answered: Answered }

/** Whether a call stands by itself for the files it changed. One that failed changed none. */
function isEdit(block: ConversationBlock): boolean {
  return block.kind === 'tool' && block.state !== 'failed' && (block.edits?.length ?? 0) > 0
}

/** What a call published. One that failed published nothing. */
function publishedBy(block: ToolBlock): Published | null {
  return block.state === 'failed' ? null : (block.artifact ?? null)
}

/**
 * Whether a call may have started a child session. Every agent ends an MCP
 * tool's name with the tool's own, but for Codex's `exec`, which runs a script
 * that calls it. The same can be asked for in a shell (`floti agent start`).
 */
function mayStart({ name, summary }: ToolBlock): boolean {
  if (/(?:^|[^a-z])agents_start$/.test(name)) return true
  return (name === 'exec' && summary.includes('agents_start(')) || (glyphOf(name) === 'terminal' && /\bfloti agent start\b/.test(summary))
}

/**
 * What a start answers first (`start` in the host's `floti_agents.rs`), with
 * its line breaks as they are, or written out where an agent records the answer
 * as JSON. A command's answer has no backend, and a resumed child says Resumed.
 */
const STARTED = /Started (\S+)\.(?:\n|\\+n)name: \1(?:\n|\\+n)backend: /g

/** The names of the child sessions a call started: none for any other call, one that failed, and one whose answer does not say. */
export function startedBy(block: ToolBlock): readonly string[] {
  if (block.state !== 'done' || !mayStart(block)) return []
  return [...new Set([...(block.output?.text ?? '').matchAll(STARTED)].map(([, name = '']) => name))]
}

/** What a row says of `count` child sessions. */
export const startedSays = (count: number): string => (count === 1 ? 'Started child session' : `Started ${String(count)} child sessions`)

/** A path to compare with another, which may be said from the session's folder on. */
const plain = (path: string) => path.trim().replaceAll('\\', '/').toLowerCase()
const isSameFile = (a: string, b: string) => a === b || a.endsWith(`/${b}`) || b.endsWith(`/${a}`)

/** Whether an allowed edit has its row by now: a call of the same turn that changed those files says it all. */
function isDone({ prompt, answer, after }: Answered, blocks: readonly ConversationBlock[]): boolean {
  if (prompt.action !== 'edit' || answer === 'deny') return false
  const files = (prompt.edits?.length ? prompt.edits.map(({ path }) => path) : [prompt.text]).map(plain)
  const from = after === null ? 0 : blocks.findIndex(({ id }) => id === after)
  for (const block of from < 0 ? [] : blocks.slice(from)) {
    if (block.kind === 'user' && block.id !== after) return false
    if (block.kind !== 'tool' || !isEdit(block)) continue
    const changed = (block.edits ?? []).flatMap(({ path, movedTo }: FileEdit) => [path, movedTo ?? path]).map(plain)
    if (files.every((file) => changed.some((each) => isSameFile(file, each)))) return true
  }
  return false
}

/** Whether a block is of a run of tool calls, which is never drawn in part. */
export function isInRun(block: ConversationBlock | undefined): boolean {
  return block?.kind === 'tool' && !isEdit(block) && publishedBy(block) === null
}

function hasList(block: ConversationBlock): block is ToolBlock {
  return block.kind === 'tool' && block.state !== 'failed' && (block.todos?.length ?? 0) > 0
}

/** The calls that wrote the latest to-do list, from the first of its turn. */
function latestList(blocks: readonly ConversationBlock[]): readonly ToolBlock[] {
  const latest = blocks.findLastIndex(hasList)
  if (latest < 0) return []
  const said = blocks.slice(0, latest).findLastIndex(({ kind }) => kind === 'user')
  return blocks.slice(said + 1, latest + 1).filter(hasList)
}

/**
 * The rows of `blocks`, with each of `answers` after the block it came after,
 * but for an edit that was allowed and has a row of its own. A
 * row of `before` that is still the same is that very object, and a run that
 * grew at either end keeps its key.
 */
export function rowsOf(
  blocks: readonly ConversationBlock[],
  before: readonly Row[],
  answers: readonly Answered[] = []
): readonly Row[] {
  const held = new Map<string, Row>()
  for (const row of before) for (const id of idsOf(row)) held.set(id, row)
  const rows: Row[] = []
  let run: ToolBlock[] = []
  let starts: ToolBlock[] = []
  const endRun = () => {
    if (run.length > 0) rows.push(runOf(run, held))
    if (starts.length > 0) rows.push(startsOf(starts, held))
    run = []
    starts = []
  }
  const told = answers.filter((answered) => !isDone(answered, blocks))
  const answeredAfter = (id: string | null) => {
    for (const answered of told) {
      if (answered.after !== id) continue
      endRun()
      const key = answerKey(answered.prompt.id)
      rows.push(held.get(key) ?? { kind: 'answered', key, answered })
    }
  }
  const list = latestList(blocks)
  answeredAfter(null)
  for (const block of blocks) {
    const artifact = block.kind === 'tool' ? publishedBy(block) : null
    if (block.kind !== 'tool') {
      endRun()
      const same = held.get(block.id)
      rows.push(same?.kind === 'text' && same.block === block ? same : { kind: 'text', key: block.id, block })
    } else if (artifact) {
      endRun()
      const same = held.get(block.id)
      rows.push(same?.kind === 'artifact' && same.tool === block ? same : { kind: 'artifact', key: block.id, tool: block, artifact })
    } else if (isEdit(block)) {
      endRun()
      const same = held.get(block.id)
      rows.push(same?.kind === 'edit' && same.tool === block ? same : { kind: 'edit', key: block.id, tool: block })
    } else if (block === list[0]) {
      endRun()
      rows.push(listOf(list, held))
    } else if (startedBy(block).length > 0) {
      if (run.length > 0) endRun()
      starts.push(block)
    } else if (block.todos?.length !== 0 && !list.includes(block)) {
      if (starts.length > 0) endRun()
      run.push(block)
    }
    answeredAfter(block.id)
  }
  endRun()
  return rows
}

/** Whether a row is a line of what the agent or the user did, and not what was said. */
function isAct(row: Row): boolean {
  return row.kind === 'text' ? row.block.kind === 'thinking' : row.kind !== 'todos' && row.kind !== 'artifact'
}

/** How far a row stands from the one before it. */
export type Gap = 'none' | 'toAct' | 'fromAct' | 'apart'

/** The room over a row: what was done stands together, and close to what was said before it. */
export function gapOver(before: Row | undefined, row: Row): Gap {
  if (before === undefined) return 'none'
  if (isAct(row)) return isAct(before) ? 'none' : 'toAct'
  return isAct(before) ? 'fromAct' : 'apart'
}

/** Whether an answer has the agent's name over it: one that goes straight on from another has not. */
export function isNamed(before: Row | undefined, row: Row): boolean {
  const answers = (each: Row | undefined) => each?.kind === 'text' && each.block.kind === 'assistant'
  return answers(row) && !answers(before)
}

/** The rows with the agent's name over them where a turn has it once: the first answer after each thing the user says. */
export function namedOnce(rows: readonly Row[]): ReadonlySet<string> {
  const named = new Set<string>()
  let answered = false
  for (const row of rows) {
    if (row.kind !== 'text') continue
    if (row.block.kind === 'user') answered = false
    else if (row.block.kind === 'assistant' && !answered) {
      answered = true
      named.add(row.key)
    }
  }
  return named
}

export const answerKey = (promptId: string) => `answer ${promptId}`

/** What a row is found again by. */
function idsOf(row: Row): readonly string[] {
  switch (row.kind) {
    case 'text':
      return [row.block.id]
    case 'tools':
    case 'started':
      return row.tools.map(({ id }) => id)
    case 'edit':
    case 'artifact':
      return [row.tool.id]
    case 'todos':
      return row.calls.map(({ id }) => id)
    case 'answered':
      return [row.key]
  }
}

function runOf(tools: readonly ToolBlock[], held: ReadonlyMap<string, Row>): Row {
  const known = tools.map(({ id }) => held.get(id)).find((row) => row?.kind === 'tools')
  if (known?.kind === 'tools' && isSame(known.tools, tools)) return known
  return { kind: 'tools', key: keyOf(tools, known), tools }
}

function startsOf(tools: readonly ToolBlock[], held: ReadonlyMap<string, Row>): Row {
  const known = tools.map(({ id }) => held.get(id)).find((row) => row?.kind === 'started')
  if (known?.kind === 'started' && isSame(known.tools, tools)) return known
  return { kind: 'started', key: keyOf(tools, known), tools, children: [...new Set(tools.flatMap(startedBy))] }
}

function listOf(calls: readonly ToolBlock[], held: ReadonlyMap<string, Row>): Row {
  const known = calls.map(({ id }) => held.get(id)).find((row) => row?.kind === 'todos')
  if (known?.kind === 'todos' && isSame(known.calls, calls)) return known
  return { kind: 'todos', key: keyOf(calls, known), calls }
}

/** The key a row had, while the call it is from is still in it: a run is parted by one that turns out to be an edit. */
function keyOf(tools: readonly ToolBlock[], known: Row | undefined): string {
  return tools.find(({ id }) => id === known?.key)?.id ?? (tools[0] as ToolBlock).id
}

function isSame(some: readonly ToolBlock[], others: readonly ToolBlock[]): boolean {
  return some.length === others.length && some.every((tool, index) => tool === others[index])
}
