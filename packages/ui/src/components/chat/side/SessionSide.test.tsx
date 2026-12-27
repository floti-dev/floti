import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, expect, it, vi } from 'vitest'
import type { SessionPrompt } from '@floti/core/types'
import { Chat } from '../Chat'
import { chatProps } from '../chat.testkit'
import type { ChatProps } from '../types'
import type { SideHolds } from './sections'
import { acts, child, holds } from './side.testkit'

const PROMPT = { id: 'p1', action: 'run', tool: 'Bash', text: 'pnpm test', answers: ['allowOnce', 'deny'] } as unknown as SessionPrompt
const ASK = { text: 'cargo test', isCommand: true, answers: ['allowOnce', 'deny'], answered: false, problem: null } as const
const asking = child(3, { state: 'waiting', request: ASK })
const full = holds({
  todos: [{ text: 'Trim', state: 'now' }],
  files: [
    { path: 'src/a.ts', added: 3, removed: 1, deleted: false, open: true },
    { path: 'src/b.ts', added: 0, removed: 7, deleted: true, open: false }
  ],
  artifacts: [{ id: 'costs', title: 'Costs', version: 2, isPublic: true, open: false }],
  runs: [{ key: 'r', name: 'pnpm dev', isLine: true, kind: 'command', state: 'running', says: null, age: '4m', port: { session: 2, port: 5173 }, child: 2, open: false }],
  children: [child(1), child(4, { state: 'ended' }), child(5, { state: 'ended' })]
})

const wide = (width: number) => vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(width)
afterEach(() => vi.restoreAllMocks())

function show(has: SideHolds, more: Partial<ChatProps> = {}, hidden = false) {
  const side = { holds: has, acts: acts(), hidden, onHidden: vi.fn() }
  const props = chatProps({ side, ...more })
  return { ...side, props, ...render(<Chat {...props} />) }
}
const side = () => screen.queryByRole('complementary', { name: 'Beside the chat' })
const names = (within_: HTMLElement) => within(within_).getAllByRole('region').map((each) => each.getAttribute('aria-label'))

it('stands beside a wide chat with its sections in order, and is not there for a session with nothing', () => {
  wide(1500)
  const { unmount } = show({ ...full, asks: [asking] })
  expect(names(side()!)).toEqual(['Needs you', 'To-do', 'Changed files', 'Artifacts', 'Running', 'Child sessions'])
  unmount()
  show(holds())
  expect(side()).toBeNull()
  expect(screen.queryByRole('button', { name: 'Show side' })).toBeNull()
})

it('opens what is pressed, and says what is open already', async () => {
  wide(1500)
  const { acts: did, props } = show(full)
  await userEvent.click(screen.getByRole('button', { name: 'src/a.ts, open, 3 added, 1 removed' }))
  expect(props.actions.onOpenFile).toHaveBeenCalledWith('src/a.ts', null)
  expect(screen.queryByRole('button', { name: /b\.ts/ })).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'Costs, artifact, version 2, public' }))
  expect(did.onOpenArtifact).toHaveBeenCalledWith('costs')
  await userEvent.click(screen.getByRole('button', { name: 'pnpm dev, running, 4m' }))
  expect(props.actions.onOpenChild).toHaveBeenCalledWith(2)
  await userEvent.click(screen.getByRole('button', { name: 'Open localhost:5173' }))
  expect(did.onOpenPort).toHaveBeenCalledWith(2, 5173)
  await userEvent.click(screen.getByRole('button', { name: '2 finished' }))
  await userEvent.click(screen.getByRole('button', { name: /^worker-4/ }))
  expect(props.actions.onOpenChild).toHaveBeenLastCalledWith(4)
})

it('folds a section at its heading, and keeps it so', async () => {
  wide(1500)
  const { props, unmount } = show(full)
  await userEvent.click(screen.getByRole('button', { name: /^To-do/ }))
  expect(screen.queryByText('Trim')).toBeNull()
  unmount()
  render(<Chat {...props} />)
  expect(screen.getByRole('button', { name: /^To-do/ }).getAttribute('aria-expanded')).toBe('false')
})

it('is one line over the box in a narrow panel, an item of which opens its list', async () => {
  wide(720)
  show(full)
  expect(side()).toBeNull()
  expect(screen.queryByRole('button', { name: 'Show side' })).toBeNull()
  const files = screen.getByRole('button', { name: '2 files' })
  await userEvent.click(files)
  expect(within(screen.getByRole('region', { name: 'Changed files' })).getByRole('button', { name: /a\.ts/ })).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'To-do, 0 of 1 done' }))
  expect(screen.getByText('Trim')).toBeDefined()
  expect(screen.queryByRole('region', { name: 'Changed files' })).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'To-do, 0 of 1 done' }))
  expect(screen.queryByText('Trim')).toBeNull()
})

it('is hidden and shown with a button', async () => {
  wide(1500)
  const { onHidden, unmount } = show(full)
  await userEvent.click(screen.getByRole('button', { name: 'Hide side' }))
  expect(onHidden).toHaveBeenCalledWith(true)
  unmount()
  const again = show(full, {}, true)
  expect(side()).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'Show side' }))
  expect(again.onHidden).toHaveBeenCalledWith(false)
})

it.each([1500, 720])('shows every request once at %i, with one main button', async (width) => {
  wide(width)
  const request = { prompt: PROMPT, state: { state: 'open' } } as unknown as ChatProps['request']
  const isMain = (each: HTMLElement) => each.className.includes('bg-main')
  const { acts: did, props, rerender } = show({ ...full, asks: [asking], children: [asking] }, { request })
  expect(screen.getAllByText('cargo test')).toHaveLength(1)
  expect(screen.getAllByText('pnpm test')).toHaveLength(1)
  expect(screen.getAllByRole('button', { name: /^Allow once/ }).filter(isMain)).toHaveLength(1)
  expect(isMain(screen.getByRole('button', { name: 'Allow once' }))).toBe(true)
  rerender(<Chat {...props} request={null} />)
  const answer = screen.getByRole('button', { name: /^Allow once: worker-3/ })
  expect(isMain(answer)).toBe(true)
  await userEvent.click(answer)
  expect(did.onAnswer).toHaveBeenCalledWith(3, 'allowOnce')
})
