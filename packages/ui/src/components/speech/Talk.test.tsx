import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { Cell } from '@floti/core/chat'
import type { TalkHeard } from '@floti/core/speech'
import { TalkMic, TalkWave } from './Talk'
import type { TalkView } from './types'

const view = (more: Partial<TalkView> = {}): TalkView => ({
  doing: 'rest',
  heard: new Cell<TalkHeard>({ levels: [], seconds: 0 }),
  download: null,
  says: null,
  acts: { onPress: vi.fn(), onRelease: vi.fn(), onToggle: vi.fn(), onDiscard: vi.fn(), onTurnOn: vi.fn(), onAway: vi.fn(), onCopy: vi.fn(), onDrop: vi.fn() },
  ...more
})
const both = (talk: TalkView) => (
  <>
    <textarea aria-label="Message" />
    <TalkWave talk={talk} size="md" />
    <TalkMic talk={talk} size="md" />
  </>
)
const mic = (): HTMLElement => screen.getByRole('button', { name: 'Talk' })

it('is pressed and let go once each by the mouse, and leaves the keyboard where the words go', () => {
  const talk = view()
  render(both(talk))
  fireEvent.pointerDown(mic(), { button: 0 })
  expect(fireEvent.mouseDown(mic())).toBe(false)
  fireEvent.pointerUp(mic())
  fireEvent.lostPointerCapture(mic())
  fireEvent.click(mic(), { detail: 1 })
  fireEvent.pointerDown(mic(), { button: 2 })
  const { onPress, onRelease, onToggle } = talk.acts
  expect([onPress, onRelease, onToggle].map((each) => vi.mocked(each).mock.calls.length)).toEqual([1, 1, 0])
})

it('is turned on and off from the keyboard', async () => {
  const talk = view()
  render(both(talk))
  mic().focus()
  await userEvent.keyboard('{Enter} ')
  expect(talk.acts.onToggle).toHaveBeenCalledTimes(2)
  expect(talk.acts.onPress).not.toHaveBeenCalled()
})

it('shows that it listens, how loud it is and for how long', async () => {
  const heard = new Cell<TalkHeard>({ levels: [0, 0.5, 1], seconds: 67.4 })
  const talk = view({ doing: 'listening', heard })
  const { container, rerender } = render(both(talk))
  expect(mic().getAttribute('aria-pressed')).toBe('true')
  expect(screen.getByRole('status').textContent).toBe('Listening')
  screen.getByText('1:07')
  const bars = (): string[] => [...container.querySelectorAll('[data-talk] rect[height]')].slice(-3).map((bar) => bar.getAttribute('height') ?? '')
  expect(bars()).toEqual(['2', '10', '20'])
  act(() => heard.set({ levels: [1, 1, 0], seconds: 68 }))
  screen.getByText('1:08')
  expect(bars()).toEqual(['20', '20', '2'])
  await userEvent.click(screen.getByRole('button', { name: 'Discard' }))
  expect(talk.acts.onDiscard).toHaveBeenCalledOnce()
  rerender(both(view({ doing: 'writing', heard })))
  expect(screen.getByRole('status').textContent).toBe('Writing')
  expect(mic().getAttribute('aria-pressed')).toBe('false')
  rerender(both(view()))
  expect(screen.queryByRole('status')).toBeNull()
})

it('says how much of the download is here', () => {
  render(both(view({ download: { here: 214_000_000, bytes: 671_607_391 } })))
  expect(mic().title).toBe('214 of 672 MB')
})

it('offers Speech dictation with its size, takes the keyboard for it and gives it back', async () => {
  const talk = view({ says: { what: 'offer', bytes: 671_607_391 } })
  const { rerender } = render(both(view()))
  screen.getByLabelText('Message').focus()
  rerender(both(talk))
  const offer = screen.getByRole('dialog', { name: 'Speech dictation' })
  expect(offer.textContent).toContain('672 MB')
  expect(document.activeElement).toBe(offer)
  await userEvent.click(screen.getByRole('button', { name: 'Download' }))
  expect(talk.acts.onTurnOn).toHaveBeenCalledOnce()
  await userEvent.keyboard('{Escape}')
  expect(talk.acts.onAway).toHaveBeenCalled()
  rerender(both(view()))
  expect(document.activeElement).toBe(screen.getByLabelText('Message'))
})

it('only turns on what is on the disk already', () => {
  render(both(view({ says: { what: 'offer', bytes: null } })))
  screen.getByRole('button', { name: 'Turn on' })
  expect(screen.queryByText(/MB/)).toBeNull()
})

it('says what went wrong without taking the keyboard, until the next key', async () => {
  const talk = view({ says: { what: 'trouble', text: 'There is no microphone.', canRetry: false } })
  const { rerender } = render(both(view()))
  screen.getByLabelText('Message').focus()
  rerender(both(talk))
  expect(screen.getByRole('alert').textContent).toBe('There is no microphone.')
  expect(document.activeElement).toBe(screen.getByLabelText('Message'))
  await userEvent.keyboard('a')
  expect(talk.acts.onAway).toHaveBeenCalled()
  rerender(both(view({ says: { what: 'trouble', text: 'The disk is full.', canRetry: true } })))
  screen.getByRole('button', { name: 'Try again' })
})

it('keeps words that went nowhere through the next key, and copies them only on a click', async () => {
  const talk = view({ says: { what: 'lost', text: 'Not typed. A question came up.', words: 'Load them.' } })
  render(both(talk))
  screen.getByLabelText('Message').focus()
  await userEvent.keyboard('a')
  expect(screen.getByRole('alert').textContent).toContain('Not typed. A question came up.')
  expect([talk.acts.onAway, talk.acts.onCopy].some((each) => vi.mocked(each).mock.calls.length > 0)).toBe(false)
  await userEvent.click(screen.getByRole('button', { name: 'Copy' }))
  expect(talk.acts.onCopy).toHaveBeenCalledOnce()
  expect(document.activeElement).toBe(screen.getByLabelText('Message'))
  await userEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
  expect(talk.acts.onDrop).toHaveBeenCalledOnce()
})
