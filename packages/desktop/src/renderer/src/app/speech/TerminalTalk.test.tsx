import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, it, vi } from 'vitest'
import type { Cell } from '@floti/core/chat'
import type { SpeechState } from '../../../../shared/host/protocol'
import type { TerminalHost } from '../../terminal'

vi.mock('../bridge', () => import('../bridge.testkit'))
vi.mock('./microphone', () => ({ openMicrophone: () => Promise.resolve({ close: () => Promise.resolve() }) }))
const { hostSpeech } = await import('../bridge')
const { TerminalTalk } = await import('./TerminalTalk')
const state = hostSpeech.state as Cell<SpeechState | null>
const stands = (kind: 'ready' | 'unavailable'): SpeechState => ({ speech: { standing: { kind }, bytes: 1, here: 1 }, cleanup: null })

beforeEach(() => state.set(stands('ready')))

function show(bracketedPasteMode: boolean, isLive = true) {
  const paste = vi.fn()
  const terminal = { element: document.createElement('div'), term: { options: {}, modes: { bracketedPasteMode }, paste, focus: vi.fn() } } as unknown as TerminalHost
  return { paste, ...render(<TerminalTalk place="t1" terminal={() => terminal} isLive={isLive} />) }
}

it.each([
  [true, 'git status\nrm -r build '],
  [false, 'git status rm -r build ']
])('puts the words in as a paste, whose line break runs nothing (bracketed: %s)', async (bracketed, pasted) => {
  hostSpeech.begin = () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve('git status\nrm -r build'), cancel: () => undefined })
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
