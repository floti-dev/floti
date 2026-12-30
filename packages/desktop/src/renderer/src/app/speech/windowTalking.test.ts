import { expect, it, vi } from 'vitest'
import { Cell } from '@floti/core/chat'
import type { SpeechState } from '../../../../shared/host/protocol'
import { WindowTalking } from './windowTalking'

it('writes down what was said when the window that shows it is hidden, and goes on for another window', () => {
  const state = new Cell<SpeechState | null>({ speech: { standing: { kind: 'ready' }, bytes: 1, here: 1 }, cleanup: null })
  const talking = new WindowTalking({
    speech: { state, turnOn: vi.fn(), begin: () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve({ heard: 'Yes.', text: 'Yes.' }), cancel: vi.fn() }) },
    open: () => Promise.resolve({ close: () => Promise.resolve() }),
    lost: vi.fn(),
    copy: vi.fn(),
    now: () => 0,
    after: () => vi.fn()
  })
  const box = document.createElement('div')
  talking.add('chat', { element: () => box, mark: () => null, say: () => null, focus: vi.fn() })
  talking.hidden(window)
  talking.toggle('chat')
  talking.hidden({} as Window)
  expect(talking.now.get().doing).toBe('listening')
  talking.hidden(window)
  expect(talking.now.get().doing).toBe('writing')
})
