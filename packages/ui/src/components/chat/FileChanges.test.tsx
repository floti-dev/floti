import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import type { FileEditsView, RecordedEdit } from '@floti/core/chat'
import { AT } from './chat.testkit'
import { FileChanges } from './FileChanges'

const edit = (id: string, session: string, lines: string[]): RecordedEdit => ({
  id,
  at: AT,
  session,
  edit: { path: '/w/a.ts', change: 'changed', added: 1, removed: 1, hunks: [{ oldStart: 4, newStart: 4, lines }], truncated: false }
})
const view = (more: Partial<FileEditsView> = {}): FileEditsView => ({
  edits: [edit('2', 'builder', ['-was', '+is']), edit('1', 'lead', ['-before', '+was'])],
  state: 'ready',
  hasEarlier: false,
  readsEarlier: false,
  lost: 0,
  trouble: null,
  ...more
})

it('draws each edit under who made it, in the order given', () => {
  render(<FileChanges view={view()} onEarlier={vi.fn()} />)
  const [latest, first] = screen.getAllByRole('listitem')
  expect(within(latest!).getByRole('heading').textContent).toMatch(/^builder/)
  expect(within(latest!).getByText('is')).toBeDefined()
  expect(within(first!).getByRole('heading').textContent).toMatch(/^lead/)
  expect(screen.queryByRole('button')).toBeNull()
})

it('shows a long diff whole when it is asked to, outside a chat too', async () => {
  const lines = Array.from({ length: 400 }, (_, line) => `+line ${String(line)}`)
  render(<FileChanges view={view({ edits: [edit('1', 'lead', lines)] })} onEarlier={vi.fn()} />)
  expect(screen.queryByText('line 399')).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: /more lines/ }))
  expect(screen.getByText('line 399')).toBeDefined()
})

it('leads to earlier changes, and says what is not recorded and why nothing is there', async () => {
  const onEarlier = vi.fn()
  const { rerender } = render(<FileChanges view={view({ hasEarlier: true, lost: 2 })} onEarlier={onEarlier} />)
  await userEvent.click(screen.getByRole('button', { name: 'Show earlier changes' }))
  expect(onEarlier).toHaveBeenCalledTimes(1)
  expect(screen.getByText('2 changes are no longer recorded.')).toBeDefined()
  rerender(<FileChanges view={view({ edits: [], state: 'reading' })} onEarlier={onEarlier} />)
  expect(screen.getByRole('status').textContent).toBe('Reading…')
  rerender(<FileChanges view={view({ edits: [], state: 'failed', trouble: 'Not connected.' })} onEarlier={onEarlier} />)
  expect(screen.getByRole('status').textContent).toBe('Not connected.')
})
