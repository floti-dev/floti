import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { matchingSessions } from './matching'
import { SessionList, type SessionListProps } from './SessionList'
import type { SidebarAsk, SidebarSession } from './types'

const session = (id: number, more: Partial<SidebarSession> = {}): SidebarSession => ({
  host: 'local',
  id: `session:${String(id)}`,
  name: `Session ${String(id)}`,
  project: 'cove-web',
  computer: null,
  kind: 'agent',
  backend: 'codex',
  state: 'idle',
  note: 'idle',
  hint: '',
  outside: false,
  ended: false,
  away: false,
  shown: null,
  asks: [],
  drag: null,
  ...more
})

const ask = (id: number, more: Partial<SidebarAsk> = {}): SidebarAsk => ({
  id: `session:${String(id)}`,
  child: null,
  request: { text: 'pnpm test:touch', isCommand: true, answers: ['allowOnce', 'deny'], answered: false, problem: null },
  ...more
})

function draw(sessions: SidebarSession[]): SessionListProps {
  const props: SessionListProps = {
    sessions,
    onOpen: vi.fn(),
    onAnswer: vi.fn(),
    onClose: vi.fn(),
    onHistory: vi.fn(),
    onDragging: vi.fn(),
    menus: { entriesOf: () => [], onSelect: vi.fn(), onRename: vi.fn() },
    openMenu: vi.fn(),
    noticeActions: { onAllowMore: vi.fn(), onSettings: vi.fn(), onDismiss: vi.fn() }
  }
  render(<SessionList {...props} />)
  return props
}

it('says a session in words: its name, state, project, computer and program', async () => {
  const { onOpen } = draw([session(1, { host: 'box', computer: 'build-box', shown: 'focused' })])
  const row = screen.getByRole('button', { name: 'Session 1, idle, cove-web · build-box, Codex' })
  expect(row.getAttribute('aria-current')).toBe('true')
  await userEvent.click(row)
  expect(onOpen).toHaveBeenCalledWith('box', 'session:1')
})

it('answers what a child asks in its parent’s row, and opens nothing for it', async () => {
  const { onOpen, onAnswer } = draw([session(1, { asks: [ask(2, { child: 'Touch targets' })] })])
  expect(screen.getByRole('button', { name: /Session 1, needs you/ })).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'Deny: Touch targets' }))
  expect(onAnswer).toHaveBeenCalledWith('local', 'session:2', 'deny')
  expect(onOpen).not.toHaveBeenCalled()
  await userEvent.click(screen.getByRole('button', { name: 'Touch targets' }))
  expect(onOpen).toHaveBeenCalledWith('local', 'session:2')
})

it('takes no answer twice, and says why one was not taken', () => {
  const request = ask(1).request!
  draw([
    session(1, { asks: [ask(1, { request: { ...request, answered: true } })] }),
    session(2, { asks: [ask(2, { request: { ...request, answers: [], problem: 'It was answered elsewhere.' } })] })
  ])
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Allow once: Session 1' }).disabled).toBe(true)
  expect(screen.queryByRole('button', { name: 'Allow once: Session 2' })).toBeNull()
  expect(screen.getByRole('alert').textContent).toBe('It was answered elsewhere.')
})

it('finds by name, project, computer and the child that asks', () => {
  const rows = [session(1, { computer: 'build-box' }), session(2, { asks: [ask(3, { child: 'Touch targets' })] })]
  const found = (query: string) => matchingSessions(rows, query).map(({ name }) => name)
  expect(found('')).toHaveLength(2)
  expect(found('BUILD cove')).toEqual(['Session 1'])
  expect(found('touch')).toEqual(['Session 2'])
  expect(found('nothing')).toEqual([])
})

it('closes a session that has ended from its row, and offers it for no other', async () => {
  const { onClose, onOpen } = draw([session(1), session(2, { host: 'box', ended: true, state: 'ended', note: 'ended' })])
  expect(screen.queryByRole('button', { name: 'Close Session 1' })).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'Close Session 2' }))
  expect(onClose).toHaveBeenCalledWith('box', 'session:2')
  expect(onOpen).not.toHaveBeenCalled()
})
