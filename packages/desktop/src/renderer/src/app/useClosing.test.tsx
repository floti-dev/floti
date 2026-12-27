import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { arrangementOf, EMPTY_ARRANGEMENT, openPanel, panelsOf, type PanelRef, type TerminalRef } from '@floti/core/types'
import { arrangementOnShow, closeEverywhere, type Arrangements, type PageRef } from './arrangements'
import { bridge } from './bridge.testkit'
import { disposeShell, holdsShell } from './pterms'
import { useClosing } from './useClosing'

vi.mock('./bridge', () => import('./bridge.testkit'))
vi.mock('./pterms', () => ({
  disposeShell: vi.fn(() => Promise.resolve()),
  holdsShell: vi.fn(() => true),
  shellRuns: () => true,
  terminalShellKey: (id: number) => `terminal:${String(id)}`
}))

const session: PanelRef = { kind: 'session', id: 7 }
const terminal: TerminalRef = { kind: 'terminal', id: 3, path: '/work/alpha', pterm: 5 }
const browser: PanelRef = { kind: 'browser', page: 3 }

/** The window with these panels on show, `elsewhere` in another arrangement, and `page` over it. */
function openWindow(panels: PanelRef[], { elsewhere = [], page = null, ended = false }: { elsewhere?: PanelRef[]; page?: PageRef | null; ended?: boolean } = {}) {
  let onShow = panels.reduce((now, ref) => openPanel(now, ref, { maker: null, keep: true }), EMPTY_ARRANGEMENT)
  let window: Arrangements = {
    all: new Map(elsewhere.map((ref) => ['other', { session: null, host: 'local', arrangement: arrangementOf(ref) }])),
    shown: null,
    page,
    recent: ['other']
  }
  const did = { forget: vi.fn(), closePage: vi.fn(), notNow: vi.fn(), forgetAgentPage: vi.fn() }
  const { result } = renderHook(() =>
    useClosing({
      arrangements: {
        onShow,
        notShown: elsewhere,
        page,
        commit: (op) => void (onShow = op(onShow)),
        change: (op) => void (window = op(window))
      },
      hasEnded: () => ended,
      ...did
    })
  )
  return { did, result, onShow: () => panelsOf(onShow), window: () => window }
}

beforeEach(() => vi.clearAllMocks())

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

  it('ends the shell of a project’s page that closes, unless a panel shows the project too', () => {
    const project = { kind: 'project', path: '/work/alpha' } as const
    const both = openWindow([session, project], { page: project })
    act(() => both.result.current.leavePage())
    expect(disposeShell).not.toHaveBeenCalled()
    const alone = openWindow([session], { page: project })
    act(() => alone.result.current.leavePage())
    expect(disposeShell).toHaveBeenCalledExactlyOnceWith('/work/alpha', 'local')
  })

  it.each([session, browser, terminal])('leaves what a $kind panel had to another arrangement that holds it', (ref) => {
    const { did, result, onShow } = openWindow([ref], { elsewhere: [ref], ended: true })
    act(() => result.current.close(ref.kind === 'browser' ? 'browser:3' : `${ref.kind}:${String((ref as TerminalRef).id)}`))
    expect(onShow()).toEqual([])
    for (const each of [did.forget, did.closePage, disposeShell]) expect(each).not.toHaveBeenCalled()
  })

  it('does nothing for a panel that is not on show', () => {
    const { did, result, onShow } = openWindow([browser])
    act(() => result.current.close('session:99'))
    expect(onShow()).toEqual([browser])
    expect(did.closePage).not.toHaveBeenCalled()
  })
})

it('ends a terminal that was not drawn here on its host', () => {
  vi.mocked(holdsShell).mockReturnValueOnce(false)
  bridge.reset()
  bridge.answer('pterm:close', () => undefined)
  const { result } = openWindow([])
  act(() => result.current.endTerminal(terminal))
  expect(bridge.invoked('pterm:close')).toEqual([{ id: 5 }])
  expect(disposeShell).not.toHaveBeenCalled()
})

it('ending a terminal ends its shell and closes it in every arrangement', () => {
  const { result, window } = openWindow([], { elsewhere: [terminal] })
  act(() => result.current.endTerminal(terminal))
  expect(disposeShell).toHaveBeenCalledExactlyOnceWith('terminal:3', 'local')
  expect(window()).toEqual(closeEverywhere(window(), 'terminal:3'))
  expect(panelsOf(arrangementOnShow({ ...window(), shown: 'other' }))).toEqual([])
})

describe('closing the page over the panels', () => {
  it.each<[PageRef, () => unknown]>([
    [{ kind: 'project', path: '/work/alpha' }, () => vi.mocked(disposeShell).mock.calls],
    [{ kind: 'settings' }, () => [[]]]
  ])('ends what a $kind page held', (page, ended) => {
    const { result, window } = openWindow([], { page })
    act(() => result.current.leavePage())
    expect(window().page).toBeNull()
    expect(ended()).toHaveLength(1)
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
