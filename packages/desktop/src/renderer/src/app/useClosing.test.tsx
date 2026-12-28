import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { arrangementOf, closePanel, EMPTY_ARRANGEMENT, openPanel, paneId, panelsOf, type PanelRef, type TerminalRef } from '@floti/core/types'
import { arrangementOnShow, type Arrangements, type OutPanel, type PageRef } from './arrangements'
import { bridge } from './bridge.testkit'
import { disposeShell, type ShellExitListener } from './pterms'
import { useClosing } from './useClosing'

vi.mock('./bridge', () => import('./bridge.testkit'))
/** What the hook does as a shell exits. */
let exited: ShellExitListener = () => undefined
vi.mock('./pterms', () => ({
  disposeShell: vi.fn(() => Promise.resolve()),
  onShellExit: (listener: ShellExitListener) => {
    exited = listener
    return () => undefined
  },
  shellRuns: () => true,
  terminalShellKey: (id: number) => `terminal:${String(id)}`
}))

const session: PanelRef = { kind: 'session', id: 7 }
const terminal: TerminalRef = { kind: 'terminal', id: 3, path: '/work/alpha', pterm: 5 }
const browser: PanelRef = { kind: 'browser', page: 3 }

/** The window with these panels on show, `elsewhere` in another arrangement, and `page` over it. */
function openWindow(panels: PanelRef[], { elsewhere = [], out = [], page = null, ended = false, group = false }: { elsewhere?: PanelRef[]; out?: OutPanel[]; page?: PageRef | null; ended?: boolean; group?: boolean } = {}) {
  let onShow = panels.reduce((now, ref) => openPanel(now, ref, { maker: null, keep: true }), EMPTY_ARRANGEMENT)
  let window: Arrangements = {
    all: new Map(elsewhere.map((ref) => ['other', { session: null, host: 'local', arrangement: arrangementOf(ref) }])),
    shown: 'here',
    page,
    recent: ['other']
  }
  const closedAt: string[] = []
  const tookOut: string[] = []
  const did = { forget: vi.fn(), closePage: vi.fn(), notNow: vi.fn(), forgetAgentPage: vi.fn(), onProblem: vi.fn() }
  const { result } = renderHook(() =>
    useClosing({
      arrangements: {
        onShow,
        shown: 'here',
        out,
        at: (key) => out.filter((panel) => panel.key === key).reduce((now, { ref }) => openPanel(now, ref), EMPTY_ARRANGEMENT),
        page,
        held: [...panels, ...elsewhere],
        closeAt: (key, id) => {
          closedAt.push(key)
          if (key === 'here') onShow = closePanel(onShow, id)
          return !elsewhere.some((ref) => paneId(ref) === id && key === 'here')
        },
        change: (op) => void (window = op(window))
      },
      takeOut: (key, ref) => {
        if (group) tookOut.push(`${key} ${paneId(ref)}`)
        return group
      },
      hasEnded: () => ended,
      ...did
    })
  )
  return { did, closedAt, tookOut, result, onShow: () => panelsOf(onShow), window: () => window }
}

beforeEach(() => {
  vi.clearAllMocks()
  bridge.reset()
})

describe('closing a panel', () => {
  it('ends no session and no terminal: both run on', () => {
    const { did, result, onShow } = openWindow([session, terminal])
    act(() => result.current.close('session:7'))
    act(() => result.current.close('terminal:3'))
    expect(onShow()).toEqual([])
    expect(did.forget).not.toHaveBeenCalled()
    // The shell is let go of, and left running.
    expect(disposeShell).toHaveBeenCalledExactlyOnceWith('terminal:3', 'local', true)
  })

  it('forgets a session that has ended, and closes the web pages', () => {
    const { did, result } = openWindow([session, browser], { ended: true })
    act(() => result.current.close('session:7'))
    act(() => result.current.close('browser:3'))
    expect(did.forget).toHaveBeenCalledExactlyOnceWith(session)
    expect(did.closePage.mock.calls).toEqual([[3]])
  })

  it.each([session, browser, terminal])('leaves what a $kind panel had to another arrangement that holds it', (ref) => {
    const { did, result, onShow } = openWindow([ref], { elsewhere: [ref], ended: true })
    act(() => result.current.close(ref.kind === 'browser' ? 'browser:3' : `${ref.kind}:${String((ref as TerminalRef).id)}`))
    expect(onShow()).toEqual([])
    for (const each of [did.forget, did.closePage, disposeShell]) expect(each).not.toHaveBeenCalled()
  })

  it('closes one in a window of its own where that has its place, though something else is on show', () => {
    const { did, closedAt, result } = openWindow([session], { out: [{ id: 'browser:3', ref: browser, window: null, key: 'other' }] })
    act(() => result.current.close('browser:3'))
    expect(closedAt).toEqual(['other'])
    expect(did.closePage.mock.calls).toEqual([[3]])
  })

  it('does nothing for a panel that is not on show', () => {
    const { did, result, onShow } = openWindow([browser])
    act(() => result.current.close('session:99'))
    expect(onShow()).toEqual([browser])
    expect(did.closePage).not.toHaveBeenCalled()
  })
})

describe('ending a terminal', () => {
  it.each([
    [terminal, null],
    [{ ...terminal, startedAtMs: 40 }, 40]
  ])('ends it on its host by its number and start, lets go of its shell and closes it in every arrangement', async (ref, startedAtMs) => {
    bridge.answer('pterm:close', () => undefined)
    const { result, window } = openWindow([], { elsewhere: [ref] })
    await act(async () => result.current.endTerminal(ref))
    expect(bridge.invoked('pterm:close')).toEqual([{ id: 5, startedAtMs }])
    expect(disposeShell).toHaveBeenCalledExactlyOnceWith('terminal:3', 'local')
    expect(panelsOf(arrangementOnShow({ ...window(), shown: 'other' }))).toEqual([])
  })

  it('says why its host would not, and leaves its panel and its shell', async () => {
    bridge.answer('pterm:close', () => Promise.reject(new Error('It would not end.')))
    const { did, result, window } = openWindow([], { elsewhere: [terminal] })
    await act(async () => result.current.endTerminal(terminal))
    expect(did.onProblem).toHaveBeenLastCalledWith('It would not end.')
    expect(disposeShell).not.toHaveBeenCalled()
    expect(panelsOf(arrangementOnShow({ ...window(), shown: 'other' }))).toEqual([terminal])
  })
})

describe('a terminal whose shell exits', () => {
  it('goes with its panel in every arrangement, and any other stays', () => {
    const { window } = openWindow([], { elsewhere: [terminal] })
    const left = (): PanelRef[] => panelsOf(arrangementOnShow({ ...window(), shown: 'other' }))
    act(() => exited('terminal:4', 'local'))
    act(() => exited('terminal:3', 'another'))
    expect(left()).toEqual([terminal])
    expect(disposeShell).not.toHaveBeenCalled()
    act(() => exited('terminal:3', 'local'))
    expect(left()).toEqual([])
    expect(disposeShell).toHaveBeenCalledExactlyOnceWith('terminal:3', 'local')
  })
})

describe('closing the page over the panels', () => {
  it('ends nothing with a project’s page', () => {
    const { did, result, window } = openWindow([], { page: { kind: 'project', path: '/work/alpha' } })
    act(() => result.current.leavePage())
    expect(window().page).toBeNull()
    for (const each of [did.forgetAgentPage, did.notNow, disposeShell]) expect(each).not.toHaveBeenCalled()
  })

  it('forgets an agent’s draft, and sets the restore offer aside', () => {
    const draft = openWindow([], { page: { kind: 'agent-draft', id: 1, copyOf: null } })
    act(() => draft.result.current.leavePage())
    expect(draft.did.forgetAgentPage).toHaveBeenCalledOnce()
    const restore = openWindow([], { page: { kind: 'restore' } })
    act(() => restore.result.current.leavePage())
    expect(restore.did.notNow).toHaveBeenCalledOnce()
  })
})
