import { describe, expect, it } from 'vitest'
import type {
  ConversationBlock,
  ConversationPage,
  ConversationSnapshot,
  SessionPrompt
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { FakeClock, settle } from './chat.testkit'
import { Conversation, DRAWN, PAGE } from './conversation'
import { UNIT_MS, WHOLE_MS } from './reveal'

const user = (id: string, text = id): ConversationBlock => ({ id, at: 1, kind: 'user', text })
const says = (id: string, text = id): ConversationBlock => ({ id, at: 1, kind: 'assistant', text })
const tool = (id: string, state: 'running' | 'done' = 'done'): ConversationBlock => ({
  id,
  at: 1,
  kind: 'tool',
  name: 'Read',
  summary: 'src/checkout.ts',
  state,
  output: null
})
const words = (count: number) => Array.from({ length: count }, (_, n) => `word${n}`).join(' ')
const ready = (blocks: ConversationBlock[], more: Partial<ConversationSnapshot> = {}): ConversationSnapshot => ({
  state: 'ready',
  conversationId: 'c1',
  blocks,
  hasEarlier: false,
  ...more
})
const many = (from: number, count: number) => Array.from({ length: count }, (_, n) => says(`b${from + n}`))

function open() {
  const clock = new FakeClock()
  const asked: { id: string; answer: (page: ConversationPage) => void; fail: () => void }[] = []
  const conversation = new Conversation({
    clock,
    before: (id) =>
      new Promise((answer, reject) => asked.push({ id, answer, fail: () => reject(new Error('refused')) }))
  })
  const rows = () =>
    conversation.view.get().rows.map((row) => (row.kind === 'tools' ? row.tools.map(({ id }) => id) : row.key))
  return { clock, asked, conversation, rows, view: () => conversation.view.get() }
}

const edit = (id: string, path: string, added: number, state: 'running' | 'done' = 'done'): ConversationBlock => ({
  ...(tool(id, state) as Extract<ConversationBlock, { kind: 'tool' }>),
  ...(state === 'done' && { edits: [{ path, change: 'changed' as const, added, removed: 1, hunks: [], truncated: true }] })
})
const changedBefore = (path: string, added: number) => ({
  edits: [{ path, change: 'changed' as const, added, removed: 0, hunks: [], truncated: true }],
  todos: [{ text: 'Old', state: 'now' as const }]
})

it('follows the model and its context, which change with what is said or alone', () => {
  const { conversation, rows } = open()
  const using = () => conversation.using.get()
  expect(using()).toBeNull()
  const first = { model: 'claude-opus-5', context: { tokens: 10, window: 100 } }
  conversation.snapshot(ready([user('u1')], { using: first }))
  expect(using()).toEqual(first)
  conversation.event({ event: 'append', blocks: [says('a1')] })
  expect(using()).toEqual(first)
  const next = { model: 'claude-sonnet-5', context: { tokens: 4 } }
  conversation.event({ event: 'append', blocks: [], using: next })
  expect(using()).toEqual(next)
  expect(rows()).toEqual(['u1', 'a1'])
  // An older host, or another conversation, says nothing of it.
  conversation.event({ event: 'reset', snapshot: ready([]) })
  expect(using()).toBeNull()
})

describe('what a conversation came to', () => {
  const lines = (conversation: Conversation) => conversation.work.get().edits.map(({ path, added }) => `${path} ${added}`)

  it('counts what the host says was before, and from there each call once, whatever pages are read', async () => {
    const { conversation, asked } = open()
    const before = changedBefore('a.ts', 5)
    conversation.snapshot(ready([edit('t2', 'b.ts', 2), tool('t3', 'running')], { hasEarlier: true, before }))
    expect(conversation.work.get()).toMatchObject({ whole: true, todos: before.todos })
    // Its host lets the first ones go meanwhile, and says nothing of it.
    conversation.event({ event: 'append', blocks: many(10, 300) })
    conversation.event({ event: 'update', block: edit('t3', 'c.ts', 3) })
    expect(lines(conversation)).toEqual(['a.ts 5', 'b.ts 2', 'c.ts 3'])
    while (asked.length === 0) conversation.showEarlier()
    asked[0]?.answer({ blocks: [tool('t0', 'running'), edit('t1', 'a.ts', 5)], hasEarlier: false })
    await settle()
    expect(lines(conversation)).toEqual(['a.ts 5', 'b.ts 2', 'c.ts 3'])
    // Two from before it were still running then: one is here by now.
    conversation.event({ event: 'update', block: edit('t0', 'd.ts', 4) })
    conversation.event({ event: 'update', block: edit('gone', 'e.ts', 6) })
    expect(lines(conversation).sort()).toEqual(['a.ts 5', 'b.ts 2', 'c.ts 3', 'd.ts 4', 'e.ts 6'])
  })

  it('takes a snapshot after a reconnect in place of what was counted', () => {
    const { conversation } = open()
    conversation.snapshot(ready([edit('t1', 'a.ts', 1), edit('t2', 'b.ts', 2)], { hasEarlier: true, before: changedBefore('z.ts', 9) }))
    conversation.event({ event: 'update', block: edit('gone', 'y.ts', 4) })
    const held = { edits: [...changedBefore('z.ts', 9).edits, ...changedBefore('y.ts', 4).edits, ...changedBefore('a.ts', 1).edits], todos: [] }
    conversation.snapshot(ready([edit('t2', 'b.ts', 2)], { hasEarlier: true, before: held }))
    expect(lines(conversation)).toEqual(['z.ts 9', 'y.ts 4', 'a.ts 1', 'b.ts 2'])
  })

  it('says that it is not all of it only where a host leaves out what was before', () => {
    const { conversation } = open()
    conversation.snapshot(ready([edit('t1', 'a.ts', 1)], { hasEarlier: true }))
    expect(conversation.work.get().whole).toBe(false)
    conversation.snapshot(ready([edit('t1', 'a.ts', 1)]))
    expect(conversation.work.get().whole).toBe(true)
  })
})

describe('what the host says of a conversation', () => {
  it('tells nothing recorded yet, not read and not told yet apart', () => {
    const { conversation, view } = open()
    expect(view().phase).toBe('loading')
    conversation.snapshot(ready([], { state: 'none', conversationId: null }))
    expect(view().phase).toBe('none')
    conversation.event({ event: 'reset', snapshot: ready([], { state: 'unknown' }) })
    expect(view().phase).toBe('unknown')
  })

  it('is not read when the host refuses it, and keeps what was read before', () => {
    const first = open()
    first.conversation.refused()
    expect(first.view().phase).toBe('unknown')
    const second = open()
    second.conversation.snapshot(ready([user('a')]))
    second.conversation.refused()
    expect(second.view().phase).toBe('ready')
    expect(second.rows()).toEqual(['a'])
  })

  it('changes the block an update names, and leaves one it does not hold', () => {
    const { conversation, view } = open()
    conversation.snapshot(ready([user('a'), tool('t', 'running')]))
    const before = view()
    conversation.event({ event: 'update', block: tool('gone') })
    expect(view()).toBe(before)
    conversation.event({ event: 'update', block: tool('t', 'done') })
    expect(view().rows[1]).toMatchObject({ tools: [{ id: 't', state: 'done' }] })
    expect(view().rows[0]).toBe(before.rows[0])
  })

  it('takes a reset to another conversation in place of everything', () => {
    const { conversation, rows } = open()
    conversation.snapshot(ready([user('a'), says('b')]))
    conversation.event({ event: 'reset', snapshot: ready([user('x'), says('y')], { conversationId: 'c2' }) })
    expect(rows()).toEqual(['x', 'y'])
    expect(conversation.revealing.get()).toBeNull()
  })
})

describe('runs of tool calls', () => {
  it('are one row, which keeps its key as it grows at either end', async () => {
    const { conversation, rows, view, asked } = open()
    conversation.snapshot(ready([tool('t2'), tool('t3')], { hasEarlier: true }))
    const key = view().rows[0]?.key
    conversation.event({ event: 'append', blocks: [tool('t4')] })
    conversation.showEarlier()
    asked[0]?.answer({ blocks: [user('a'), tool('t1')], hasEarlier: false })
    await settle()
    expect(rows()).toEqual(['a', ['t1', 't2', 't3', 't4']])
    expect(view().rows[1]?.key).toBe(key)
  })

  it('are never cut by how far back the chat is drawn', () => {
    const { conversation, rows } = open()
    const run = Array.from({ length: DRAWN + 10 }, (_, n) => tool(`t${n}`))
    conversation.snapshot(ready([says('a'), says('b'), ...run]))
    expect(rows()).toEqual([run.map(({ id }) => id)])
  })

  it('end at an edit, so many edits are not drawn all at once', () => {
    const { conversation, rows } = open()
    const edits = [{ path: 'a.ts', change: 'changed' as const, added: 1, removed: 0, hunks: [], truncated: false }]
    const all = Array.from({ length: DRAWN + 10 }, (_, n) => ({ ...tool(`t${n}`), edits }))
    conversation.snapshot(ready(all))
    expect(rows()).toHaveLength(DRAWN)
  })
})

describe('a prompt answered from here', () => {
  const prompt: SessionPrompt = { id: 'p', action: 'run', tool: 'Bash', text: 'ls', answers: ['allowOnce', 'deny'] }

  it('is a line of the conversation that comes in once, and stays through a reconnect', () => {
    const { conversation, rows } = open()
    conversation.snapshot(ready([user('a'), tool('t', 'running')]))
    conversation.answered(prompt, 'allowOnce')
    expect(rows()).toEqual(['a', ['t'], 'answer p'])
    expect([conversation.enters('answer p'), conversation.enters('answer p')]).toEqual([true, false])
    conversation.snapshot(ready([user('a'), tool('t'), user('b')]))
    expect(rows()).toEqual(['a', ['t'], 'answer p', 'b'])
  })

  it('goes with the conversation it was in', () => {
    const { conversation, rows } = open()
    conversation.snapshot(ready([]))
    conversation.answered(prompt, 'deny')
    expect(rows()).toEqual(['answer p'])
    conversation.event({ event: 'reset', snapshot: ready([user('x')], { conversationId: 'c2' }) })
    expect(rows()).toEqual(['x'])
  })
})

describe('further back', () => {
  it('draws what is here first, then asks the host for the page before', async () => {
    const { conversation, rows, view, asked } = open()
    conversation.snapshot(ready(many(200, DRAWN + 5), { hasEarlier: true }))
    expect(rows()).toHaveLength(DRAWN)
    conversation.showEarlier()
    expect(rows()).toHaveLength(DRAWN + 5)
    expect(asked).toHaveLength(0)
    conversation.showEarlier()
    conversation.showEarlier()
    expect(asked.map(({ id }) => id)).toEqual(['b200'])
    expect(view().earlier).toBe('loading')
    asked[0]?.answer({ blocks: many(0, PAGE), hasEarlier: false })
    await settle()
    expect(rows()).toHaveLength(2 * DRAWN + 5)
    expect(rows().at(-1)).toBe(`b${200 + DRAWN + 4}`)
    expect(view().earlier).toBe('more')
  })

  it('draws only the end again when asked, with a page on its way too', async () => {
    const { conversation, rows, view, asked } = open()
    conversation.snapshot(ready(many(200, DRAWN + 5), { hasEarlier: true }))
    conversation.showEarlier()
    conversation.showEarlier()
    conversation.showLatest()
    asked[0]?.answer({ blocks: many(0, PAGE), hasEarlier: false })
    await settle()
    expect(rows()).toHaveLength(DRAWN)
    expect(rows().at(-1)).toBe(`b${200 + DRAWN + 4}`)
    expect(view().earlier).toBe('more')
  })

  it('says a page failed, and asks again', async () => {
    const { conversation, view, asked } = open()
    conversation.snapshot(ready([says('b')], { hasEarlier: true }))
    conversation.showEarlier()
    asked[0]?.fail()
    await settle()
    expect(view().earlier).toBe('failed')
    conversation.showEarlier()
    asked[1]?.answer({ blocks: [says('a')], hasEarlier: false })
    await settle()
    expect(view().earlier).toBe('none')
  })

  it('keeps a change that came while the page with its block was on its way', async () => {
    const { conversation, view, asked } = open()
    conversation.snapshot(ready([says('b')], { hasEarlier: true }))
    conversation.showEarlier()
    conversation.event({ event: 'update', block: tool('t', 'done') })
    asked[0]?.answer({ blocks: [tool('t', 'running')], hasEarlier: false })
    await settle()
    expect(view().rows[0]).toMatchObject({ tools: [{ state: 'done' }] })
  })

  it('drops a page of the conversation the session has left', async () => {
    const { conversation, rows, asked } = open()
    conversation.snapshot(ready([says('b')], { hasEarlier: true }))
    conversation.showEarlier()
    conversation.event({ event: 'reset', snapshot: ready([user('x')], { conversationId: 'c2' }) })
    asked[0]?.answer({ blocks: [says('a')], hasEarlier: false })
    await settle()
    expect(rows()).toEqual(['x'])
  })
})

describe('shown as typed', () => {
  it('shows what was there when it opened at once', () => {
    const { conversation, rows } = open()
    conversation.snapshot(ready([user('a'), says('b', words(50))]))
    expect(rows()).toEqual(['a', 'b'])
    expect(conversation.revealing.get()).toBeNull()
    expect(conversation.enters('b')).toBe(false)
  })

  it('shows a short answer a word at a time, and what follows after it', async () => {
    const { clock, conversation, rows } = open()
    conversation.snapshot(ready([user('a')]))
    conversation.event({ event: 'append', blocks: [says('b', words(10))] })
    conversation.event({ event: 'append', blocks: [tool('t')] })
    expect(rows()).toEqual(['a', 'b'])
    expect(conversation.revealing.get()).toEqual({ id: 'b', units: 1 })
    await clock.step(UNIT_MS * 5)
    expect(conversation.revealing.get()).toEqual({ id: 'b', units: 5 })
    await clock.step(UNIT_MS * 6)
    expect(rows()).toEqual(['a', 'b', ['t']])
    expect(conversation.revealing.get()).toBeNull()
    expect(clock.waiting).toBe(0)
  })

  it('shows a long one, and all that waits, in about a second and a half', async () => {
    const { clock, conversation, rows } = open()
    conversation.snapshot(ready([user('a')]))
    conversation.event({ event: 'append', blocks: [says('b', words(4_000)), says('c', words(1_000))] })
    await clock.step(WHOLE_MS / 2)
    expect(rows()).toEqual(['a', 'b'])
    await clock.step(WHOLE_MS / 2 + 50)
    expect(rows()).toEqual(['a', 'b', 'c'])
    expect(conversation.revealing.get()).toBeNull()
  })

  it('shows it all when asked, and at once with motion off', () => {
    const { clock, conversation, rows } = open()
    conversation.snapshot(ready([user('a')]))
    conversation.event({ event: 'append', blocks: [says('b', words(100)), says('c', words(100))] })
    conversation.showAll()
    expect(rows()).toEqual(['a', 'b', 'c'])
    conversation.setMotion(false)
    conversation.event({ event: 'append', blocks: [says('d', words(100))] })
    expect(rows()).toEqual(['a', 'b', 'c', 'd'])
    expect(conversation.enters('d')).toBe(false)
    expect(clock.waiting).toBe(0)
  })

  it('moves a row that came in once', () => {
    const { conversation } = open()
    conversation.snapshot(ready([]))
    conversation.event({ event: 'append', blocks: [user('a')] })
    expect(conversation.enters('a')).toBe(true)
    expect(conversation.enters('a')).toBe(false)
  })

  it('shows the first words of a conversation that had none as typed', () => {
    const { conversation, rows } = open()
    conversation.snapshot(ready([], { state: 'none', conversationId: null }))
    conversation.event({ event: 'reset', snapshot: ready([user('a'), says('b', words(20))]) })
    expect(rows()).toEqual(['a', 'b'])
    expect(conversation.revealing.get()).toEqual({ id: 'b', units: 1 })
  })

  it('shows a conversation that was resumed at once', () => {
    const { conversation, rows } = open()
    conversation.snapshot(ready([], { state: 'none', conversationId: null }))
    conversation.event({ event: 'reset', snapshot: ready([user('a'), says('b'), user('c'), says('d', words(20))]) })
    expect(rows()).toEqual(['a', 'b', 'c', 'd'])
    expect(conversation.revealing.get()).toBeNull()
  })
})

describe('after a reconnect', () => {
  it('replays nothing, and keeps what was read from before', async () => {
    const { conversation, rows, asked } = open()
    conversation.snapshot(ready([says('b'), says('c')], { hasEarlier: true }))
    conversation.showEarlier()
    asked[0]?.answer({ blocks: [says('a')], hasEarlier: false })
    await settle()
    conversation.event({ event: 'append', blocks: [says('d', words(100))] })
    conversation.snapshot(ready([says('c'), says('d', words(100)), says('e', words(100))], { hasEarlier: true }))
    expect(rows()).toEqual(['a', 'b', 'c', 'd', 'e'])
    expect(conversation.revealing.get()).toBeNull()
    expect(conversation.enters('d')).toBe(false)
    expect(conversation.view.get().earlier).toBe('none')
  })

  it('reads again the tools that were still running before what the host tells', async () => {
    const { conversation, view, asked } = open()
    conversation.snapshot(ready([tool('t1', 'running'), says('a'), tool('t2', 'running'), says('b')]))
    conversation.snapshot(ready([says('b')], { hasEarlier: true }))
    asked[0]?.answer({ blocks: [says('a'), tool('t2')], hasEarlier: true })
    await settle()
    asked[1]?.answer({ blocks: [tool('t1')], hasEarlier: false })
    await settle()
    expect(asked.map(({ id }) => id)).toEqual(['b', 'a'])
    expect(view().rows[0]).toMatchObject({ tools: [{ id: 't1', state: 'done' }] })
    expect(view().rows[2]).toMatchObject({ tools: [{ id: 't2', state: 'done' }] })
  })

  it('starts over where more was said than one snapshot holds', () => {
    const { conversation, rows, view } = open()
    conversation.snapshot(ready([says('a'), says('b')]))
    conversation.snapshot(ready([says('y'), says('z')], { hasEarlier: true }))
    expect(rows()).toEqual(['y', 'z'])
    expect(view().earlier).toBe('more')
  })
})
