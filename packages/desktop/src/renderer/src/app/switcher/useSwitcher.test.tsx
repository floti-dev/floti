import { act, renderHook } from '@testing-library/react'
import { useState } from 'react'
import { beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, EMPTY_ARRANGEMENT, sessionRef, type SessionRecord } from '@floti/core/types'
import { overlayMounted } from '@floti/ui'
import type { PanelCommand } from '../../../../shared/panelKeys'
import { bridge } from '../bridge.testkit'
import type { PanelFacts } from '../panels/panelSubject'
import { usedBefore } from './stops'
import { groupRow, sessionRow } from './stops.testkit'
import { useSwitcher } from './useSwitcher'

vi.mock('../bridge', () => import('../bridge.testkit'))

const facts = { sessionOf: ({ id }: { id: number }) => ({ name: `s${String(id)}`, icon: { kind: 'session', backend: null }, owner: null, facts: [] }) } as unknown as PanelFacts
const keyboard = { note: vi.fn(), end: vi.fn() }

/** The window with a group and two sessions, where going to a session `apart` changes nothing on show. */
function world(start: string | null = 'session:1', { covered = false, apart = '' } = {}) {
  const went = vi.fn()
  const { result } = renderHook(() => {
    const [shown, setShown] = useState(start)
    const id = Number(/^session:(\d+)$/.exec(shown ?? '')?.[1] ?? 0)
    return useSwitcher({
      groups: [groupRow('shop')],
      sessions: [sessionRow(1), sessionRow(2)],
      inside: () => ({ sessions: [], arrangement: EMPTY_ARRANGEMENT }),
      recordOf: (_, row) => ({ id: Number(row.split(':')[1]), parentId: null, startedAt: '2026-12-28T00:00:00Z' }) as SessionRecord,
      arrangements: { shown, onShow: id === 0 ? EMPTY_ARRANGEMENT : arrangementOf(sessionRef(id)), ownOf: () => undefined, usedBefore: () => null },
      ownerOf: ({ id: session }) => `c${String(session)}`,
      stays: () => true,
      facts,
      covered,
      now: Date.now(),
      go: (stop, panel) => {
        went(stop.key, panel)
        if (stop.key !== apart) setShown(stop.key)
      },
      keyboard
    })
  })
  const press = (command: PanelCommand, more: { window?: string; from?: string } = {}): void => act(() => bridge.emit('panelKeys:state', { on: false, command, ...more }))
  return { press, went, now: () => result.current }
}
const next = { do: 'cycle', step: 1 } as const

beforeEach(() => {
  bridge.reset()
  vi.clearAllMocks()
})

it('goes through every one and round, each from where the last left off', () => {
  const { press, went } = world()
  for (let time = 0; time < 3; time++) press(next)
  press({ do: 'cycle', step: -1 })
  expect(went.mock.calls.map(([key]) => key as string)).toEqual(['session:2', 'group:local:shop', 'session:1', 'group:local:shop'])
})

it('goes on past a session that is in a window of its own', () => {
  const { press, went } = world('session:1', { apart: 'session:2' })
  press(next)
  press(next)
  expect(went.mock.calls.map(([key]) => key as string)).toEqual(['session:2', 'group:local:shop'])
})

it('opens with nothing on show and under a page, and not over a dialog', () => {
  const none = world(null)
  none.press({ do: 'switch' })
  expect(none.now().isOpen).toBe(true)
  expect(none.now().find('')).toHaveLength(3)
  const under = world('session:1', { covered: true })
  under.press({ do: 'switch' })
  expect(under.now().find('').some(({ isHere }) => isHere)).toBe(false)
  const over = world()
  let close = (): void => undefined
  act(() => (close = overlayMounted()))
  over.press({ do: 'switch' })
  over.press(next)
  expect(over.now().isOpen).toBe(false)
  expect(over.went).not.toHaveBeenCalled()
  act(() => close())
})

it('starts at the one used before this, and goes to the one chosen', () => {
  const { press, went, now } = world()
  press(next)
  press({ do: 'switch' })
  const tiles = now().find('')
  expect(tiles.find(({ isHere }) => isHere)?.key).toBe('session:2')
  expect(usedBefore(tiles)).toBe('session:1')
  act(() => now().go(tiles.find(({ key }) => key === 'session:1')!))
  expect(went).toHaveBeenLastCalledWith('session:1', null)
  expect(now().isOpen).toBe(false)
  expect(keyboard.end).toHaveBeenCalledExactlyOnceWith(false)
})

it('leaves everything as it was, the keyboard and a panel’s own window it was opened from too', () => {
  const { press, went, now } = world()
  press({ do: 'switch' }, { from: 'floti-panel-1' })
  expect(keyboard.note).toHaveBeenCalledOnce()
  act(() => now().dismiss())
  expect(now().isOpen).toBe(false)
  expect(keyboard.end).toHaveBeenCalledExactlyOnceWith(true)
  expect(bridge.sent('panelWindow:show')).toEqual([{ name: 'floti-panel-1' }])
  expect(went).not.toHaveBeenCalled()
})
