import { describe, expect, it } from 'vitest'
import type {
  ConversationBlock,
  FileEdit,
  SessionPrompt,
  TodoState
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { lastOf } from './outbox'
import { type Answered, gapOver, isNamed, namedOnce, type Row, rowsOf, startedBy, type ToolBlock } from './rows'

const user = (id: string): ConversationBlock => ({ id, at: 1, kind: 'user', text: id })
const tool = (id: string, more: Partial<ToolBlock> = {}): ToolBlock => ({
  id,
  at: 1,
  kind: 'tool',
  name: 'Tool',
  summary: '',
  state: 'done',
  output: null,
  ...more
})
const FILE: FileEdit = { path: 'src/a.ts', change: 'changed', added: 1, removed: 0, hunks: [], truncated: false }
const edit = (id: string, more: Partial<ToolBlock> = {}) => tool(id, { edits: [FILE], ...more })
const list = (id: string, ...states: TodoState[]) => tool(id, { todos: states.map((state) => ({ text: 'Test it', state })) })
const prompt = (id: string): SessionPrompt => ({ id, action: 'run', tool: 'Bash', text: 'ls', answers: ['allowOnce', 'deny'] })

/** Each row by its kind and what is in it. */
const shape = (rows: readonly Row[]) =>
  rows.map((row) => {
    switch (row.kind) {
      case 'text':
        return row.block.id
      case 'tools':
        return row.tools.map(({ id }) => id)
      case 'started':
        return `started ${row.children.join('+')}`
      case 'edit':
        return `edit ${row.tool.id}`
      case 'artifact':
        return `${row.artifact.id} ${row.artifact.version}`
      case 'todos':
        return `list ${row.calls.map(({ id }) => id).join('+')}`
      case 'answered':
        return row.key
    }
  })

describe('an artifact', () => {
  const published = (id: string, more: Partial<ToolBlock> = {}) => tool(id, { artifact: { id: 'art', version: 2 }, ...more })

  it('stands outside the runs around the call that published it, and one that failed is a plain call', () => {
    const blocks = [tool('a'), published('b'), tool('c'), published('d', { state: 'failed' })]
    const rows = rowsOf(blocks, [])
    expect(shape(rows)).toEqual([['a'], 'art 2', ['c', 'd']])
    expect(rowsOf([...blocks, user('e')], rows)[1]).toBe(rows[1])
    expect([gapOver(rows[0], rows[1] as Row), gapOver(rows[1], rows[2] as Row)]).toEqual(['fromAct', 'toAct'])
  })
})

describe('a call that started child sessions', () => {
  const answer = (name: string) => `Started ${name}.\nname: ${name}\nbackend: codex\nfolder: C:\\work\nbranch: main`
  const calls = (name: string, summary: string, text: string, more: Partial<ToolBlock> = {}) =>
    tool('a', { name, summary, output: { text, truncated: false }, ...more })
  const start = (id: string, name: string, more: Partial<ToolBlock> = {}) => ({ ...calls('mcp__floti-agents__agents_start', 'Draw it', answer(name)), id, ...more })

  it('names them however its agent records the call', () => {
    const wrapped = `Wall time: 0.1 seconds\nOutput:\n${JSON.stringify([{ type: 'text', text: answer('wave.form') }])}`
    const both = `${JSON.stringify({ text: answer('waveform') })}${JSON.stringify({ text: answer('snap-points') })}`
    // Claude Code, Codex, Codex's script, Antigravity, and a shell.
    expect(startedBy(calls('mcp__floti-agents__agents_start', 'Draw it', `${answer('waveform')}\n{"name":"waveform"}`))).toEqual(['waveform'])
    expect(startedBy(calls('mcp__floti_agents__agents_start', 'Draw it', wrapped))).toEqual(['wave.form'])
    expect(startedBy(calls('exec', 'await Promise.all([tools.mcp__floti_agents__agents_start({', both))).toEqual(['waveform', 'snap-points'])
    expect(startedBy(calls('floti-agents/agents_start', 'Draw it', answer('waveform')))).toEqual(['waveform'])
    expect(startedBy(calls('Bash', 'floti agent start --name waveform', answer('waveform')))).toEqual(['waveform'])
  })

  it('is any other call where it cannot be told', () => {
    const tools = 'mcp__floti-agents__agents_start'
    for (const other of [
      calls(tools, '', answer('a'), { state: 'failed' }),
      calls(tools, '', answer('a'), { state: 'running' }),
      calls(tools, '', 'The agent started.'),
      calls(tools, '', answer('a').replace('Started', 'Resumed')),
      calls('mcp__floti-agents__agents_run', '', 'Started a.\nname: a\ncommand: pnpm test\nfolder: C:\\work'),
      calls('Bash', 'cat log', answer('a')),
      calls('exec', 'cat agents_start.log', answer('a'))
    ])
      expect(startedBy(other)).toEqual([])
  })

  it('is one row with those beside it, which keeps its key, and stands outside the runs around it', () => {
    const waits = start('c', 'snap', { state: 'running', output: null })
    const before = rowsOf([tool('a'), start('b', 'wave'), waits], [])
    expect(shape(before)).toEqual([['a'], 'started wave', ['c']])
    const blocks = [tool('a'), start('b', 'wave'), start('c', 'snap'), tool('d')]
    const rows = rowsOf(blocks, before)
    expect(shape(rows)).toEqual([['a'], 'started wave+snap', ['d']])
    expect(rows.map(({ key }) => key)).toEqual(['a', 'b', 'd'])
    expect(rowsOf([...blocks, user('u')], rows)[1]).toBe(rows[1])
    expect(lastOf(rows.slice(0, 2))).toBe('c')
  })
})

describe('an edit', () => {
  it('stands outside the runs around it, and one that failed or has no files is a plain call', () => {
    const blocks = [tool('a'), tool('b'), edit('c'), tool('d'), edit('e', { state: 'failed' }), tool('f', { edits: [] })]
    expect(shape(rowsOf(blocks, []))).toEqual([['a', 'b'], 'edit c', ['d', 'e', 'f']])
  })

  it('parts the run it was in once its files are known, and every row has a key of its own', () => {
    const before = rowsOf([tool('a'), tool('b'), tool('c')], [])
    const parted = rowsOf([edit('a'), tool('b'), edit('c')], before)
    expect(shape(parted)).toEqual(['edit a', ['b'], 'edit c'])
    expect(parted.map(({ key }) => key)).toEqual(['a', 'b', 'c'])
    const middle = rowsOf([tool('a'), edit('b'), tool('c')], before)
    expect(middle.map(({ key }) => key)).toEqual(['a', 'b', 'c'])
  })

  it('is the same row until it changes', () => {
    const blocks = [edit('a'), user('u')]
    const before = rowsOf(blocks, [])
    const after = rowsOf([edit('a', { state: 'running' }), blocks[1] as ConversationBlock], before)
    expect(rowsOf(blocks, before)).toEqual(before)
    expect(rowsOf(blocks, before)[0]).toBe(before[0])
    expect(after[0]).not.toBe(before[0])
    expect(after[1]).toBe(before[1])
  })
})

describe('the to-do list', () => {
  it('is one card where the turn first wrote it, with the latest list, and keeps its key', () => {
    const first = [user('u'), list('t1', 'now', 'pending'), tool('a')]
    const before = rowsOf(first, [])
    const rows = rowsOf([...first, list('t2', 'done', 'now'), tool('b')], before)
    expect(shape(before)).toEqual(['u', 'list t1', ['a']])
    // What wrote it again draws nothing, and parts no run.
    expect(shape(rows)).toEqual(['u', 'list t1+t2', ['a', 'b']])
    expect(rows[1]?.key).toBe(before[1]?.key)
    expect(rows[1]).toMatchObject({ calls: [{}, { todos: [{ state: 'done' }, { state: 'now' }] }] })
    expect(lastOf(rowsOf([list('t1', 'now'), list('t2', 'done')], []))).toBe('t2')
  })

  it('is a plain call in an earlier turn', () => {
    const blocks = [user('u1'), list('t1', 'now'), tool('a'), user('u2'), list('t2', 'done')]
    expect(shape(rowsOf(blocks, []))).toEqual(['u1', ['t1', 'a'], 'u2', 'list t2'])
    // One that is not written again stays where it is.
    expect(shape(rowsOf(blocks.slice(0, 4), []))).toEqual(['u1', 'list t1', ['a'], 'u2'])
  })

  it('draws nothing when it is empty, and the last one stays', () => {
    expect(shape(rowsOf([tool('a'), list('t1')], []))).toEqual([['a']])
    expect(shape(rowsOf([list('t1', 'done'), list('t2')], []))).toEqual(['list t1'])
  })
})

describe('an answered prompt', () => {
  it('is a line after what there was, and parts the run it came in', () => {
    const answered = { prompt: prompt('p'), answer: 'allowOnce', after: 'a' } as const
    const before = rowsOf([tool('a')], [], [answered])
    const rows = rowsOf([tool('a'), tool('b')], before, [answered])
    expect(shape(rows)).toEqual([['a'], 'answer p', ['b']])
    expect(rows[1]).toBe(before[1])
    // The conversation has not gone on by it.
    expect(lastOf(before)).toBe('a')
  })

  it('gives way to the row of the edit it allowed, and to no other', () => {
    const asked: SessionPrompt = { ...prompt('p'), action: 'edit', tool: 'Write', text: 'C:\\Work\\src\\a.ts' }
    const allowed = { prompt: asked, answer: 'allowOnce', after: 'a' } as const
    const shapeOf = (blocks: ConversationBlock[], answered: Answered = allowed) => shape(rowsOf(blocks, [], [answered]))
    // Asked before the call was told, or while it stood there.
    expect(shapeOf([tool('a'), edit('b')])).toEqual([['a'], 'edit b'])
    expect(shapeOf([edit('a')])).toEqual(['edit a'])
    expect(shapeOf([edit('a')], { ...allowed, after: null })).toEqual(['edit a'])
    // Not there yet, of another file, failed, or of a later turn.
    expect(shapeOf([tool('a')])).toEqual([['a'], 'answer p'])
    expect(shapeOf([edit('a', { edits: [{ ...FILE, path: 'src/ba.ts' }] })])).toEqual(['edit a', 'answer p'])
    expect(shapeOf([edit('a', { state: 'failed' })])).toEqual([['a'], 'answer p'])
    expect(shapeOf([tool('a'), user('u'), edit('b')])).toEqual([['a'], 'answer p', 'u', 'edit b'])
    // What was denied is said, whatever was changed after.
    expect(shapeOf([tool('a'), edit('b')], { ...allowed, answer: 'deny' })).toEqual([['a'], 'answer p', 'edit b'])
  })

  it('is not drawn while what it came after is not', () => {
    const answered = { prompt: prompt('p'), answer: 'deny', after: 'a' } as const
    expect(shape(rowsOf([tool('b')], [], [answered]))).toEqual([['b']])
  })
})

describe('what stands over a row', () => {
  const said = (id: string, kind: 'user' | 'assistant' | 'thinking'): ConversationBlock => ({ id, at: 1, kind, text: id })
  const rows = rowsOf(
    [said('asked', 'user'), said('thought', 'thinking'), tool('ran'), said('answer', 'assistant'), said('more', 'assistant'), list('list', 'now')],
    []
  )
  const over = <T,>(of: (before: Row | undefined, row: Row) => T) => rows.map((row, index) => of(rows[index - 1], row))

  it('is less room between what was done than between what was said', () => {
    expect(over(gapOver)).toEqual(['none', 'toAct', 'none', 'fromAct', 'apart', 'apart'])
  })

  it('is the agent’s name, once over answers that go straight on', () => {
    expect(over(isNamed)).toEqual([false, false, false, true, false, false])
  })
})

it('names the agent once a turn, whatever it did between its answers', () => {
  const says = (id: string): ConversationBlock => ({ id, at: 1, kind: 'assistant', text: id })
  const rows = rowsOf([says('a'), user('u'), tool('t'), says('b'), edit('e'), says('c'), user('v'), says('d')], [])
  expect([...namedOnce(rows)]).toEqual(['a', 'b', 'd'])
})
