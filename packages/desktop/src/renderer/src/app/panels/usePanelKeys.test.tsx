import { act, renderHook } from '@testing-library/react'
import { useState } from 'react'
import { beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, EMPTY_ARRANGEMENT, focusedPanel, focusPanel, openPanel, paneId, paneRects, panelsOf, sessionRef, type Arrangement, type PanelRef } from '@floti/core/types'
import type { PanelCommand } from '../../../../shared/panelKeys'
import { overlayMounted } from '@floti/ui'
import { bridge } from '../bridge.testkit'
import { usePanelKeys } from './usePanelKeys'

vi.mock('../bridge', () => import('../bridge.testkit'))

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const SESSION = 'session:1'
const two = focusPanel(openPanel(arrangementOf(sessionRef(1)), FILE, { maker: sessionRef(1) }), SESSION)

function show(start: Arrangement, covered = false) {
  const did = { close: vi.fn(), keyboardToPanel: vi.fn(), onSplit: vi.fn() }
  const { result } = renderHook(() => {
    const [now, commit] = useState(start)
    return { now, keys: usePanelKeys({ onShow: now, covered, commit, gap: 0, ...did }) }
  })
  const press = (command: PanelCommand | null, on = false): void => act(() => bridge.emit('panelKeys:state', { on, command }))
  return { ...did, press, now: () => result.current.now, keys: () => result.current.keys }
}
const inFocus = (now: Arrangement): string => paneId(focusedPanel(now)!)

beforeEach(() => {
  bridge.reset()
  document.body.innerHTML = '<div data-panel-focused><header data-panel-header></header></div><div data-pane-grid></div>'
  Object.defineProperties(document.querySelector('[data-pane-grid]')!, { clientWidth: { value: 1000 }, clientHeight: { value: 800 } })
})

it('goes to the panel on a side, and gives it the keyboard', () => {
  const { press, now, keyboardToPanel } = show(two)
  press({ do: 'go', edge: 'right' })
  expect(inFocus(now())).toBe(paneId(FILE))
  press({ do: 'go', edge: 'right' })
  expect(inFocus(now())).toBe(paneId(FILE))
  expect(keyboardToPanel).toHaveBeenCalledTimes(2)
})

it('moves, sizes and zooms the panel in focus', () => {
  const { press, now } = show(two)
  press({ do: 'size', edge: 'right' })
  expect([...paneRects(now().tiled).values()].map(({ width }) => Math.round(width * 100))).toEqual([54, 46])
  press({ do: 'zoom' })
  expect(now().zoomed).toBe(SESSION)
  press({ do: 'zoom' })
  press({ do: 'move', edge: 'right' })
  expect(panelsOf(now()).map(paneId)).toEqual([paneId(FILE), SESSION])
})

it('gives the panels their places back on Escape, and changes nothing while none is zoomed', () => {
  const { press, now, keyboardToPanel } = show(two)
  press({ do: 'restore' })
  expect(now()).toBe(two)
  expect(keyboardToPanel).not.toHaveBeenCalled()
  press({ do: 'zoom' })
  press({ do: 'restore' })
  expect(now().zoomed).toBeNull()
  expect(inFocus(now())).toBe(SESSION)
})

it('floats the panel in focus, moves and sizes it by a step, and sets it back', () => {
  const { press, now } = show(two)
  press({ do: 'float' })
  expect(now().floating.map(({ ref }) => paneId(ref))).toEqual([SESSION])
  press({ do: 'move', edge: 'right' })
  press({ do: 'move', edge: 'top' })
  press({ do: 'size', edge: 'left' })
  press({ do: 'size', edge: 'bottom' })
  const { x, y, width, height } = now().floating[0]!.at
  // Of 1000 by 800: 200, 120, 600 and 560 before.
  expect([x * 1000, y * 800, width * 1000, height * 800].map(Math.round)).toEqual([240, 80, 560, 600])
  press({ do: 'go', edge: 'left' })
  expect(inFocus(now())).toBe(paneId(FILE))
  press({ do: 'go', edge: 'left' })
  press({ do: 'float' })
  expect(now().floating).toEqual([])
  expect(panelsOf(now())).toHaveLength(2)
})

it('leaves a panel alone as it is', () => {
  const alone = arrangementOf(sessionRef(1))
  const { press, now } = show(alone)
  for (const command of [{ do: 'zoom' }, { do: 'float' }, { do: 'move', edge: 'left' }, { do: 'size', edge: 'left' }, { do: 'go', edge: 'left' }] as const) press(command)
  expect(now()).toBe(alone)
})

it('closes the panel in focus, and asks what a split shows', () => {
  const { press, close, onSplit } = show(two)
  press({ do: 'close' })
  expect(close).toHaveBeenCalledWith(SESSION)
  press({ do: 'split', edge: 'bottom' })
  expect(onSplit).toHaveBeenCalledExactlyOnceWith('bottom')
})

it('is on until main says it is not, and main hears that there is nothing to act on under a page over the panels', () => {
  const { press, keys } = show(two)
  press(null, true)
  expect(keys().on).toBe(true)
  press(null)
  expect(keys().on).toBe(false)
  expect(bridge.sent('panelKeys:usable')[0]).toEqual({ isUsable: true })
  bridge.clearRecords()
  const covered = show(two, true)
  covered.press(null, true)
  expect(covered.keys().on).toBe(false)
  covered.press({ do: 'close' })
  expect(covered.close).not.toHaveBeenCalled()
  expect(bridge.sent('panelKeys:usable')).toEqual([{ isUsable: false, why: 'page' }])
})

it('tells main again when main gives up the key with nothing done', () => {
  const { press } = show(two)
  press(null)
  expect(bridge.sent('panelKeys:usable')).toEqual([{ isUsable: true }, { isUsable: true }])
})

it('tells main what keeps the keys from a panel', () => {
  show(two)
  let close = (): void => undefined
  act(() => (close = overlayMounted()))
  act(() => close())
  show(EMPTY_ARRANGEMENT)
  expect(bridge.sent('panelKeys:usable')).toEqual([
    { isUsable: true },
    { isUsable: false, why: 'overlay' },
    { isUsable: true },
    { isUsable: false, why: 'no-panel' }
  ])
})
