import { fireEvent, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { overlayMounted, type OwnWindow } from '@floti/ui'
import { bridge } from '../bridge.testkit'
import { addPanelWindow, eachWindow, onWindowInFront, panelWindowName, windowInFront, windowNamed } from './flotiWindows'
import { comeHome, keysTaken, useWindowKeys } from './useWindowKeys'

vi.mock('../bridge', () => import('../bridge.testkit'))

let view: OwnWindow
let gone: () => void
beforeEach(() => {
  bridge.reset()
  view = document.body.appendChild(document.createElement('iframe')).contentWindow as OwnWindow
  gone = addPanelWindow(view, 'panel')
})
afterEach(() => {
  gone()
  vi.restoreAllMocks()
  document.body.replaceChildren()
})

it('knows a panel’s window by its name while it is open', () => {
  expect([panelWindowName(view), panelWindowName(window), panelWindowName(null)]).toEqual(['panel', undefined, undefined])
  expect([windowNamed('panel'), windowNamed(undefined)]).toEqual([view, window])
  gone()
  expect([panelWindowName(view), windowNamed('panel')]).toEqual([undefined, null])
})

it('does something in every window, in those that open later too, and undoes it as each goes', () => {
  gone()
  const [attach, detach] = [vi.fn(), vi.fn()]
  const stop = eachWindow((each) => {
    attach(each)
    return () => detach(each)
  })
  gone = addPanelWindow(view, 'panel')
  expect(attach.mock.calls).toEqual([[window], [view]])
  gone()
  expect(detach.mock.calls).toEqual([[view]])
  stop()
  expect(detach.mock.calls).toEqual([[view], [window]])
})

it('says which window somebody is in, and hears of a change in any', () => {
  vi.spyOn(document, 'hasFocus').mockReturnValue(false)
  const there = vi.spyOn(view.document, 'hasFocus').mockReturnValue(true)
  expect(windowInFront()).toBe(view)
  there.mockReturnValue(false)
  expect(windowInFront()).toBeNull()
  const heard = vi.fn()
  const stop = onWindowInFront(heard)
  fireEvent.blur(view)
  fireEvent.focus(window)
  expect(heard).toHaveBeenCalledTimes(2)
  stop()
})

it('hears the shortcuts of every window, but for one with a dialog in it, and brings Floti’s forward for its own', () => {
  const heard = vi.fn()
  renderHook(() => useWindowKeys((event, at) => heard(event.key, at, keysTaken(at))))
  fireEvent.keyDown(view.document.body, { key: 'p' })
  const close = overlayMounted(view)
  fireEvent.keyDown(view.document.body, { key: 'q' })
  fireEvent.keyDown(document.body, { key: 'r' })
  close()
  expect(heard.mock.calls).toEqual([['p', view, false], ['q', view, true], ['r', window, false]])
  comeHome(window)
  expect(bridge.sent('panelWindow:show')).toEqual([])
  comeHome(view)
  expect(bridge.sent('panelWindow:show')).toEqual([{ name: null }])
})
