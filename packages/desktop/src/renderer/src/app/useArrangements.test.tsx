import { useMemo } from 'react'
import { act, cleanup, render, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  arrangementOf,
  focusedPanel,
  floatPanel,
  focusPanel,
  openPanel,
  marksOf,
  paneId,
  panelsOf,
  placePanel,
  sessionRef,
  setAside,
  standingPanels,
  toSavedArrangement,
  type Arrangement,
  type PanelRef
} from '@floti/core/types'
import type { BrowserState } from '../../../shared/ipc'
import { FakeChannel } from '../plugins/page.testkit'
import { closeEverywhere } from './arrangements'
import { bridge } from './bridge.testkit'
import { useCarriedSessions } from './hostPanels'
import { PluginFrame } from './PluginFrame'
import { pluginTabKey, resetPluginFrames } from './pluginFrames'
import type { EarlierTabs } from './keptArrangements'
import { SAVE_PANES_MS, useArrangements, type ArrangementsDeps, type ArrangementsState } from './useArrangements'
import { useBrowserShowing } from './useBrowserShowing'
import { useHeldFrames } from './useHeldFrames'

vi.mock('./bridge', () => import('./bridge.testkit'))
vi.mock('./terminals', () => ({ releaseTerminal: vi.fn() }))

const session = (id: number): PanelRef => ({ kind: 'session', id })
const BROWSER: PanelRef = { kind: 'browser' }
const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const idsOf = (arrangement: Arrangement): string[] => panelsOf(arrangement).map(paneId)
const always = (): boolean => true

afterEach(cleanup)

const NONE_BEFORE: EarlierTabs = { saved: null, ownerOf: () => null }

/** The window's arrangements, over a database that keeps these, with these sessions listed. */
function start(kept: Array<{ host?: string; owner: string; arrangement: Arrangement }>, listed: number[], more: Partial<ArrangementsDeps> = {}) {
  bridge.answer('ownArrangements:read', () => ({
    kept: kept.map(({ host = 'local', owner, arrangement }) => ({ host, owner, layout: toSavedArrangement(arrangement) })),
    tabsBroughtOver: true
  }))
  const deps: ArrangementsDeps = {
    exists: (ref) => ref.kind !== 'session' || listed.includes(ref.id),
    ownerOf: ({ id }) => `c${String(id)}`,
    sessionOf: (_, owner) => listed.filter((id) => `c${String(id)}` === owner).map((id) => sessionRef(id))[0] ?? null,
    earlier: NONE_BEFORE,
    ...more
  }
  return renderHook((props: ArrangementsDeps) => useArrangements(props), { initialProps: deps })
}

describe('the window’s arrangements', () => {
  beforeEach(() => bridge.reset())

  it('begin with the session used last that is still there, as it was left', async () => {
    const left = openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) })
    const { result } = start([{ owner: 'c2', arrangement: arrangementOf(session(2)) }, { owner: 'c1', arrangement: left }], [1])
    expect(result.current.settled).toBe(false)
    await waitFor(() => expect(result.current.settled).toBe(true))
    expect(idsOf(result.current.onShow)).toEqual(['session:1', paneId(FILE)])
  })

  it('begin with the session’s own panel minimized where it was, until the session is shown', async () => {
    const left = setAside(openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) }), 'session:1')
    const { result } = start([{ owner: 'c1', arrangement: left }], [1])
    await waitFor(() => expect(result.current.settled).toBe(true))
    expect([standingPanels(result.current.onShow), result.current.onShow.aside]).toEqual([[FILE], [session(1)]])
    act(() => result.current.show(sessionRef(1)))
    expect(standingPanels(result.current.onShow).map(paneId)).toEqual(['session:1', paneId(FILE)])
  })

  it('have what was open before there were panels as a group until it is opened, and then as what is open with no session', async () => {
    const before = openPanel(arrangementOf(FILE), session(3), { maker: null })
    const kept = [{ owner: 'c1', arrangement: arrangementOf(session(1)) }, { owner: 'open-before', arrangement: before }]
    const { result } = start(kept, [1])
    await waitFor(() => expect(result.current.settled).toBe(true))
    // The session that is gone is not counted.
    expect([...result.current.openBefore].map(([host, all]) => [host, idsOf(all)])).toEqual([['local', [paneId(FILE)]]])
    expect(result.current.loose.size).toBe(0)
    act(() => result.current.showLoose('local'))
    expect(idsOf(result.current.onShow)).toEqual([paneId(FILE)])
    act(() => result.current.show(sessionRef(1)))
    expect([result.current.openBefore.size, result.current.loose.size]).toEqual([0, 1])
    act(() => result.current.removeLoose('local'))
    expect(result.current.loose.size).toBe(0)
    expect(result.current.shown).toBe('session:1')
    expect(bridge.invoked('ownArrangements:remove')).toEqual([{ host: 'local', owner: 'open-before' }])

    cleanup()
    bridge.reset()
    const again = start(kept, [1]).result
    await waitFor(() => expect(again.current.settled).toBe(true))
    act(() => again.current.showLoose('local'))
    act(() => again.current.change((all) => closeEverywhere(all, paneId(FILE))))
    expect(again.current.loose.size).toBe(0)
    act(() => again.current.open(BROWSER, { host: 'local' }))
    expect(idsOf(again.current.onShow)).not.toContain(paneId(FILE))
  })

  it('draw no panel under its least width: what was kept so is brought to the room, and one opened takes the place of the one longest out of focus', async () => {
    const file = (name: string): PanelRef => ({ kind: 'file', root: '/work', path: `/work/${name}` })
    const [a, b, c] = [file('a'), file('b'), file('c')]
    const row = [a, b].reduce((all, ref) => placePanel(all, ref, null, 'right'), arrangementOf(session(1)))
    const { result } = start([{ owner: 'c1', arrangement: row }], [1], { roomOf: () => ({ width: 640, height: 300, gap: 1 }) })
    await waitFor(() => expect(result.current.settled).toBe(true))
    expect(standingPanels(result.current.onShow)).toHaveLength(3)
    expect(result.current.onShow.tiled.root).toMatchObject({ sizes: expect.arrayContaining([expect.closeTo(200 / 638, 2)]) as unknown })
    act(() => result.current.commit((now) => focusPanel(focusPanel(now, paneId(a)), 'session:1')))
    act(() => result.current.commit((now) => placePanel(now, c, null, 'right')))
    expect(standingPanels(result.current.onShow).map(paneId)).toEqual(['session:1', a, c].map((ref) => (typeof ref === 'string' ? ref : paneId(ref))))
    expect(result.current.onShow.aside.map(paneId)).toEqual([paneId(b)])
  })

  it('mark what comes on show, whatever is set aside for it, and leave the mark where an agent opens', async () => {
    const terminal = (id: number): PanelRef => ({ kind: 'terminal', id, path: '/work' })
    const { result } = start([{ owner: 'c1', arrangement: arrangementOf(session(1)) }], [1, 2, 3], { roomOf: () => ({ width: 640, height: 300, gap: 1 }) })
    await waitFor(() => expect(result.current.settled).toBe(true))
    const marked = (): string => paneId(focusedPanel(result.current.onShow)!)
    const how = { maker: sessionRef(1), host: 'local' }
    const ways: Array<[PanelRef, () => void]> = [
      ...[1, 2, 3, 4, 5].map((id): [PanelRef, () => void] => [terminal(id), () => result.current.open(terminal(id), how)]),
      [FILE, () => result.current.open(FILE, how)],
      [BROWSER, () => result.current.open(BROWSER, { ...how, keep: true })],
      [terminal(1), () => result.current.commit((now) => focusPanel(now, 'terminal:1'))],
      [terminal(2), () => result.current.commit((now) => openPanel(now, terminal(2), { maker: sessionRef(1) }))],
      [session(2), () => result.current.showBeside(sessionRef(2), sessionRef(1))],
      [session(3), () => result.current.commit((now) => placePanel(now, session(3), 'session:1', 'right'))]
    ]
    for (const [ref, comes] of ways) {
      act(comes)
      expect(marked()).toBe(paneId(ref))
    }
    expect(result.current.onShow.aside.length).toBeGreaterThan(4)
    act(() => result.current.openFor(terminal(9), [sessionRef(1)]))
    expect(standingPanels(result.current.onShow).map(paneId)).toContain('terminal:9')
    expect(marked()).toBe('session:3')
  })

  it('wait to show one until it is known which sessions there are, and show none when none is left', async () => {
    const { result, rerender } = start([{ owner: 'c1', arrangement: arrangementOf(session(1)) }], [], { earlier: null })
    await act(async () => Promise.resolve())
    expect(result.current.settled).toBe(false)
    rerender({ exists: () => false, ownerOf: () => '', sessionOf: () => null, earlier: NONE_BEFORE })
    await waitFor(() => expect(result.current.settled).toBe(true))
    expect(result.current.shown).toBeNull()
  })

  it('show a session pressed in the meantime, in what was kept for it', async () => {
    const left = openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) })
    const { result } = start([{ owner: 'c2', arrangement: arrangementOf(session(2)) }, { owner: 'c1', arrangement: left }], [1, 2])
    await waitFor(() => expect(result.current.shown).toBe('session:2'))
    act(() => result.current.show(sessionRef(1)))
    expect(idsOf(result.current.onShow)).toEqual(['session:1', paneId(FILE)])
    expect(result.current.held.map(paneId)).toContain('session:2')
  })

  it('show a session on another computer in what was kept under its row, once that computer says its conversation', async () => {
    const left = openPanel(arrangementOf(sessionRef(7, 'build-box')), FILE, { maker: sessionRef(7, 'build-box') })
    bridge.answer('ownArrangements:rename', () => undefined)
    bridge.answer('ownArrangements:write', () => undefined)
    const { result } = start([{ host: 'build-box', owner: 'row-7', arrangement: left }], [7])
    await waitFor(() => expect(result.current.settled).toBe(true))
    act(() => result.current.show(sessionRef(7, 'build-box')))
    expect(idsOf(result.current.onShow)).toEqual([paneId(sessionRef(7, 'build-box')), paneId(FILE)])
    expect(bridge.invoked('ownArrangements:rename')).toEqual([{ host: 'build-box', from: 'row-7', to: 'c7' }])
  })

  it('have the panels that were out in windows, behind what is on show, once their session is there', async () => {
    const at = { x: 10, y: 20, width: 800, height: 600, state: 'normal' } as const
    const both = openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) })
    const kept = [
      { owner: 'c2', arrangement: arrangementOf(session(2)) },
      { owner: 'c1', arrangement: floatPanel(both, paneId(FILE), at) },
      { owner: 'c3', arrangement: floatPanel(arrangementOf(session(3)), 'session:3', at) }
    ]
    const listed = [1, 2]
    const { result, rerender } = start(kept, listed)
    await waitFor(() => expect(result.current.out).toEqual([{ id: paneId(FILE), ref: FILE, window: at, key: 'session:1' }]))
    expect(result.current.shown).toBe('session:2')
    listed.push(3)
    rerender({
      exists: (ref) => ref.kind !== 'session' || listed.includes(ref.id),
      ownerOf: ({ id }) => `c${String(id)}`,
      sessionOf: (_, owner) => listed.filter((id) => `c${String(id)}` === owner).map((id) => sessionRef(id))[0] ?? null,
      earlier: NONE_BEFORE
    })
    await waitFor(() => expect(result.current.out.map(({ id }) => id)).toEqual([paneId(FILE), 'session:3']))
    expect(result.current.shown).toBe('session:2')
  })

  it('have the session used last again when every panel of it is out', async () => {
    const at = { x: 10, y: 20, width: 800, height: 600, state: 'normal' } as const
    const both = openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) })
    const all = floatPanel(floatPanel(both, 'session:1', at), paneId(FILE), at)
    const { result } = start([{ owner: 'c1', arrangement: all }], [1])
    await waitFor(() => expect(result.current.settled).toBe(true))
    expect(result.current.shown).toBe('session:1')
    expect(result.current.out.map(({ id }) => id)).toEqual(['session:1', paneId(FILE)])
    expect(bridge.invoked('ownArrangements:remove')).toEqual([])
  })

  it('bring the window of a panel that is out to the front, and open what is asked for from it in its arrangement', async () => {
    const raise = vi.fn()
    let inFront: string | null = null
    const both = openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) })
    const kept = [{ owner: 'c2', arrangement: arrangementOf(session(2)) }, { owner: 'c1', arrangement: floatPanel(both, 'session:1') }]
    const { result } = start(kept, [1, 2], { raise, windowInFront: () => inFront })
    await waitFor(() => expect(result.current.out).toHaveLength(1))
    act(() => result.current.show(sessionRef(1)))
    expect(raise).toHaveBeenLastCalledWith('session:1')
    act(() => result.current.show(sessionRef(2)))
    inFront = 'session:1'
    act(() => result.current.open(BROWSER, { host: 'local' }))
    expect(result.current.shown).toBe('session:1')
    expect(idsOf(result.current.onShow)).toContain(paneId(BROWSER))
    expect(marksOf(result.current.onShow, paneId(BROWSER)).maker).toEqual(sessionRef(1))
  })

  it('close a panel in the arrangement it belongs to, and say whether another has it', async () => {
    const both = (id: number): Arrangement => openPanel(arrangementOf(session(id)), FILE, { maker: sessionRef(id) })
    const { result } = start([{ owner: 'c2', arrangement: both(2) }, { owner: 'c1', arrangement: both(1) }], [1, 2])
    await waitFor(() => expect(result.current.shown).toBe('session:2'))
    act(() => result.current.show(sessionRef(1)))
    const said: boolean[] = []
    act(() => void said.push(result.current.closeAt('session:2', paneId(FILE))))
    expect(idsOf(result.current.at('session:2'))).toEqual(['session:2'])
    act(() => void said.push(result.current.closeAt('session:1', paneId(FILE))))
    expect(said).toEqual([false, true])
    expect(result.current.held.map(paneId)).not.toContain(paneId(FILE))
  })

  it('count a closed terminal as no session’s at once, before what is held is kept', async () => {
    const beside = (id: number): Arrangement => openPanel(arrangementOf(session(id)), { kind: 'terminal', id, path: '/work', pterm: id, startedAtMs: id }, { maker: sessionRef(id) })
    const listed = [1, 2, 3]
    const kept = [1, 2, 3].map((id) => ({ owner: `c${String(id)}`, arrangement: beside(id) }))
    const { result, rerender } = start(kept, listed)
    const counted = (): string[] => result.current.terminalsOfSessions.map(({ ref }) => paneId(ref)).sort()
    await waitFor(() => expect(result.current.shown).toBe('session:1'))
    expect(counted()).toEqual(['terminal:1', 'terminal:2', 'terminal:3'])

    act(() => void result.current.closeAt('session:1', 'terminal:1'))
    expect(counted()).toEqual(['terminal:2', 'terminal:3'])

    // With the session's own panel closed first, the terminal's was the last and the arrangement goes with it.
    act(() => result.current.show(sessionRef(2)))
    act(() => void result.current.closeAt('session:2', 'session:2'))
    bridge.answer('ownArrangements:remove', () => undefined)
    act(() => void result.current.closeAt('session:2', 'terminal:2'))
    expect(result.current.held.map(paneId)).not.toContain('terminal:2')
    // Nothing of it is left to come back beside the session after a restart.
    expect(bridge.invoked('ownArrangements:remove')).toEqual([{ host: 'local', owner: 'c2' }])
    expect(counted()).toEqual(['terminal:3'])

    // A session that is gone takes its arrangement out of the window, and what was kept for it counts again.
    act(() => result.current.show(sessionRef(3)))
    act(() => result.current.show(sessionRef(1)))
    listed.splice(listed.indexOf(3), 1)
    rerender({
      exists: (ref) => ref.kind !== 'session' || listed.includes(ref.id),
      ownerOf: ({ id }) => `c${String(id)}`,
      sessionOf: () => null,
      earlier: NONE_BEFORE
    })
    expect(result.current.held.map(paneId)).not.toContain('terminal:3')
    expect(counted()).toEqual(['terminal:3'])
    expect(bridge.invoked('ownArrangements:remove')).toHaveLength(1)
  })

  it('keep what was kept for a session whose arrangement empties before its host has told', async () => {
    const left = openPanel(arrangementOf(session(1)), FILE, { maker: sessionRef(1) })
    const { result } = start([{ owner: 'c1', arrangement: left }], [1], { hasTold: () => false })
    await waitFor(() => expect(result.current.shown).toBe('session:1'))
    act(() => void result.current.closeAt('session:1', paneId(FILE)))
    act(() => void result.current.closeAt('session:1', 'session:1'))
    expect(result.current.shown).toBeNull()
    expect(bridge.invoked('ownArrangements:remove')).toEqual([])
  })

  it('compose two changes in one event, and say whether a panel could be brought forward', async () => {
    const { result } = start([], [1, 2, 3])
    await waitFor(() => expect(result.current.settled).toBe(true))
    act(() => {
      result.current.show(sessionRef(1))
      result.current.showBeside(sessionRef(3), sessionRef(1))
      result.current.show(sessionRef(2))
    })
    expect(result.current.shown).toBe('session:2')
    let found = [false, false]
    act(() => void (found = [result.current.reveal('session:3'), result.current.reveal('session:9')]))
    expect(found).toEqual([true, false])
    expect(result.current.shown).toBe('session:1')
  })

  it('bring over the tabs of an earlier build before the first is shown', async () => {
    bridge.answer('ownArrangements:bringOver', () => true)
    const saved = { root: { panes: [sessionRef(1)], activeId: 'session:1' }, focused: 0 }
    bridge.answer('ownArrangements:read', () => ({ kept: [], tabsBroughtOver: false }))
    const { result } = renderHook(() =>
      useArrangements({
        exists: always,
        ownerOf: () => 'c1',
        sessionOf: () => sessionRef(1),
        earlier: useMemo(() => ({ saved, ownerOf: () => 'c1' }), [])
      })
    )
    await waitFor(() => expect(result.current.shown).toBe('session:1'))
  })
})

describe('keeping the arrangements', () => {
  beforeEach(() => {
    bridge.reset()
    vi.useFakeTimers()
  })
  afterEach(() => void vi.useRealTimers())

  it('writes the last of a run of changes once, and nothing before what was kept is read', async () => {
    const { result } = start([], [1])
    bridge.answer('ownArrangements:write', () => undefined)
    act(() => result.current.show(sessionRef(1)))
    await act(async () => Promise.resolve())
    await act(async () => Promise.resolve())
    act(() => void vi.advanceTimersByTime(SAVE_PANES_MS - 1))
    expect(bridge.invoked('ownArrangements:write')).toEqual([])
    act(() => result.current.open(FILE, { host: 'local' }))
    act(() => void vi.advanceTimersByTime(SAVE_PANES_MS))
    const [only, ...rest] = bridge.invoked('ownArrangements:write')
    expect(rest).toEqual([])
    expect(only).toEqual({ host: 'local', owner: 'c1', layout: toSavedArrangement(result.current.onShow) })
  })
})

describe('an arrangement held and not on show', () => {
  const tab = (name: string): Extract<PanelRef, { kind: 'plugin' }> => ({ kind: 'plugin', plugin: 'sample', tab: name, params: {}, title: null })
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
    const connected: string[] = []
    const ended: PanelRef[] = []
    function Window(): React.JSX.Element {
      const state = useArrangements({ exists: always, ownerOf: ({ id }) => `c${String(id)}`, sessionOf: () => null, earlier: NONE_BEFORE })
      now.state = state
      const front = panelsOf(state.onShow)
      useCarriedSessions(state.live, ended, connected, carried)
      useHeldFrames(state.held)
      const browserShown = front.some((ref) => ref.kind === 'browser')
      useBrowserShowing({ views, setShowing: showing }, useMemo(() => new Set(browserShown ? [1] : []), [browserShown]))
      return (
        <>
          {front.map((ref) =>
            ref.kind !== 'plugin' ? null : (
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

  it('keeps its streams, its plugin’s frame and its web page, and ends them once nothing holds them', () => {
    const { carried, showing, now, frame, parked } = openWindow()
    act(() => {
      now.state.show(sessionRef(1))
      now.state.open(BROWSER, { host: 'local', keep: true })
      now.state.open(tab('board'), { host: 'local', keep: true })
    })
    const board = frame('board')
    expect(board).not.toBeNull()
    expect(showing).toHaveBeenLastCalledWith(1, true)

    // Another session comes on show.
    act(() => {
      now.state.show(sessionRef(2))
      now.state.open(tab('notes'), { host: 'local' })
    })
    expect(idsOf(now.state.onShow)).toEqual(['session:2', paneId(tab('notes'))])
    expect(carried).toHaveBeenLastCalledWith([1, 2], 'local')
    // The same page, parked and not loaded again.
    expect(frame('board')).toBe(board)
    expect(parked()?.contains(board)).toBe(true)
    expect(showing).toHaveBeenLastCalledWith(1, false)

    // And back.
    const notes = frame('notes')
    act(() => now.state.show(sessionRef(1)))
    expect(frame('board')).toBe(board)
    expect(parked()?.contains(board)).toBe(false)
    expect(parked()?.contains(notes)).toBe(true)
    expect(showing).toHaveBeenLastCalledWith(1, true)

    // Gone from every arrangement: the stream and the frame end.
    act(() => now.state.change((all) => closeEverywhere(closeEverywhere(all, 'session:2'), paneId(tab('notes')))))
    expect(carried).toHaveBeenLastCalledWith([1], 'local')
    expect(frame('notes')).toBeNull()
    expect(frame('board')).toBe(board)
  })
})
