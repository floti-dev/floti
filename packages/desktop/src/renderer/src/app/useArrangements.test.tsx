import { useMemo } from 'react'
import { act, cleanup, render, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  activeRef,
  closeTab,
  EMPTY_LAYOUT,
  openTab,
  paneId,
  toSaved,
  type PaneLayout,
  type PaneRef,
  type SavedPaneLayout
} from '@floti/core/types'
import type { BrowserState } from '../../../shared/ipc'
import { FakeChannel } from '../plugins/page.testkit'
import { holdArrangement, showArrangement, WINDOW_ARRANGEMENT } from './arrangements'
import { bridge } from './bridge.testkit'
import { useCarriedSessions } from './hostTabs'
import { PluginFrame } from './PluginFrame'
import { pluginTabKey, resetPluginFrames } from './pluginFrames'
import { SAVE_PANES_MS, useArrangements, useSavedPanes, type ArrangementsState } from './useArrangements'
import { useBrowserShowing } from './useBrowserShowing'
import { useHeldFrames } from './useHeldFrames'

vi.mock('./bridge', () => import('./bridge.testkit'))

const session = (id: number): PaneRef => ({ kind: 'session', id })
const BROWSER: PaneRef = { kind: 'browser' }
const layoutOf = (...refs: PaneRef[]): PaneLayout => refs.reduce((layout, ref) => openTab(layout, ref), EMPTY_LAYOUT)
const tabsOf = (layout: PaneLayout): string[] => layout.groups.flatMap((group) => group.tabs.map(paneId))
const always = (): boolean => true
const NOTHING: readonly PaneRef[] = []

afterEach(cleanup)

describe('the window’s arrangements', () => {
  const start = (saved: SavedPaneLayout | null) =>
    renderHook((props: { saved: SavedPaneLayout | null }) => useArrangements({ ...props, keep: always, extra: NOTHING }), {
      initialProps: { saved }
    })

  it('are the saved one until something is arranged, and this run’s own from then on', () => {
    const { result, rerender } = start(null)
    expect(tabsOf(result.current.onShow)).toEqual([])
    rerender({ saved: toSaved(layoutOf(session(1), session(2))) })
    expect(tabsOf(result.current.onShow)).toEqual(['session:1', 'session:2'])
    expect(result.current.held).toEqual([result.current.onShow])
    expect(result.current.notShown).toEqual([])

    act(() => {
      result.current.commit((layout) => closeTab(layout, 'session:1'))
      result.current.commit((layout) => openTab(layout, session(3)))
    })
    rerender({ saved: toSaved(layoutOf(session(9))) })
    expect(tabsOf(result.current.onShow)).toEqual(['session:2', 'session:3'])
  })

  it('save the window’s one, whichever is on show', () => {
    const { result } = start(toSaved(layoutOf(session(1))))
    act(() => result.current.arrange((all) => showArrangement(holdArrangement(all, 'other', layoutOf(session(2))), 'other')))
    expect(tabsOf(result.current.onShow)).toEqual(['session:2'])
    expect(tabsOf(result.current.ofWindow)).toEqual(['session:1'])
  })
})

describe('saving the panes', () => {
  beforeEach(() => void vi.useFakeTimers())
  afterEach(() => void vi.useRealTimers())

  it('writes the last of a run of changes once, and nothing before settings are read or for what is stored', () => {
    const write = vi.fn()
    const { rerender } = renderHook(
      ({ layout, saved, loaded }: { layout: PaneLayout; saved: SavedPaneLayout | null; loaded: boolean }) =>
        useSavedPanes(layout, saved, loaded, write),
      { initialProps: { layout: layoutOf(session(1)), saved: null as SavedPaneLayout | null, loaded: false } }
    )
    vi.advanceTimersByTime(SAVE_PANES_MS)
    expect(write).not.toHaveBeenCalled()

    rerender({ layout: layoutOf(session(1)), saved: null, loaded: true })
    vi.advanceTimersByTime(SAVE_PANES_MS - 1)
    const last = layoutOf(session(1), session(2))
    rerender({ layout: last, saved: null, loaded: true })
    vi.advanceTimersByTime(SAVE_PANES_MS)
    expect(write.mock.calls).toEqual([[toSaved(last)]])

    rerender({ layout: last, saved: toSaved(last), loaded: true })
    vi.advanceTimersByTime(SAVE_PANES_MS)
    expect(write).toHaveBeenCalledTimes(1)
  })
})

describe('an arrangement held and not on show', () => {
  const tab = (name: string): Extract<PaneRef, { kind: 'plugin' }> => ({ kind: 'plugin', plugin: 'sample', tab: name, params: {}, title: null })
  const page = { id: 1, url: 'http://localhost:3000/' } as BrowserState
  const views = new Map([[1, page]])

  beforeEach(() => {
    vi.stubGlobal('MessageChannel', FakeChannel)
    bridge.whenUnanswered('pending')
    // Chromium's state-preserving move, which jsdom does not have.
    Object.defineProperty(Element.prototype, 'moveBefore', {
      value(this: Element, node: Node, child: Node | null) {
        this.insertBefore(node, child)
      },
      configurable: true
    })
  })
  afterEach(() => {
    cleanup()
    resetPluginFrames()
    delete (Element.prototype as { moveBefore?: unknown }).moveBefore
    vi.unstubAllGlobals()
    bridge.reset()
  })

  /** The window as App wires it: what is open read from `held`, what is drawn from `onShow`. */
  function openWindow() {
    const carried = vi.fn()
    const showing = vi.fn()
    const now = {} as { state: ArrangementsState }
    function Window(): React.JSX.Element {
      const state = useArrangements({ saved: null, keep: always, extra: [BROWSER] })
      now.state = state
      const front = state.onShow.groups.map(activeRef)
      useCarriedSessions(state.held, [], carried)
      useHeldFrames(state.held)
      const browserShown = front.some((ref) => ref?.kind === 'browser')
      useBrowserShowing({ views, setShowing: showing }, useMemo(() => new Set(browserShown ? [1] : []), [browserShown]))
      return (
        <>
          {front.map((ref) =>
            ref?.kind !== 'plugin' ? null : (
              <PluginFrame
                key={paneId(ref)}
                pluginName="Sample"
                spec={{
                  key: pluginTabKey(ref),
                  plugin: ref.plugin,
                  revision: 1,
                  url: `floti-plugin://sample/${ref.tab}.html`,
                  surface: 'tab',
                  name: ref.tab,
                  params: {},
                  title: ref.tab
                }}
              />
            )
          )}
        </>
      )
    }
    render(<Window />)
    const frame = (name: string): HTMLIFrameElement | null => document.querySelector(`iframe[src$="/${name}.html"]`)
    return { carried, showing, now, frame, parked: () => document.querySelector('[data-frame-parking]') }
  }

  it('keeps its terminals’ streams, its plugin’s frame and its web page, and ends them once nothing holds them', () => {
    const { carried, showing, now, frame, parked } = openWindow()
    act(() => now.state.commit((layout) => openTab(openTab(openTab(layout, session(1)), BROWSER), tab('board'))))
    const board = frame('board')
    expect(board).not.toBeNull()

    // Another arrangement comes on show.
    act(() =>
      now.state.arrange((all) => showArrangement(holdArrangement(all, 'other', layoutOf(session(2), tab('notes'))), 'other'))
    )
    expect(tabsOf(now.state.onShow)).toEqual(['session:2', paneId(tab('notes'))])
    expect(carried).toHaveBeenLastCalledWith([1, 2], 'local')
    // The same page, parked and not loaded again.
    expect(frame('board')).toBe(board)
    expect(parked()?.contains(board)).toBe(true)
    expect(frame('notes')).not.toBeNull()
    expect(showing).toHaveBeenLastCalledWith(1, false)

    // And back.
    const notes = frame('notes')
    act(() => now.state.arrange((all) => showArrangement(all, WINDOW_ARRANGEMENT)))
    expect(frame('board')).toBe(board)
    expect(parked()?.contains(board)).toBe(false)
    expect(parked()?.contains(notes)).toBe(true)
    act(() => now.state.commit((layout) => openTab(layout, BROWSER)))
    expect(showing).toHaveBeenLastCalledWith(1, true)

    // Gone from every arrangement: the stream and the frame end.
    act(() => now.state.commitHeld((layout) => closeTab(closeTab(layout, 'session:2'), paneId(tab('notes')))))
    expect(carried).toHaveBeenLastCalledWith([1], 'local')
    expect(frame('notes')).toBeNull()
    expect(frame('board')).toBe(board)
  })
})
