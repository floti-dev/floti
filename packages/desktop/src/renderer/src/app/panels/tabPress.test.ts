import { cleanup, fireEvent, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { takeTabPress, useTabPress } from './tabPress'

const add = (html: string): HTMLElement => {
  document.body.innerHTML = html
  return document.body.querySelector('button')!
}
const asks = (press: () => unknown): boolean => (press(), takeTabPress())

beforeEach(() => void renderHook(() => useTabPress()))
afterEach(cleanup)

it('asks for a tab with Ctrl or the middle button, until the next press', () => {
  const button = add('<button data-opens-panel>File</button>')
  expect(asks(() => fireEvent.pointerDown(button, { button: 0, ctrlKey: true }))).toBe(true)
  fireEvent.pointerDown(button, { button: 0, ctrlKey: true })
  expect(asks(() => fireEvent.keyDown(button, { key: 'Control', ctrlKey: true }))).toBe(true)
  fireEvent.pointerDown(button, { button: 0, ctrlKey: true })
  expect(asks(() => fireEvent.pointerDown(button, { button: 0 }))).toBe(false)
  expect(asks(() => fireEvent.pointerDown(button, { button: 1 }))).toBe(true)
  fireEvent.pointerDown(button, { button: 1 })
  expect(asks(() => fireEvent.keyDown(button, { key: 'a' }))).toBe(false)
  expect(asks(() => fireEvent.keyDown(button, { key: 'Enter', ctrlKey: true }))).toBe(true)
})

it('leaves nothing for a press in a frame, which is not heard: neither a middle press that closed a tab nor one that opened something', () => {
  const inFrame = (): undefined => undefined
  fireEvent.pointerDown(add('<button role="tab">Notes</button>'), { button: 1 })
  expect(asks(inFrame)).toBe(false)
  expect(asks(() => fireEvent.pointerDown(add('<button data-opens-panel>File</button>'), { button: 0, ctrlKey: true }))).toBe(true)
  expect(asks(inFrame)).toBe(false)
})

it('does not in a terminal, where Ctrl follows a link', () => {
  fireEvent.pointerDown(add('<div class="xterm"><button>Link</button></div>'), { button: 0, ctrlKey: true })
  expect(takeTabPress()).toBe(false)
})

it('takes a middle press for a press only on what opens in a panel', () => {
  const pressed = vi.fn()
  const middle = (html: string): void => {
    const button = add(html)
    button.addEventListener('click', pressed)
    fireEvent(button, new MouseEvent('auxclick', { bubbles: true, button: 1 }))
  }
  middle('<button>Delete</button>')
  expect(pressed).not.toHaveBeenCalled()
  middle('<button data-opens-panel>File</button>')
  expect(pressed).toHaveBeenCalledOnce()
})
