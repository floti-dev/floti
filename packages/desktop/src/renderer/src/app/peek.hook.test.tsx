import { LOCAL_HOST_KEY } from '@floti/core/types'
import { act, renderHook } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { usePeek, type PeekedState, type UsePeekDeps } from './peek'

function mount(initial: PeekedState | null) {
  const closedHere: number[] = []
  const state = { current: initial }
  const deps: UsePeekDeps = {
    watch: (_host, id) => () => closedHere.push(id),
    lastLines: () => Promise.resolve(['1 failed']),
    stop: () => Promise.resolve(true),
    openTab: () => undefined,
    closed: () => undefined,
    stateOf: () => state.current
  }
  const view = renderHook(() => usePeek(deps))
  return { ...view, closedHere, state, rerenderWith: (next: typeof initial) => {
    state.current = next
    view.rerender()
  } }
}

describe('the peek in the window', () => {
  it('S1: stays open while its child has nowhere on screen or is a chip', () => {
    const { result, rerenderWith } = mount({ place: 'nowhere', running: true, command: false })
    act(() => result.current.store.open(LOCAL_HOST_KEY, 8, { kind: 'row' }))
    expect(result.current.target).toEqual({ host: LOCAL_HOST_KEY, id: 8, anchor: { kind: 'row' }, grid: null, screenSeen: false, lastLines: null })
    rerenderWith({ place: 'chip', running: true, command: false })
    expect(result.current.target).not.toBeNull()
  })

  it('S3: closes when its child becomes shown here, and closes its stream', () => {
    const { result, rerenderWith, closedHere } = mount({ place: 'nowhere', running: true, command: false })
    act(() => result.current.store.open(LOCAL_HOST_KEY, 8, { kind: 'row' }))
    rerenderWith({ place: 'card', running: true, command: false })
    expect(result.current.target).toBeNull()
    expect(closedHere).toEqual([8])
  })

  it('stays open when its child ends, with the Stop it had gone', () => {
    const { result, rerenderWith } = mount({ place: 'nowhere', running: true, command: false })
    act(() => result.current.store.open(LOCAL_HOST_KEY, 8, { kind: 'row' }))
    rerenderWith({ place: 'nowhere', running: false, command: false })
    expect(result.current.target).not.toBeNull()
  })

  it('has a command’s last lines once it ends with none of its screen sent here', async () => {
    const { result, rerenderWith } = mount({ place: 'chip', running: true, command: true })
    act(() => result.current.store.open(LOCAL_HOST_KEY, 8, { kind: 'row' }))
    rerenderWith({ place: 'chip', running: false, command: true })
    await act(() => Promise.resolve())
    expect(result.current.target?.lastLines).toEqual(['1 failed'])
  })

  it('S2: closes on its close button, and when the window goes', () => {
    const { result, unmount, closedHere } = mount({ place: 'nowhere', running: true, command: false })
    act(() => result.current.store.open(LOCAL_HOST_KEY, 8, { kind: 'row' }))
    act(() => result.current.store.close())
    expect(result.current.target).toBeNull()
    act(() => result.current.store.open(LOCAL_HOST_KEY, 9, { kind: 'row' }))
    unmount()
    expect(closedHere).toEqual([8, 9])
  })
})
