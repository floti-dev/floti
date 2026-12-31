import { act, renderHook } from '@testing-library/react'
import { beforeEach, expect, it, vi } from 'vitest'
import { RequestFailed } from '@floti/core/chat'
import type { SessionActivityState, SessionRecord } from '@floti/core/types'
import { FakeConnection, reconnectingReach } from '../../../../../test/fake-connection'
import { HostRequestError } from '../../../../shared/host/client'
import { createChatsAdapter, type ChatsAdapter } from '../host/chats'

const { invoke, hosts } = vi.hoisted(() => ({ invoke: vi.fn(), hosts: new Map<string, unknown>() }))
vi.mock('../bridge', () => ({ desktop: { invoke }, hostChats: (host: string) => hosts.get(host), bridgeFor: vi.fn() }))
const { sessionChats, useSessionChat } = await import('./useSessionChat')

const session = (more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id: 7, name: 'clip', label: null, cwd: 'C:/work/cove', status: 'running', backend: 'claude-code', ...more }) as SessionRecord
const activity = (more: Partial<SessionActivityState> = {}): SessionActivityState => ({ id: 7, activity: 'busy', waitingFor: null, message: null, claudeSessionId: null, ...more })
const PROMPT = { id: 'p1', tool: 'Bash', action: 'run', text: 'ls', answers: ['allowOnce', 'deny'] } as const
const waiting = (id = 'p1') => activity({ activity: 'waiting', prompt: { ...PROMPT, id, answers: ['allowOnce', 'deny'] } })

let connection: FakeConnection
let reach: ReturnType<typeof reconnectingReach>
const turn = () => act(async () => void (await new Promise((done) => setImmediate(done))))

beforeEach(async () => {
  invoke.mockReset()
  sessionChats.close('local', 7)
  connection = new FakeConnection(undefined, { major: 4, minor: 25 })
  reach = reconnectingReach(connection)
  const chats: ChatsAdapter = createChatsAdapter(reach)
  hosts.set('local', chats)
  await reach.connection()
  window.matchMedia = vi.fn(() => ({ matches: false })) as unknown as typeof window.matchMedia
})

function open(more: Partial<Parameters<typeof useSessionChat>[0]> = {}) {
  const onTerminal = vi.fn()
  const given = {
    host: 'local',
    session: session(),
    agent: { backend: 'claude-code', name: 'Claude Code' },
    project: 'cove',
    activity: activity(),
    since: 1,
    artifacts: null,
    childSessions: new Map(),
    linkedPages: null,
    main: true,
    onResume: null,
    onTerminal,
    onOpenArtifact: vi.fn(),
    onOpenChild: vi.fn(),
    onOpenFile: vi.fn(),
    onOpenLinked: vi.fn(),
    ...more
  }
  return { onTerminal, given, ...renderHook((props: typeof given) => useSessionChat(props), { initialProps: given }) }
}

it('follows the conversation and the queue, and sends what is written', async () => {
  connection.answer('session:enqueue', () => ({ messageId: 3 }))
  const { result } = open()
  await turn()
  act(() => {
    connection.snapshot('session:conversation', { state: 'ready', conversationId: 'c', hasEarlier: false, blocks: [{ kind: 'user', id: 'u', at: 1, text: 'Go' }] })
    connection.snapshot('session:messages', [])
  })
  expect(result.current.conversation.rows.map(({ key }) => key)).toEqual(['u'])
  expect(result.current.status).toEqual({ state: 'working', since: 1 })
  act(() => result.current.actions.onWrite('Then the export'))
  act(() => result.current.actions.onSend())
  await turn()
  expect(connection.payloads('session:enqueue')).toEqual([expect.objectContaining({ hostSessionId: 7, text: 'Then the export' })])
  expect(result.current.outbox).toMatchObject({ draft: '', sends: 1, items: [{ text: 'Then the export' }] })
})

it('lets go what was given during a turn that ended while the chat was not on show', async () => {
  connection.answer('session:sendNow', () => ({ sent: true }))
  const { result, unmount, given } = open()
  await turn()
  const message = { id: 3, text: '/compact', at: 1, state: 'queued', waitsFor: 'working', canSendNow: true } as const
  act(() => {
    connection.snapshot('session:conversation', { state: 'ready', conversationId: 'c', hasEarlier: false, blocks: [] })
    connection.snapshot('session:messages', [message])
  })
  act(() => result.current.actions.onSendNow(result.current.outbox.items[0]?.key ?? ''))
  await turn()
  act(() => connection.push('session:messages', [{ id: 3, text: '/compact', at: 1, state: 'sent', waitsFor: null }]))
  expect(result.current.outbox.items).toMatchObject([{ standing: 'sent', duringTurn: true }])
  unmount()
  sessionChats.does('studio', new Map([[7, activity({ activity: 'idle' })]]))
  sessionChats.does('local', new Map([[7, waiting()]]))
  expect(sessionChats.of('local', 7).outbox.view.get().items).toHaveLength(1)
  sessionChats.does('local', new Map([[7, activity({ activity: 'idle' })]]))
  sessionChats.does('local', new Map([[7, activity()]]))
  expect(renderHook(() => useSessionChat(given)).result.current.outbox.items).toEqual([])
})

it('says the model, the project, the branch and the context, as each changes', async () => {
  const { result } = open({ session: session({ branch: 'main' }) })
  await turn()
  expect(result.current.facts).toEqual({ model: null, project: 'cove', branch: 'main', context: null })
  const using = { model: 'claude-opus-5-6', context: { tokens: 620_000, window: 1_000_000 } }
  act(() => connection.snapshot('session:conversation', { state: 'ready', conversationId: 'c', hasEarlier: false, blocks: [], using }))
  expect(result.current.facts).toEqual({ model: 'Opus 5.6', project: 'cove', branch: 'main', context: { says: 'Context 62%', tone: 'quiet' } })
  act(() => connection.push('session:conversation', { event: 'append', blocks: [], using: { model: 'other', context: { tokens: 84_000 } } }))
  expect(result.current.facts).toMatchObject({ model: 'other', context: { says: 'Context 84k' } })
})

it('keeps the draft and the place read to while the terminal is on show', async () => {
  const first = open()
  await turn()
  act(() => first.result.current.actions.onWrite('Half a'))
  first.result.current.place.readAt({ key: 'u', top: -12 })
  first.unmount()
  const { result } = open()
  expect(result.current.outbox.draft).toBe('Half a')
  expect(result.current.place.at).toEqual({ key: 'u', top: -12 })
})

it('shows the terminal for a command whose result only its screen has', async () => {
  connection
    .answer('session:commands', () => [
      { name: 'status', aliases: [], description: null, opensScreen: true },
      { name: 'compact', aliases: [], description: null, opensScreen: false }
    ])
    .answer('session:enqueue', () => ({ messageId: 3 }))
  const { result, onTerminal } = open()
  act(() => result.current.actions.onWrite('/'))
  await turn()
  expect(result.current.commands.map(({ name }) => name)).toEqual(['status', 'compact'])
  act(() => result.current.actions.onWrite('/compact'))
  act(() => result.current.actions.onSend())
  expect(onTerminal).not.toHaveBeenCalled()
  act(() => result.current.actions.onWrite('/status'))
  await turn()
  act(() => result.current.actions.onSend())
  expect(onTerminal).toHaveBeenCalledTimes(1)
})

it('answers a request only while the session waits on it, and once', async () => {
  connection.answer('session:answerPrompt', () => ({}))
  vi.spyOn(Date, 'now').mockReturnValue(1_000)
  const { result, rerender, given } = open({ activity: waiting() })
  expect(result.current.request?.state.standing).toBe('open')
  vi.spyOn(Date, 'now').mockReturnValue(5_000)
  act(() => result.current.actions.onAnswer({ ...PROMPT, answers: ['allowOnce', 'deny'] }, 'allowOnce'))
  act(() => result.current.actions.onAnswer({ ...PROMPT, answers: ['allowOnce', 'deny'] }, 'deny'))
  await turn()
  vi.restoreAllMocks()
  expect(connection.payloads('session:answerPrompt')).toEqual([{ hostSessionId: 7, promptId: 'p1', answer: 'allowOnce' }])
  expect(result.current.request).toBeNull()
  rerender({ ...given, activity: waiting('p2') })
  expect(result.current.request?.prompt.id).toBe('p2')
  rerender({ ...given, activity: activity() })
  expect(result.current.request).toBeNull()
  rerender({ ...given, activity: activity({ activity: 'waiting', waitingFor: 'question' }) })
  expect(result.current.asks).toBe('Waiting on a question')
})

it('stops the agent, and offers it no more to a program with no key for it', async () => {
  connection.answer('session:interrupt', () => {
    throw new HostRequestError('session:interrupt', 'failed', 'It has no key for that.')
  })
  const { result } = open()
  expect(result.current.stop).toBe('ready')
  act(() => result.current.actions.onStop())
  expect(result.current.stop).toBe('held')
  await turn()
  expect(connection.payloads('session:interrupt')).toEqual([{ hostSessionId: 7 }])
  expect(result.current.stop).toBeNull()
})

it('writes a chosen file’s path in the message, on this computer alone', async () => {
  invoke.mockResolvedValue({ path: 'C:/work/my notes.md' })
  const { result } = open()
  act(() => result.current.actions.onWrite('Read'))
  act(() => result.current.actions.onAddFile?.())
  await turn()
  expect(result.current.outbox.draft).toBe('Read "C:/work/my notes.md" ')
  hosts.set('studio', hosts.get('local'))
  expect(open({ host: 'studio' }).result.current.actions.onAddFile).toBeUndefined()
  sessionChats.close('studio', 7)
})

it('cannot be written to while its host is away, and keeps the draft', async () => {
  const { result } = open()
  act(() => result.current.actions.onWrite('Wait'))
  act(() => reach.lose({ planned: false, restarts: false }))
  await turn()
  expect(result.current.live).toBe(false)
  act(() => result.current.actions.onSend())
  expect(result.current.outbox.draft).toBe('Wait')
  await expect(sessionChats.of('local', 7).host.ask('session:interrupt', { hostSessionId: 7 })).rejects.toBeInstanceOf(RequestFailed)
})

it('gives a resumed session what was written and not sent', () => {
  const { result } = open()
  act(() => result.current.actions.onWrite('Still this'))
  sessionChats.resumed('local', 7, 9)
  expect(sessionChats.of('local', 9).outbox.view.get().draft).toBe('Still this')
  sessionChats.close('local', 9)
})

it('says how a session ended, and takes no message for it', () => {
  const onResume = vi.fn()
  const { result } = open({ session: session({ status: 'exited', exitCode: 0 }), onResume })
  expect(result.current.ended).toEqual({ says: 'Session exited with code 0', onResume })
  expect(result.current).toMatchObject({ live: false, status: null, stop: null })
})

it('says what a local model does before it answers', async () => {
  const { result, given, rerender } = open()
  await turn()
  rerender({ ...given, activity: activity({ doing: { kind: 'loadingModel', model: 'Finch Code 8B' } }) })
  expect(result.current.status).toEqual({ state: 'working', since: 1, doing: { kind: 'loadingModel', model: 'Finch Code 8B' } })
})
