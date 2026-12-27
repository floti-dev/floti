import { cleanup, fireEvent, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { pressAsksForTab, useTabPress } from './tabPress'

const add = (html: string): HTMLElement => {
  document.body.innerHTML = html
  return document.body.querySelector('button')!
}

beforeEach(() => void renderHook(() => useTabPress()))
afterEach(cleanup)

it('asks for a tab with Ctrl or the middle button, until the next press', () => {
  const button = add('<button>File</button>')
  const asks = (press: () => unknown): boolean => (press(), pressAsksForTab())
  expect(asks(() => fireEvent.pointerDown(button, { button: 0, ctrlKey: true }))).toBe(true)
  expect(asks(() => fireEvent.keyDown(button, { key: 'Control', ctrlKey: true }))).toBe(true)
  expect(asks(() => fireEvent.pointerDown(button, { button: 0 }))).toBe(false)
  expect(asks(() => fireEvent.pointerDown(button, { button: 1 }))).toBe(true)
  expect(asks(() => fireEvent.keyDown(button, { key: 'a' }))).toBe(false)
  expect(asks(() => fireEvent.keyDown(button, { key: 'Enter', ctrlKey: true }))).toBe(true)
})

it('does not in a terminal, where Ctrl follows a link', () => {
  fireEvent.pointerDown(add('<div class="xterm"><button>Link</button></div>'), { button: 0, ctrlKey: true })
  expect(pressAsksForTab()).toBe(false)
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
