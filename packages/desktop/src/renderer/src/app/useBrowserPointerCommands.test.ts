import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { bridge } from './bridge.testkit'
import { BROWSER_PAGE_ATTRIBUTE, useBrowserPointerCommands } from './useBrowserPointerCommands'

vi.mock('./bridge', () => import('./bridge.testkit'))

/** What holds a page's view and bar, with a box jsdom does not lay out. */
function pageAt(id: number, left: number, right: number): void {
  const element = document.createElement('div')
  element.setAttribute(BROWSER_PAGE_ATTRIBUTE, String(id))
  element.getBoundingClientRect = () => new DOMRect(left, 100, right - left, 600)
  document.body.append(element)
}
const onShow = (...ids: number[]): ReadonlySet<number> => new Set(ids)

beforeEach(() => {
  bridge.reset()
  pageAt(7, 300, 1000)
})

afterEach(() => document.body.replaceChildren())

describe('the mouse back and forward buttons', () => {
  it('act on the page the pointer is over, wherever the focus is', () => {
    const run = vi.fn()
    pageAt(8, 1000, 1400)
    const pages = onShow(7, 8)
    renderHook(() => useBrowserPointerCommands(pages, run))
    act(() => bridge.emit('browser:pointerCommand', { command: 'back', at: { x: 600, y: 400 } }))
    act(() => bridge.emit('browser:pointerCommand', { command: 'forward', at: { x: 300, y: 100 } }))
    act(() => bridge.emit('browser:pointerCommand', { command: 'back', at: { x: 1000, y: 100 } }))
    expect(run.mock.calls).toEqual([
      [7, 'back'],
      [7, 'forward'],
      [8, 'back']
    ])
  })

  it('do nothing with the pointer outside every page', () => {
    const run = vi.fn()
    const pages = onShow(7)
    renderHook(() => useBrowserPointerCommands(pages, run))
    for (const at of [{ x: 100, y: 400 }, { x: 1000, y: 400 }, { x: 600, y: 99 }, { x: 600, y: 700 }]) {
      act(() => bridge.emit('browser:pointerCommand', { command: 'back', at }))
    }
    expect(run).not.toHaveBeenCalled()
  })

  it('do nothing over a page that is not on show', () => {
    const run = vi.fn()
    const pages = onShow(8)
    renderHook(() => useBrowserPointerCommands(pages, run))
    act(() => bridge.emit('browser:pointerCommand', { command: 'back', at: { x: 600, y: 400 } }))
    expect(run).not.toHaveBeenCalled()
  })
})
