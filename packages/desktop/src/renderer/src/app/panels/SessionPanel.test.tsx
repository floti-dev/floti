import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, it, vi } from 'vitest'
import { sessionFamilies, type SessionActivityState, type SessionPrompt, type SessionRecord } from '@floti/core/types'
import { FakeConnection, reconnectingReach } from '../../../../../test/fake-connection'
import { bridge } from '../bridge.testkit'
import { createChatsAdapter } from '../host/chats'
import type { SessionPanelProps } from './SessionPanel'

const { hosts } = vi.hoisted(() => ({ hosts: new Map<string, unknown>() }))
vi.mock('../bridge', async () => ({ ...(await import('../bridge.testkit')), hostChats: (host: string) => hosts.get(host) }))
vi.mock('../TerminalPane', () => ({ TerminalPane: ({ session }: { session: SessionRecord }) => <p>Terminal of {session.name}</p> }))
const { SessionPanel, sideSwitch, viewSwitch } = await import('./SessionPanel')
const { sessionChats } = await import('../chat/useSessionChat')

const record = (id: number, more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id, name: `worker-${String(id)}`, status: 'running', backend: 'codex', cwd: 'C:/work', startedAt: '2026-12-27T00:00:00Z', ...more }) as SessionRecord
const lead = record(1)
const child = record(2, { parentId: 1, parentName: 'worker-1' })
const PROMPT = { id: 'p1', action: 'run', tool: 'Bash', text: 'pnpm test', answers: ['allowOnce', 'deny'] } as unknown as SessionPrompt
const waiting = (id: number): SessionActivityState => ({ id, activity: 'waiting', waitingFor: null, message: null, claudeSessionId: null, prompt: PROMPT })
const isMain = (name: RegExp) => screen.getByRole('button', { name }).className.includes('bg-main')

const props = (more: Partial<SessionPanelProps> = {}): SessionPanelProps => ({
  host: 'local',
  session: lead,
  project: 'cove',
  focused: true,
  view: 'chat',
  terminal: { windowsBuild: null, onClose: vi.fn() },
  activity: null,
  artifacts: [],
  family: sessionFamilies([lead, child], new Set())[0],
  pages: [],
  side: {
    pages: [],
    publicArtifacts: new Set(),
    iconOf: () => null,
    shown: { artifacts: new Set(), files: new Set(), pages: new Set(), plugins: new Set() },
    resources: new Map(),
    onLook: vi.fn(),
    hidden: false,
    onOffered: vi.fn(),
    onOpenPort: vi.fn()
  },
  nowOf: () => ({ state: 'idle', since: null, message: null }),
  isOpen: () => false,
  now: 0,
  onOpenChild: vi.fn(),
  onOpenPage: vi.fn(),
  onView: vi.fn(),
  onOpenArtifact: vi.fn(),
  onOpenFile: vi.fn(),
  onOpenEdits: vi.fn(),
  onOpenLink: vi.fn(),
  onTrouble: vi.fn(),
  ...more
})

let connection: FakeConnection

beforeEach(async () => {
  bridge.reset()
  bridge.whenUnanswered('pending')
  sessionChats.close('local', 1)
  connection = new FakeConnection(undefined, { major: 4, minor: 25 })
  const reach = reconnectingReach(connection)
  hosts.set('local', createChatsAdapter(reach))
  await reach.connection()
  window.matchMedia = vi.fn(() => ({ matches: false })) as unknown as typeof window.matchMedia
})

it('draws the chat in place of the terminal, with what it started in a line over its box and the keyboard in it', () => {
  const { rerender } = render(<SessionPanel {...props()} />)
  const box = screen.getByRole('textbox', { name: 'Message worker-1' })
  expect(document.activeElement).toBe(box)
  expect(screen.queryByText('Terminal of worker-1')).toBeNull()
  expect(screen.queryByRole('button', { name: /worker-2/ })).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: '1 child session' }))
  expect(screen.getByRole('button', { name: /worker-2/ })).toBeDefined()
  rerender(<SessionPanel {...props({ view: 'terminal' })} />)
  expect(screen.getByText('Terminal of worker-1')).toBeDefined()
  expect(screen.queryByRole('textbox')).toBeNull()
  // Folded, whatever is open in the chat, and as the user left it when they come back.
  expect(screen.queryByRole('button', { name: /worker-2/ })).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: '1 child session' }))
  rerender(<SessionPanel {...props()} />)
  rerender(<SessionPanel {...props({ view: 'terminal' })} />)
  expect(screen.getByRole('button', { name: /worker-2/ })).toBeDefined()
})

it('leaves the keyboard where it is while another panel has it', () => {
  render(<SessionPanel {...props({ focused: false })} />)
  expect(document.activeElement).toBe(document.body)
})

it('has its one main button in the session\u2019s own question before a child\u2019s', () => {
  const nowOf = () => ({ state: 'waiting' as const, since: null, message: null, prompt: PROMPT })
  const { rerender } = render(<SessionPanel {...props({ nowOf })} />)
  expect(isMain(/^Allow once: worker-2/)).toBe(true)
  rerender(<SessionPanel {...props({ nowOf, activity: waiting(1) })} />)
  expect(isMain(/^Allow once: worker-2/)).toBe(false)
  expect(isMain(/^Allow once$/)).toBe(true)
})

it('goes to a child session from the line that says it was started, by the call it was last given', async () => {
  const text = 'Started worker-2.\nname: worker-2\nbackend: codex\nfolder: C:/work\nbranch: main'
  const { rerender } = render(<SessionPanel {...props()} />)
  await act(async () => {
    await Promise.resolve()
    connection.snapshot('session:conversation', {
      state: 'ready',
      conversationId: 'c',
      hasEarlier: false,
      blocks: [{ kind: 'tool', id: 't', at: 1, name: 'mcp__floti_agents__agents_start', summary: 'Draw it', state: 'done', output: { text, truncated: false } }]
    })
  })
  const onOpenChild = vi.fn()
  rerender(<SessionPanel {...props({ onOpenChild })} />)
  await userEvent.click(await screen.findByRole('button', { name: 'Started child session worker-2' }))
  expect(onOpenChild).toHaveBeenCalledWith(2)
})

it('lists what the session and those below it changed, and opens one on its changes', async () => {
  const onOpenEdits = vi.fn()
  render(<SessionPanel {...props({ onOpenEdits })} />)
  const file = { path: 'C:\\work\\src\\a.ts', name: 'src/a.ts', added: 2, removed: 1, deleted: false, at: 1, child: 'worker-2' }
  act(() => connection.snapshot('session:changes', { files: [file], whole: false, unread: 0 }))
  await userEvent.click(screen.getByRole('button', { name: 'Changed files' }))
  act(() => connection.push('session:changes', { files: [{ ...file, added: 5, at: 2 }], gone: [], whole: true, unread: 1 }))
  expect(screen.getByText('1 session couldn’t be read')).toBeDefined()
  act(() => connection.push('session:changes', { files: [], gone: [], whole: true, unread: 0 }))
  expect(screen.getByRole('button', { name: '1 file' })).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'src/a.ts, worker-2, 5 added, 1 removed' }))
  expect(onOpenEdits).toHaveBeenCalledWith('local', lead, { ...file, added: 5, at: 2 })
})

it('lists the files the conversation tells of, by a host from before the others were', async () => {
  const onOpenFile = vi.fn()
  render(<SessionPanel {...props({ onOpenFile })} />)
  const edit = { path: 'C:/work/src/a.ts', change: 'changed' as const, added: 1, removed: 0, hunks: [], truncated: false }
  await act(async () => {
    await Promise.resolve()
    connection.subscriptions.get('session:changes')?.error?.(new Error('Unknown channel.'))
    connection.snapshot('session:conversation', {
      state: 'ready',
      conversationId: 'c',
      hasEarlier: false,
      blocks: [{ kind: 'tool', id: 't', at: 1, name: 'Edit', summary: 'a.ts', state: 'done', output: null, edits: [edit] }]
    })
  })
  await userEvent.click(await screen.findByRole('button', { name: '1 file' }))
  await userEvent.click(screen.getByRole('button', { name: /^src[/\\]a\.ts, 1 added/ }))
  expect(onOpenFile).toHaveBeenCalledWith('local', { id: 1, cwd: 'C:/work' }, 'src/a.ts', null)
})

it('resumes an ended session from its chat, and says why it could not', async () => {
  const onTrouble = vi.fn()
  const onResume = vi.fn(() => Promise.resolve('The folder is gone.'))
  const session = record(1, { status: 'exited', exitCode: 1 })
  render(<SessionPanel {...props({ session, onTrouble, terminal: { windowsBuild: null, onClose: vi.fn(), onResume } })} />)
  expect(screen.getByText('Session exited with code 1')).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'Resume' }))
  expect(onTrouble).toHaveBeenCalledWith('The folder is gone.')
})

it('has one button for the side, which says what it does', () => {
  const onHidden = vi.fn()
  const labels = [false, true].map((hidden) => {
    const action = sideSwitch(hidden, onHidden)
    if ('onPress' in action) action.onPress()
    return action.label
  })
  expect(labels).toEqual(['Hide side', 'Show side'])
  expect(onHidden.mock.calls).toEqual([[true], [false]])
})

it('names the view it goes to', () => {
  const onView = vi.fn()
  const pressed = (['terminal', 'chat'] as const).map((view) => {
    const action = viewSwitch(view, onView)
    if ('onPress' in action) action.onPress()
    return action.label
  })
  expect(pressed).toEqual(['Chat', 'Terminal'])
  expect(onView.mock.calls).toEqual([['chat'], ['terminal']])
})

it('has the plugin pages the session is about, in its list and by their words in the chat', async () => {
  const onOpenLink = vi.fn()
  const onTrouble = vi.fn()
  bridge.answer('session:takeLink', () => Promise.reject(new Error('It could not be written.')))
  render(<SessionPanel {...props({ onOpenLink, onTrouble })} />)
  const link = { id: 'ledger/entry?{"id":1}', plugin: 'ledger', tab: 'entry', params: { id: 1 }, title: 'L-1 Rent', text: 'L-1', at: 1 }
  await act(async () => {
    await Promise.resolve()
    connection.snapshot('session:conversation', { state: 'ready', conversationId: 'c', hasEarlier: false, blocks: [{ kind: 'user', id: 'u', at: 1, text: 'Pay L-1 now' }] })
    connection.snapshot('session:links', { links: [link] })
  })
  await userEvent.click(await screen.findByRole('link', { name: 'L-1' }))
  expect(onOpenLink).toHaveBeenLastCalledWith('local', 1, link)

  const paid = { ...link, note: 'Paid', child: 'worker-2', at: 2 }
  act(() => connection.push('session:links', { links: [paid], gone: [] }))
  await userEvent.click(screen.getByRole('button', { name: '1 page' }))
  const row = screen.getByRole('button', { name: 'L-1 Rent, Paid, worker-2' })
  await userEvent.click(row)
  expect(onOpenLink).toHaveBeenLastCalledWith('local', 1, paid)
  fireEvent.contextMenu(row)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Remove from this list' }))
  expect(bridge.invoked('session:takeLink')).toEqual([{ hostSessionId: 1, id: link.id }])
  await vi.waitFor(() => expect(onTrouble).toHaveBeenCalledWith('It could not be written.'))

  act(() => connection.push('session:links', { links: [], gone: [link.id] }))
  expect(screen.queryByRole('button', { name: '1 page' })).toBeNull()
  expect(screen.queryByRole('link', { name: 'L-1' })).toBeNull()
})
