import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, it, vi } from 'vitest'
import { sessionFamilies, type SessionPrompt, type SessionRecord } from '@floti/core/types'
import { HostRequestError } from '../../../../shared/host/client'
import { bridge } from '../bridge.testkit'
import { SessionCapsules } from './SessionCapsules'
import type { SessionNow } from './sessionSubject'

vi.mock('../bridge', () => import('../bridge.testkit'))

const record = (id: number, more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id, name: `worker-${String(id)}`, status: 'running', backend: 'codex', startedAt: '2026-12-27T00:00:00Z', ...more }) as SessionRecord
const child = record(2, { parentId: 1, parentName: 'lead' })
const PROMPT = { id: 'p1', action: 'run', tool: 'Bash', text: 'pnpm test', answers: ['allowOnce', 'deny'] } as unknown as SessionPrompt

const drawn = (now: Partial<SessionNow>, onOpen = vi.fn()) => (
  <SessionCapsules
    session={1}
    host="local"
    family={sessionFamilies([record(1), child], new Set())[0]!}
    pages={[]}
    panels={[]}
    nowOf={() => ({ state: 'waiting', since: null, message: null, ...now })}
    isOpen={() => false}
    main
    now={0}
    onOpen={onOpen}
    onOpenPage={vi.fn()}
    onOpenPanel={vi.fn()}
  />
)

beforeEach(() => bridge.reset())

it('starts folded, stays as the user left it, and opens a child as a panel', async () => {
  const onOpen = vi.fn()
  const { unmount } = render(drawn({ state: 'busy' }, onOpen))
  expect(screen.queryByRole('button', { name: /worker-2/ })).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: '1 child session' }))
  // It is as the user left it when they come back to the terminal, until they fold it.
  unmount()
  render(drawn({ state: 'busy' }, onOpen))
  await userEvent.click(screen.getByRole('button', { name: /worker-2/ }))
  expect(onOpen).toHaveBeenCalledWith(2)
  await userEvent.click(screen.getByRole('button', { name: '1 child session' }))
  expect(screen.queryByRole('button', { name: /worker-2/ })).toBeNull()
})

it('offers Allow and Deny only while the child waits on the question', () => {
  const { rerender } = render(drawn({ prompt: PROMPT }))
  expect(screen.getByRole('button', { name: /Allow/ })).toBeDefined()
  rerender(drawn({ state: 'busy', prompt: PROMPT }))
  expect(screen.queryByRole('button', { name: /Allow/ })).toBeNull()
  rerender(drawn({}))
  expect(screen.queryByRole('button', { name: /Allow/ })).toBeNull()
})

it('answers once, and says why when the host will not', async () => {
  vi.spyOn(performance, 'now').mockReturnValue(10_000)
  bridge.answer('session:answerPrompt', () => Promise.reject(new HostRequestError('session:answerPrompt', 'conflict' as never, 'It was answered elsewhere.')))
  render(drawn({ prompt: PROMPT }))
  vi.mocked(performance.now).mockReturnValue(20_000)
  await userEvent.click(screen.getByRole('button', { name: /Allow/ }))
  await act(async () => Promise.resolve())
  expect(bridge.invoked('session:answerPrompt')).toEqual([{ hostSessionId: 2, promptId: 'p1', answer: 'allowOnce' }])
  expect(screen.getByText(/answered elsewhere/i)).toBeDefined()
  expect(screen.queryByRole('button', { name: /Allow/ })).toBeNull()
})

it('leads back to a panel that is set aside', async () => {
  const onOpenPanel = vi.fn()
  const panel = { panel: 'file:notes', name: 'notes.md', icon: { kind: 'file' }, what: 'app' } as const
  render(
    <SessionCapsules
      {...{ session: 7, host: 'local', family: undefined, pages: [], panels: [panel], main: false, now: 0 }}
      nowOf={() => ({ state: 'idle', since: null, message: null })}
      isOpen={() => false}
      onOpen={vi.fn()}
      onOpenPage={vi.fn()}
      onOpenPanel={onOpenPanel}
    />
  )
  await userEvent.click(screen.getByRole('button', { name: '1 panel' }))
  await userEvent.click(screen.getByRole('button', { name: 'notes.md, app' }))
  expect(onOpenPanel).toHaveBeenCalledWith('file:notes')
})
