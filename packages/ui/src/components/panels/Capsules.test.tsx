import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { Capsules } from './Capsules'
import type { Capsule, PageCapsule } from './types'

const capsule = (id: number, name: string, more: Partial<Capsule> = {}): Capsule => ({
  id,
  name,
  backend: 'claude-code',
  state: 'busy',
  below: null,
  doing: null,
  age: '4m',
  request: null,
  open: false,
  ...more
})
const asking = capsule(3, 'Audio check', {
  state: 'waiting',
  request: { text: 'cargo test', isCommand: true, answers: ['allowOnce', 'deny'], answered: false, problem: null }
})

function show(capsules: readonly Capsule[], pages: readonly PageCapsule[] = []) {
  const calls = { onOpen: vi.fn(), onOpenPage: vi.fn(), onAnswer: vi.fn() }
  return { ...calls, ...render(<Capsules capsules={capsules} pages={pages} main {...calls} />) }
}

it('draws nothing for a session that started nothing', () => {
  expect(show([]).container.firstChild).toBeNull()
})

it('says the web pages the session drives, and opens one', async () => {
  const { onOpenPage } = show([], [{ page: 4, name: 'Costs', site: 'localhost:3000', picture: null }])
  screen.getByRole('region', { name: 'Web pages' })
  screen.getByRole('button', { name: '1 web page' })
  await userEvent.click(screen.getByRole('button', { name: 'Costs, web page, localhost:3000' }))
  expect(onOpenPage).toHaveBeenCalledWith(4)
})

it('says that a panel set aside is of a public artifact', async () => {
  const onOpenPanel = vi.fn()
  const panels = [{ panel: 'artifact:a', name: 'Costs', icon: { kind: 'artifact' } as const, what: 'Artifact', isPublic: true }]
  render(<Capsules capsules={[]} pages={[]} panels={panels} main onOpen={vi.fn()} onOpenPage={vi.fn()} onOpenPanel={onOpenPanel} onAnswer={vi.fn()} />)
  await userEvent.click(screen.getByRole('button', { name: 'Costs, Artifact, public' }))
  expect(onOpenPanel).toHaveBeenCalledWith('artifact:a')
})

it('says each child with its state, what it does and how long, and opens it', async () => {
  const { onOpen } = show([capsule(1, 'Silence finder', { doing: 'Checking quiet sections' }), capsule(2, 'Dev server', { backend: null, state: 'running' })])
  screen.getByRole('button', { name: 'Dev server, running, 4m' })
  screen.getByRole('button', { name: 'Silence finder, working, Checking quiet sections, 4m' }).focus()
  await userEvent.keyboard('{Enter}')
  expect(onOpen).toHaveBeenCalledWith(1)
})

it('answers a request in its row, and gives only the first one the main button', async () => {
  const { onAnswer, onOpen } = show([capsule(1, 'Other'), asking, { ...asking, id: 4, name: 'Second' }])
  const [first] = screen.getAllByRole('listitem')
  within(first!).getByText('cargo test')
  const allow = screen.getByRole('button', { name: 'Allow once: Audio check' })
  expect(allow.className).not.toBe(screen.getByRole('button', { name: 'Allow once: Second' }).className)
  await userEvent.click(allow)
  await userEvent.click(screen.getByRole('button', { name: 'Deny: Second' }))
  expect(onAnswer.mock.calls).toEqual([[3, 'allowOnce'], [4, 'deny']])
  expect(onOpen).not.toHaveBeenCalled()
})

it('takes no second answer, says why one was not taken, and offers only the answers there are', () => {
  const request = asking.request!
  show([
    { ...asking, request: { ...request, answered: true } },
    { ...asking, id: 4, name: 'Second', request: { ...request, answers: ['allowOnce'], problem: 'It may not have been sent.' } },
    { ...asking, id: 5, name: 'Third', request: { ...request, answers: [] } }
  ])
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Allow once: Audio check' }).disabled).toBe(true)
  expect(screen.getByRole('alert').textContent).toBe('It may not have been sent.')
  expect(screen.queryByRole('button', { name: 'Deny: Second' })).toBeNull()
  expect(screen.queryByRole('button', { name: /: Third/ })).toBeNull()
})

it('names the open ones in the heading, and goes to one', async () => {
  const { onOpen } = show([capsule(1, 'Waveform', { open: true }), capsule(2, 'Other')])
  screen.getByText('1 open')
  await userEvent.click(screen.getByRole('button', { name: 'Go to Waveform' }))
  expect(onOpen).toHaveBeenCalledWith(1)
})

it('folds, and says then that one needs the user', async () => {
  show([capsule(1, 'Other'), asking])
  const heading = screen.getByRole('button', { name: '2 child sessions' })
  await userEvent.click(heading)
  expect(heading.getAttribute('aria-expanded')).toBe('false')
  expect(screen.queryByRole('list')).toBeNull()
  screen.getByText('1 needs you')
})

it('keeps the finished ones in one row until it is pressed', async () => {
  show([capsule(1, 'Icons', { state: 'idle' }), capsule(2, 'Copy', { state: 'ended' })])
  expect(screen.queryByRole('button', { name: /Icons/ })).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: '2 finished' }))
  screen.getByRole('button', { name: 'Icons, idle, 4m' })
})
