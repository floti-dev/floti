import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { EMPTY_LAYOUT, openTab, paneId, toSaved, type PaneLayout, type PaneRef, type TerminalRef } from '@floti/core/types'
import { holdArrangement } from './arrangements'
import { bridge, hostSessionTabs } from './bridge.testkit'
import { disposeShell } from './pterms'
import { disposeTerminal } from './terminals'
import { useArrangements } from './useArrangements'
import { useClosing } from './useClosing'

vi.mock('./bridge', () => import('./bridge.testkit'))
vi.mock('./pterms', () => ({ disposeShell: vi.fn(() => Promise.resolve()), terminalShellKey: (id: number) => `terminal:${String(id)}` }))
vi.mock('./terminals', () => ({ disposeTerminal: vi.fn() }))

const always = (): boolean => true
const NONE: readonly PaneRef[] = []
const layoutOf = (...refs: PaneRef[]): PaneLayout => refs.reduce((layout, ref) => openTab(layout, ref), EMPTY_LAYOUT)
const tabsOf = (layout: PaneLayout): string[] => layout.groups.flatMap((group) => group.tabs.map(paneId))

const session: PaneRef = { kind: 'session', id: 7 }
const terminal: TerminalRef = { kind: 'terminal', id: 3, path: '/work/alpha', pterm: 5 }
const project: PaneRef = { kind: 'project', path: '/work/alpha' }
const browser: PaneRef = { kind: 'browser' }
const draft: PaneRef = { kind: 'agent-draft', id: 1, copyOf: null }

const release = vi.spyOn(hostSessionTabs, 'release')

/** The window with `tab` in the arrangement on show and, where `elsewhere`, in another that is not. */
function openWindow(tab: PaneRef, elsewhere: boolean, foreign = false) {
  const saved = toSaved(EMPTY_LAYOUT)
  const did = { endSession: vi.fn(), closePages: vi.fn(), notNow: vi.fn(), forgetAgentPage: vi.fn() }
  const { result } = renderHook(() => {
    const arrangements = useArrangements({ saved, keep: always, extra: NONE })
    return { arrangements, ...useClosing({ arrangements, family: null, isElsewhere: () => foreign, ...did }) }
  })
  act(() => {
    result.current.arrangements.commit((layout) => openTab(layout, tab))
    if (elsewhere) result.current.arrangements.arrange((all) => holdArrangement(all, 'other', layoutOf(tab)))
  })
  /** Where the tab still is. */
  const left = () => ({
    onShow: tabsOf(result.current.arrangements.onShow).length > 0,
    other: result.current.arrangements.notShown.some((layout) => tabsOf(layout).length > 0)
  })
  return { did, left, close: () => act(() => result.current.closeAny(paneId(tab))), result }
}

beforeEach(() => {
  vi.clearAllMocks()
  bridge.reset()
})

describe('closing a tab', () => {
  const ends = (kind: PaneRef['kind'], did: ReturnType<typeof openWindow>['did']) =>
    ({ project: vi.mocked(disposeShell), browser: did.closePages, 'agent-draft': did.forgetAgentPage })[kind as 'project']

  it.each([project, browser, draft])('ends what a $kind tab held', (tab) => {
    const { did, left, close } = openWindow(tab, false)
    close()
    expect(ends(tab.kind, did)).toHaveBeenCalledTimes(1)
    expect(left()).toEqual({ onShow: false, other: false })
  })

  it.each([project, browser, draft])('leaves what a $kind tab held to the other arrangement that has it', (tab) => {
    const { did, left, close } = openWindow(tab, true)
    close()
    expect(ends(tab.kind, did)).not.toHaveBeenCalled()
    expect(left()).toEqual({ onShow: false, other: true })
  })

  it('asks for a session’s end, and leaves its tab until it has ended', () => {
    const { did, left, close } = openWindow(session, false)
    close()
    expect(did.endSession).toHaveBeenCalledWith('local', 7)
    expect(left().onShow).toBe(true)
  })

  it('sets the restore offer aside', () => {
    const { did, left, close } = openWindow({ kind: 'restore' }, false)
    close()
    expect(did.notNow).toHaveBeenCalledTimes(1)
    expect(left().onShow).toBe(false)
  })

  it('does nothing for a tab that is not on show', () => {
    const { did, left, result } = openWindow(browser, false)
    act(() => result.current.closeAny('session:99'))
    expect(did.closePages).not.toHaveBeenCalled()
    expect(left().onShow).toBe(true)
  })
})

describe('closing a terminal’s tab', () => {
  it('ends this device’s own shell, and its tab goes from every arrangement', () => {
    const { left, close } = openWindow(terminal, true)
    close()
    expect(disposeShell).toHaveBeenCalledWith('terminal:3', 'local', false)
    expect(left()).toEqual({ onShow: false, other: false })
  })

  it('lets go of one another device opened and leaves it running', () => {
    const { left, close } = openWindow(terminal, false, true)
    close()
    expect(disposeShell).toHaveBeenCalledWith('terminal:3', 'local', true)
    expect(left().onShow).toBe(false)
  })

  it('holds on to one left running that another arrangement has', () => {
    const { left, close } = openWindow(terminal, true, true)
    close()
    expect(disposeShell).not.toHaveBeenCalled()
    expect(left()).toEqual({ onShow: false, other: true })
  })
})

describe('Close tab, keep running', () => {
  it.each([
    { elsewhere: false, times: 1 },
    { elsewhere: true, times: 0 }
  ])('lets go of the stream and the terminal only where no other arrangement has it ($elsewhere)', ({ elsewhere, times }) => {
    const { did, left, result } = openWindow(session, elsewhere)
    act(() => result.current.keepRunning(7))
    expect(release).toHaveBeenCalledTimes(times)
    expect(disposeTerminal).toHaveBeenCalledTimes(times)
    expect(did.endSession).not.toHaveBeenCalled()
    expect(left()).toEqual({ onShow: false, other: elsewhere })
  })
})
