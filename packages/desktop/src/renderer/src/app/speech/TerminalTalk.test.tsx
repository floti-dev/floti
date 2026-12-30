import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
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
  const [paste, input] = [vi.fn(), vi.fn()]
  const heard = new Set<(data: string) => void>()
  const onData = (listener: (data: string) => void) => (heard.add(listener), { dispose: () => heard.delete(listener) })
  const terminal = { element: document.createElement('div'), term: { options: {}, modes: { bracketedPasteMode }, paste, input, onData, onBinary: () => ({ dispose: vi.fn() }), focus: vi.fn() } } as unknown as TerminalHost
  const types = (data: string): void => act(() => [...heard].forEach((each) => each(data)))
  return { paste, input, types, ...render(<TerminalTalk place="t1" terminal={() => terminal} isLive={isLive} now={now} />) }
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

describe('an improved text', () => {
  const [SAID, IMPROVED] = ['So load them.', 'Load them.']
  async function said(text = IMPROVED, heard = SAID, now: () => SessionNow = () => IDLE) {
    state.set({ ...stands('ready'), cleanup: { standing: { kind: 'ready' }, bytes: 1, here: 1 } } as SpeechState)
    hostSpeech.begin = () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve(written(text, heard)), cancel: () => undefined })
    const shown = show(true, true, now)
    screen.getByRole('button', { name: 'Talk' }).focus()
    await userEvent.keyboard('{Enter}{Enter}')
    await vi.waitFor(() => expect(shown.paste).toHaveBeenCalledExactlyOnceWith(`${text} `))
    await vi.waitFor(() => expect(screen.queryByRole('status')).toBeNull())
    return shown
  }
  const button = (): HTMLElement | null => screen.queryByRole('button', { name: /^Use / })

  it('is taken out for the text as it was said, and put back', async () => {
    const { paste, input, types } = await said()
    // The wheel types nothing.
    types('\x1b[<64;4;5M')
    await userEvent.click(screen.getByRole('button', { name: 'Use original' }))
    expect(input).toHaveBeenLastCalledWith('\x7f'.repeat(IMPROVED.length + 1))
    expect(paste).toHaveBeenLastCalledWith(`${SAID} `)
    await userEvent.click(screen.getByRole('button', { name: 'Use improved' }))
    expect(input).toHaveBeenLastCalledWith('\x7f'.repeat(SAID.length + 1))
    expect(paste).toHaveBeenLastCalledWith(`${IMPROVED} `)
  })

  it('stays once anything was typed after it', async () => {
    const { types } = await said()
    expect(button()).not.toBeNull()
    types('\r')
    expect(button()).toBeNull()
  })

  it.each<[string, SessionNow]>([
    ['a question came up', asks('p1')],
    ['the agent got to work', { run: '1', activity: { activity: 'busy', waitingFor: null } }],
    ['another run is there', { ...IDLE, run: '2' }]
  ])('stays when %s', async (_what, after) => {
    let now = IDLE
    const { input } = await said(IMPROVED, SAID, () => now)
    now = after
    // The panel is not drawn anew yet.
    await userEvent.click(screen.getByRole('button', { name: 'Use original' }))
    expect(input).not.toHaveBeenCalled()
    expect(button()).toBeNull()
  })

  it.each([
    ['nothing was changed', IMPROVED, IMPROVED],
    ['it has more than one line', 'One.\nTwo.', 'one two']
  ])('has no button where %s', async (_what, text, heard) => {
    await said(text, heard)
    expect(button()).toBeNull()
  })
})
