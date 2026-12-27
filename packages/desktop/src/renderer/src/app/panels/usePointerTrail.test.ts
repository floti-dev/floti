import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { OwnWindow } from '@floti/ui'
import { bridge } from '../bridge.testkit'
import { addPanelWindow } from './flotiWindows'
import { usePointerTrail } from './usePointerTrail'

vi.mock('../bridge', () => import('../bridge.testkit'))

/** A panel with a box, which jsdom does not lay out. */
function panelAt(id: string, left: number, right: number): void {
  const element = document.createElement('section')
  element.dataset['panel'] = id
  element.getBoundingClientRect = () => new DOMRect(left, 100, right - left, 600)
  document.body.append(element)
}
const press = (command: 'back' | 'forward' | 'reload', at: { x: number; y: number } | null, name?: string): void =>
  act(() => bridge.emit('browser:pointerCommand', { command, at, ...(name === undefined ? {} : { window: name }) }))

const go = vi.fn()
beforeEach(() => {
  bridge.reset()
  go.mockReset()
  panelAt('file:a', 300, 1000)
  panelAt('browser:8', 1000, 1400)
  renderHook(() => usePointerTrail(go))
})
afterEach(() => document.body.replaceChildren())

it('goes in the panel under the pointer, whichever has the keyboard', () => {
  press('back', { x: 600, y: 400 })
  press('forward', { x: 1000, y: 100 })
  expect(go.mock.calls).toEqual([
    [{ under: 'file:a' }, 'back'],
    [{ under: 'browser:8' }, 'forward']
  ])
})

it('does nothing outside every panel, or for another button', () => {
  for (const at of [{ x: 100, y: 400 }, { x: 1400, y: 400 }, { x: 600, y: 99 }, { x: 600, y: 700 }]) press('back', at)
  press('reload', { x: 600, y: 400 })
  expect(go).not.toHaveBeenCalled()
})

it('goes in a panel’s own window wherever the pointer is there, and in the panel with the keyboard for a key', () => {
  const own = { document: document.implementation.createHTMLDocument(), addEventListener: vi.fn(), removeEventListener: vi.fn() } as unknown as OwnWindow
  const close = addPanelWindow(own, 'panel-1')
  press('back', { x: 5, y: 5 }, 'panel-1')
  press('back', null)
  close()
  press('back', { x: 5, y: 5 }, 'panel-1')
  expect(go.mock.calls).toEqual([
    [{ window: own }, 'back'],
    [null, 'back']
  ])
})
