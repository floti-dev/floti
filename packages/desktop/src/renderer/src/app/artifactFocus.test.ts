import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { guardFocus, LOOK_EVERY_MS } from './artifactFocus'

let field: HTMLInputElement
let other: HTMLIFrameElement
let frame: HTMLIFrameElement
/** What main says of the last press in the window or a frame of it. */
let ago: number | null
let stop: () => void

beforeEach(() => {
  vi.useFakeTimers()
  document.body.innerHTML = '<input><iframe tabindex="0"></iframe><iframe tabindex="0"></iframe>'
  field = document.querySelector('input')!
  ;[other, frame] = document.querySelectorAll('iframe') as unknown as [HTMLIFrameElement, HTMLIFrameElement]
  ago = null
  field.focus()
  stop = guardFocus({ view: window, isFrame: (element) => element === frame, pressedAgo: () => Promise.resolve(ago) })
})
afterEach(() => {
  stop()
  vi.useRealTimers()
})

/** The page's own script takes the focus, as a frame does: the window only loses it. */
const takes = async (): Promise<void> => {
  frame.focus()
  window.dispatchEvent(new Event('blur'))
  await vi.advanceTimersByTimeAsync(0)
}

it('gives the keyboard back when a page takes it by itself, each time it does', async () => {
  await takes()
  expect(document.activeElement).toBe(field)
  await takes()
  expect(document.activeElement).toBe(field)
})

it('leaves it with a page somebody pressed, until they go elsewhere', async () => {
  await vi.advanceTimersByTimeAsync(500)
  ago = 5
  await takes()
  expect(document.activeElement).toBe(frame)
  ago = 60_000
  await vi.advanceTimersByTimeAsync(LOOK_EVERY_MS * 4)
  expect(document.activeElement).toBe(frame)
  field.focus()
  await takes()
  expect(document.activeElement).toBe(field)
})

it('takes a press outside the page for no press in it', async () => {
  await vi.advanceTimersByTimeAsync(500)
  window.dispatchEvent(new Event('pointerdown'))
  await vi.advanceTimersByTimeAsync(100)
  ago = 101
  await takes()
  expect(document.activeElement).toBe(field)
})

it.each([
  ['Tab into the page', false, true],
  ['Tab a terminal took for itself', true, false]
])('%s', async (_, prevented, stays) => {
  const key = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
  if (prevented) field.addEventListener('keydown', (event) => event.preventDefault())
  field.dispatchEvent(key)
  await takes()
  expect(document.activeElement).toBe(stays ? frame : field)
})

it('leaves it with a page somebody touched, and not after a key somebody typed elsewhere', async () => {
  vi.stubGlobal('navigator', { userActivation: { isActive: true } })
  await vi.advanceTimersByTimeAsync(10_000)
  // As a terminal and Floti's shortcuts do, so the key never comes back up to the window.
  field.addEventListener('keydown', (event) => event.stopPropagation())
  field.dispatchEvent(new KeyboardEvent('keydown', { key: 'n', bubbles: true }))
  await takes()
  expect(document.activeElement).toBe(field)
  await vi.advanceTimersByTimeAsync(10_000)
  await takes()
  expect(document.activeElement).toBe(frame)
  vi.unstubAllGlobals()
})

it('gives it back to another frame, which the window hears nothing of', async () => {
  other.focus()
  await vi.advanceTimersByTimeAsync(LOOK_EVERY_MS)
  frame.focus()
  await vi.advanceTimersByTimeAsync(LOOK_EVERY_MS)
  expect(document.activeElement).toBe(other)
})
