import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, expect, it, vi } from 'vitest'
import type { SessionPrompt } from '@floti/core/types'
import { Chat } from '../Chat'
import { chatProps } from '../chat.testkit'
import type { ChatProps } from '../types'
import type { SideHolds } from './sections'
import { acts, child, file, holds } from './side.testkit'

const PROMPT = { id: 'p1', action: 'run', tool: 'Bash', text: 'pnpm test', answers: ['allowOnce', 'deny'] } as unknown as SessionPrompt
const ASK = { text: 'cargo test', isCommand: true, answers: ['allowOnce', 'deny'], answered: false, problem: null } as const
const asking = child(3, { state: 'waiting', request: ASK })
const full = holds({
  todos: [{ text: 'Trim', state: 'now' }],
  files: [
    file('src/a.ts', { added: 3, removed: 1, open: true }),
    file('src/b.ts', { added: 0, removed: 7, deleted: true, child: 'builder' })
  ],
  artifacts: [{ id: 'costs', title: 'Costs', version: 2, isPublic: true, open: false }],
  runs: [{ key: 'r', name: 'pnpm dev', isLine: true, kind: 'command', state: 'running', says: null, age: '4m', port: { session: 2, port: 5173 }, child: 2, output: null, open: false }],
  children: [child(1), child(4, { state: 'ended' }), child(5, { state: 'ended' })]
})

const wide = (width: number) => vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(width)
afterEach(() => vi.restoreAllMocks())

function show(has: SideHolds, more: Partial<ChatProps> = {}, hidden = false) {
  const side = { holds: has, acts: acts(), hidden, onOffered: vi.fn() }
  const props = chatProps({ side, ...more })
  return { ...side, props, ...render(<Chat {...props} />) }
}
const side = () => screen.queryByRole('complementary', { name: 'Beside the chat' })
const names = (within_: HTMLElement) => within(within_).getAllByRole('region').map((each) => each.getAttribute('aria-label'))

it('stands beside a wide chat with its sections in order, and is not there for a session with nothing', () => {
  wide(1500)
  const { unmount, onOffered } = show({ ...full, asks: [asking] })
  expect(names(side()!)).toEqual(['Needs you', 'To-do', 'Changed files', 'Artifacts', 'Running', 'Child sessions'])
  expect(onOffered.mock.calls).toEqual([[true]])
  unmount()
  expect(onOffered).toHaveBeenLastCalledWith(false)
  const empty = show(holds())
  expect(side()).toBeNull()
  expect(empty.onOffered).not.toHaveBeenCalled()
})

it('opens what is pressed, and says what is open already', async () => {
  wide(1500)
  const { acts: did, props } = show(full)
  await userEvent.click(screen.getByRole('button', { name: 'src/a.ts, open, 3 added, 1 removed' }))
  await userEvent.click(screen.getByRole('button', { name: 'src/b.ts, builder, deleted, 0 added, 7 removed' }))
  expect(did.onOpenEdits.mock.calls).toEqual([['/work/src/a.ts'], ['/work/src/b.ts']])
  expect(props.actions.onOpenFile).not.toHaveBeenCalled()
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

it('opens the output of a command that has one, and has nothing to press on one that has not', async () => {
  wide(1500)
  const run = (key: string, output: string | null) =>
    ({ key, name: key, isLine: false, kind: 'command', state: 'running', says: null, age: '4m', port: null, child: null, output, open: false }) as const
  const { props } = show(holds({ runs: [run('Build the app', '/tmp/b1.output'), run('Watch the log', null)] }))
  await userEvent.click(screen.getByRole('button', { name: 'Build the app, running, 4m' }))
  expect(props.actions.onOpenFile).toHaveBeenCalledWith('/tmp/b1.output', Number.MAX_SAFE_INTEGER)
  expect(screen.getByText('Watch the log').closest('button')).toBeNull()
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
  const { onOffered } = show(full)
  expect(side()).toBeNull()
  expect(onOffered).not.toHaveBeenCalled()
  const files = screen.getByRole('button', { name: '2 files' })
  await userEvent.click(files)
  expect(within(screen.getByRole('region', { name: 'Changed files' })).getByRole('button', { name: /a\.ts/ })).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'To-do, 0 of 1 done' }))
  expect(screen.getByText('Trim')).toBeDefined()
  expect(screen.queryByRole('region', { name: 'Changed files' })).toBeNull()
  await userEvent.click(screen.getByRole('button', { name: 'To-do, 0 of 1 done' }))
  expect(screen.queryByText('Trim')).toBeNull()
})

it('is the line in a wide chat too once it is hidden, and can still be shown', () => {
  wide(1500)
  const { onOffered } = show(full, {}, true)
  expect(side()).toBeNull()
  expect(screen.getByRole('button', { name: '2 files' })).toBeDefined()
  expect(onOffered.mock.calls).toEqual([[true]])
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

it('opens the file itself where its host tells no edits, and no file that is gone', async () => {
  wide(1500)
  const files = [file('src/a.ts', { hasEdits: false }), file('src/b.ts', { hasEdits: false, deleted: true })]
  const { acts: did, props } = show(holds({ files }))
  await userEvent.click(screen.getByRole('button', { name: 'src/a.ts, 1 added, 0 removed' }))
  expect(props.actions.onOpenFile).toHaveBeenCalledWith('src/a.ts', null)
  expect(did.onOpenEdits).not.toHaveBeenCalled()
  expect(screen.queryByRole('button', { name: /b\.ts/ })).toBeNull()
})

it('says how many sessions could not be read, under the files there are and in place of none', () => {
  wide(1500)
  const { rerender, props, acts, hidden, onOffered } = show(holds({ files: [file('src/a.ts')], allFiles: false, unread: 2 }))
  const section = () => within(screen.getByRole('region', { name: 'Changed files' }))
  expect(section().getByRole('button', { name: /a\.ts/ })).toBeDefined()
  expect(section().getByText('2 sessions couldn’t be read')).toBeDefined()
  rerender(<Chat {...props} side={{ holds: holds({ allFiles: false, unread: 1 }), acts, hidden, onOffered }} />)
  expect(section().getByText('1 session couldn’t be read')).toBeDefined()
})

it('lists the plugin pages the session is about after its artifacts, each opened by a press and taken away by its menu', async () => {
  wide(1500)
  const linked = (id: number, more = {}) => ({ id: `l${String(id)}`, title: `L-${String(id)} Entry`, note: null, child: null, picture: null, open: false, ...more })
  const first = linked(1, { note: 'In progress', child: 'builder', open: true })
  const { acts: did } = show({ ...full, linked: [first, ...Array.from({ length: 13 }, (_, index) => linked(index + 2))] })
  const pages = screen.getByRole('region', { name: 'Artifacts and pages' })
  expect(within(pages).getAllByRole('listitem').slice(0, 2).map((row) => row.textContent)).toEqual(['CostsVersion 2Public', 'L-1 EntryIn progressbuilderOpen'])
  await userEvent.click(within(pages).getByRole('button', { name: 'L-1 Entry, In progress, builder, open' }))
  expect(did.onOpenLinked).toHaveBeenCalledWith('l1')

  expect(within(pages).queryByRole('button', { name: 'L-14 Entry' })).toBeNull()
  await userEvent.click(within(pages).getByRole('button', { name: 'Show 2 more' }))
  await userEvent.pointer({ keys: '[MouseRight]', target: within(pages).getByRole('button', { name: 'L-14 Entry' }) })
  await userEvent.click(screen.getByRole('menuitem', { name: 'Remove from this list' }))
  expect(did.onTakeLinked).toHaveBeenCalledWith('l14')
  expect(did.onOpenLinked).toHaveBeenCalledTimes(1)
  expect(screen.queryByRole('menu')).toBeNull()
})
