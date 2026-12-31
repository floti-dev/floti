import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, it, vi } from 'vitest'
import type { Cell } from '@floti/core/chat'
import type { SpeechState } from '../../../../shared/host/protocol'
import type { TerminalHost } from '../../terminal'
import type { SessionNow } from '.'

vi.mock('../bridge', () => import('../bridge.testkit'))
vi.mock('./microphone', () => ({ openMicrophone: () => Promise.resolve({ close: () => Promise.resolve() }) }))
const { hostSpeech } = await import('../bridge')
const { TerminalTalk } = await import('./TerminalTalk')
const state = hostSpeech.state as Cell<SpeechState | null>
const stands = (kind: 'ready' | 'unavailable'): SpeechState => ({ speech: { standing: { kind }, bytes: 1, here: 1 }, cleanup: null })

const written = (text: string, heard = text) => ({ text, heard })

beforeEach(() => state.set(stands('ready')))

const IDLE: SessionNow = { run: '1', activity: { activity: 'idle', waitingFor: null } }
const asks = (id?: string, waitingFor = 'permission prompt'): SessionNow => ({
  run: '1',
  activity: { activity: 'waiting', waitingFor, ...(id === undefined ? {} : { prompt: { id, action: 'run', tool: 'Bash', text: 'ls', answers: ['allowOnce', 'deny'] } }) }
})

function show(bracketedPasteMode: boolean, isLive = true, now: () => SessionNow = () => IDLE) {
  const paste = vi.fn()
  const terminal = { element: document.createElement('div'), term: { options: {}, modes: { bracketedPasteMode }, paste, focus: vi.fn() } } as unknown as TerminalHost
  return { paste, ...render(<TerminalTalk place="t1" terminal={() => terminal} isLive={isLive} now={now} />) }
}

it.each([
  [true, 'git status\nrm -r build '],
  [false, 'git status rm -r build ']
])('puts the words in as a paste, whose line break runs nothing (bracketed: %s)', async (bracketed, pasted) => {
  hostSpeech.begin = () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve(written('git status\nrm -r build')), cancel: () => undefined })
  const { paste } = show(bracketed)
  screen.getByRole('button', { name: 'Talk' }).focus()
  await userEvent.keyboard('{Enter}')
  expect(screen.getByRole('status').textContent).toBe('Listening')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(paste).toHaveBeenCalledExactlyOnceWith(pasted))
  expect(screen.queryByRole('status')).toBeNull()
})

it('has no microphone where this computer cannot listen, or the terminal takes nothing', () => {
  show(true, false)
  expect(screen.queryByRole('button', { name: 'Talk' })).toBeNull()
  const { container } = show(true)
  expect(container.querySelector('button')).not.toBeNull()
  act(() => state.set(stands('unavailable')))
  expect(container.querySelector('button')).toBeNull()
  act(() => state.set(null))
  expect(container.querySelector('button')).toBeNull()
})

const QUESTION = 'Not typed. A question came up.'
it.each<[string, SessionNow, SessionNow, string | null]>([
  ['a question that came up meanwhile', IDLE, asks('p1'), QUESTION],
  ['one after the one that was open', asks('p1'), asks('p2'), QUESTION],
  ['one its host does not know more of', asks(undefined, 'question'), asks(), QUESTION],
  ['the question that was open already', asks('p1'), asks('p1'), null],
  ['an agent that got to work meanwhile', asks('p1'), IDLE, null],
  ['another run in the same terminal', IDLE, { ...IDLE, run: '2' }, 'Not typed. The terminal was restarted.'],
  ['a run that ended', IDLE, { run: null, activity: undefined }, 'Not typed. The terminal is closed.']
])('minds what is there as the words come: %s', async (_what, before, after, why) => {
  hostSpeech.begin = () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve(written('Yes.')), cancel: () => undefined })
  let now = before
  const { paste } = show(true, true, () => now)
  screen.getByRole('button', { name: 'Talk' }).focus()
  await userEvent.keyboard('{Enter}')
  now = after
  await userEvent.keyboard('{Enter}')
  if (why === null) return vi.waitFor(() => expect(paste).toHaveBeenCalledExactlyOnceWith('Yes. '))
  expect((await screen.findByRole('alert')).textContent).toContain(why)
  expect(paste).not.toHaveBeenCalled()
  await userEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
})
