import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { bridge, remoteBridge, tellGrid } from './bridge.testkit'
import { FakeResizeObserver, layout, Terminal } from './terminal.testkit'
import { findInFocusedTerminal } from '../terminal'
import { PlainTerminalPane } from './PlainTerminalPane'
import { disposeShell, getShell, terminalShellKey } from './pterms'

vi.mock('@xterm/xterm', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-fit', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-unicode11', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-webgl', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-serialize', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-web-links', () => import('./terminal.testkit'))
vi.mock('./bridge', () => import('./bridge.testkit'))

/**
 * A terminal panel's pane: a shell of its own in the panel's folder, taking the
 * caret when it is the panel in front and not before.
 */

const ALPHA = 'C:\\work\\alpha'

let nextId = 40

beforeEach(() => {
  layout.install()
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  bridge.answer('pterm:open', () => ({ id: nextId++, shell: 'C:\\Shells\\pwsh.exe', requested: null, problem: null }))
  bridge.answer('pterm:close', () => undefined)
})

afterEach(async () => {
  await disposeShell(terminalShellKey(1))
  await disposeShell(terminalShellKey(2))
  document.body.replaceChildren()
  bridge.reset()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('PlainTerminalPane', () => {
  it('joins the terminal it names, and tells which it shows', async () => {
    bridge.answer('pterm:open', ({ join }) => ({ id: join?.id ?? 0, shell: 'bash', requested: null, problem: null }))
    const opened = vi.fn()
    render(<PlainTerminalPane id={1} path={ALPHA} pterm={7} startedAtMs={5} onOpened={opened} active windowsBuild={null} />)
    await waitFor(() => expect(opened).toHaveBeenCalledWith(1, 7))
    expect(bridge.invoked('pterm:open')).toEqual([expect.objectContaining({ join: { id: 7, startedAtMs: 5 }, separate: true })])
  })

  it('waits for its host under the banner a session has, with input off, and shows its terminal once the host comes', async () => {
    let come: () => void = () => undefined
    remoteBridge('h-build').answer(
      'pterm:open',
      ({ join }) =>
        new Promise((resolve) => (come = () => resolve({ id: join?.id ?? 0, shell: 'bash', requested: null, problem: null })))
    )
    remoteBridge('h-build').answer('pterm:close', () => undefined)
    const hostLost = { hostName: 'Build box', lastLine: null, tryLine: 'ssh build floti connect', onReconnect: vi.fn() }
    const pane = (away: boolean) => (
      <PlainTerminalPane id={1} path="/a" pterm={7} startedAtMs={5} active windowsBuild={null} host="h-build" hostName="Build box" hostLost={away ? hostLost : undefined} />
    )
    const { container, rerender } = render(pane(true))
    expect(screen.getByRole('status').textContent).toContain('Lost the connection to Build box.')
    expect(container.querySelector('[data-terminal-waiting]')).toBe(screen.getByRole('group', { name: 'Terminal, waiting for its host' }))

    await act(async () => come())
    const term = () => getShell(terminalShellKey(1), 'h-build')!.term as unknown as Terminal
    await waitFor(() => expect(term().options.disableStdin).toBe(true))
    rerender(pane(false))
    expect(screen.queryByRole('status')).toBeNull()
    expect(term().options.disableStdin).toBe(false)
    await disposeShell(terminalShellKey(1), 'h-build', true)
  })

  it('says when another device has its size, and takes it back on Fit here', async () => {
    const user = userEvent.setup()
    const pane = document.body.appendChild(document.createElement('div'))
    layout.set(pane, { width: 700, height: 350 })
    const { container } = render(<PlainTerminalPane id={1} path={ALPHA} active windowsBuild={null} />, { container: pane })
    await waitFor(() => expect(getShell(terminalShellKey(1))).toBeDefined())
    const id = nextId - 1
    const told = (cols: number, rows: number) =>
      act(() => tellGrid('pterm:data', id, { cols, rows, follow: { answers: true, fresh: false } }))
    told(100, 20)
    expect(container.querySelector('[data-terminal-elsewhere]')).toBeNull()
    told(45, 20)
    expect((await screen.findByRole('status')).textContent).toContain('Sized for another device')
    await user.click(screen.getByRole('button', { name: 'Fit here' }))
    expect(bridge.sent('pterm:takeSize')).toEqual([{ id, cols: 100, rows: 20 }])
    expect(container.querySelector('[data-terminal-elsewhere]')).toBeNull()
  })

  it('opens the find bar on its terminal, and gives the keyboard back when it closes', async () => {
    const user = userEvent.setup()
    render(<PlainTerminalPane id={1} path={ALPHA} active windowsBuild={null} />)
    await waitFor(() => expect(getShell(terminalShellKey(1))).toBeDefined())
    const term = getShell(terminalShellKey(1))!.term as unknown as Terminal
    await waitFor(() => expect(document.activeElement).toBe(term.textarea))

    act(() => expect(findInFocusedTerminal()).toBe(true))
    expect(document.activeElement).toBe(screen.getByPlaceholderText('Find'))
    // The keyboard is in the bar now: the key is the window's again.
    expect(findInFocusedTerminal()).toBe(false)
    await user.keyboard('{Escape}')
    expect(screen.queryByPlaceholderText('Find')).toBeNull()
    expect(document.activeElement).toBe(term.textarea)

    term.screen('alternate')
    expect(findInFocusedTerminal()).toBe(false)
  })

  it('opens a separate shell in its folder and takes the caret when it is in front', async () => {
    const focus = vi.spyOn(Terminal.prototype, 'focus')
    render(<PlainTerminalPane id={1} path={ALPHA} active windowsBuild={null} />)
    await waitFor(() => expect(focus).toHaveBeenCalled())

    expect(bridge.invoked('pterm:open')).toEqual([expect.objectContaining({ path: ALPHA, separate: true })])
    expect(getShell(terminalShellKey(1))?.element.isConnected).toBe(true)
  })

  it('has the caret when it is drawn again, and never takes it from the panel that is in front by the time it opens', async () => {
    const pane = (id: number, active: boolean) => <PlainTerminalPane key={id} id={id} path={ALPHA} active={active} windowsBuild={null} />
    const caret = (id: number) => (getShell(terminalShellKey(id))?.term as unknown as Terminal | undefined)?.textarea
    const { rerender } = render(pane(1, true))
    await waitFor(() => expect(document.activeElement).toBe(caret(1)))
    rerender(<p />)
    rerender(pane(1, true))
    await waitFor(() => expect(document.activeElement).toBe(caret(1)))

    let open: () => void = () => undefined
    bridge.answer('pterm:open', () => new Promise((resolve) => (open = () => resolve({ id: nextId++, shell: 'bash', requested: null, problem: null }))))
    rerender([pane(1, false), pane(2, true)])
    rerender([pane(1, true), pane(2, false)])
    await waitFor(() => expect(document.activeElement).toBe(caret(1)))
    await act(async () => open())
    await waitFor(() => expect(caret(2)).toBeDefined())
    expect(document.activeElement).toBe(caret(1))
  })

  it('refits and takes the caret when brought to the front from behind another panel', async () => {
    const focus = vi.spyOn(Terminal.prototype, 'focus')
    const { rerender } = render(<PlainTerminalPane id={2} path={ALPHA} active={false} windowsBuild={null} />)
    await waitFor(() => expect(getShell(terminalShellKey(2))).toBeDefined())
    focus.mockClear()
    const refit = vi.spyOn(getShell(terminalShellKey(2))!, 'refit')

    rerender(<PlainTerminalPane id={2} path={ALPHA} active windowsBuild={null} />)

    expect(refit).toHaveBeenCalled()
    expect(focus).toHaveBeenCalled()
  })

  it('says its shell was lost with the host, keeps its screen dimmed with input off, and starts a new shell in its folder on request', async () => {
    const user = userEvent.setup()
    const { container } = render(<PlainTerminalPane id={1} path={ALPHA} active windowsBuild={null} />)
    await waitFor(() => expect(getShell(terminalShellKey(1))).toBeDefined())
    const lostId = nextId - 1
    const term = getShell(terminalShellKey(1))!.term as unknown as Terminal

    act(() => bridge.emit('pterm:exit', { id: lostId, exitCode: null, lost: true }))

    const bar = await screen.findByRole('status')
    expect(bar.textContent).toContain('Shell lost: this PC’s host stopped')
    expect(term.options.disableStdin).toBe(true)
    expect(container.querySelector('[data-terminal-lost]')).not.toBeNull()

    await user.click(within(bar).getByRole('button', { name: 'New shell' }))

    await waitFor(() => expect(bridge.invoked('pterm:open')).toHaveLength(2))
    expect(bridge.invoked('pterm:open')[1]).toEqual(expect.objectContaining({ path: ALPHA, separate: true }))
    await waitFor(() => expect(screen.queryByRole('status')).toBeNull())
    expect(container.querySelector('[data-terminal-lost]')).toBeNull()
  })
})
