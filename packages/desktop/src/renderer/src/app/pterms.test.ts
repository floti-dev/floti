import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { bridge, tellGrid } from './bridge.testkit'
import { FakeResizeObserver, layout, type Terminal } from './terminal.testkit'
import { followTerminals } from '../terminal'
import { disposeShell, getShell, holdsShell, mountShell, onShellExit, openedByWindow, reopenShell, terminalShellKey } from './pterms'

vi.mock('@xterm/xterm', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-fit', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-unicode11', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-webgl', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-serialize', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-web-links', () => import('./terminal.testkit'))
vi.mock('./bridge', () => import('./bridge.testkit'))

/**
 * The registry of plain terminals' shells: one per folder or panel, outliving every box that
 * shows it, and one shell per box.
 */

const ALPHA = 'C:\\work\\alpha'
const BETA = 'C:\\work\\beta'
const IDS: Record<string, number> = { [ALPHA]: 11, [BETA]: 12 }
const OPTS = { windowsBuild: null, cols: 100, rows: 20 }

function box(): HTMLDivElement {
  const element = document.createElement('div')
  document.body.appendChild(element)
  layout.set(element, { width: 700, height: 350 })
  return element
}

const termOf = (path: string): Terminal => {
  const term = getShell(path)?.term as unknown as Terminal | undefined
  if (term === undefined) throw new Error(`no shell for ${path}`)
  return term
}

beforeEach(() => {
  layout.install()
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  bridge.answer('pterm:open', ({ path }) => ({
    id: IDS[path] ?? 99,
    shell: 'C:\\Shells\\pwsh.exe',
    requested: null,
    problem: null
  }))
  bridge.answer('pterm:close', () => undefined)
})

afterEach(async () => {
  await disposeShell(ALPHA)
  await disposeShell(BETA)
  document.body.replaceChildren()
  bridge.reset()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('a folder’s shells', () => {
  it('hold one terminal per box: another project replaces it, and the first stays alive, detached', async () => {
    const pane = box()
    await mountShell(ALPHA, pane, OPTS)
    await mountShell(BETA, pane, OPTS)

    expect([...pane.children]).toEqual([getShell(BETA)?.element])
    expect(getShell(ALPHA)?.element.isConnected).toBe(false)
    expect(termOf(ALPHA).disposed).toBe(false)
    expect(bridge.invoked('pterm:close')).toEqual([])

    // Its process is still running and its output still lands.
    bridge.emit('pterm:data', { id: IDS[ALPHA] ?? 0, data: 'built in 2.1s' })
    expect(termOf(ALPHA).written).toContain('built in 2.1s')

    // Shown again, the same shell comes back rather than a second one.
    await mountShell(ALPHA, pane, OPTS)
    expect([...pane.children]).toEqual([getShell(ALPHA)?.element])
    expect(bridge.invoked('pterm:open').map((request) => request.path)).toEqual([ALPHA, BETA])
  })

  it('put their program’s own copy (OSC 52) on this PC’s clipboard', async () => {
    vi.spyOn(document, 'hasFocus').mockReturnValue(true)
    bridge.answer('clipboard:write', () => ({ outcome: 'copied' }))
    await mountShell(ALPHA, box(), OPTS)
    expect(termOf(ALPHA).osc(52, `c;${btoa('git log output')}`)).toBe(true)
    expect(bridge.invoked('clipboard:write')).toEqual(['git log output'])
  })

  it('end only when their project closes, and then for good', async () => {
    await mountShell(ALPHA, box(), OPTS)
    const term = termOf(ALPHA)

    await disposeShell(ALPHA)

    expect(term.disposed).toBe(true)
    expect(getShell(ALPHA)).toBeUndefined()
    expect(bridge.invoked('pterm:close')).toEqual([{ id: IDS[ALPHA] }])
  })
})

describe('terminal panels', () => {
  it('take the size their host says in its place among the output, from before they were drawn', async () => {
    const drawn: string[] = []
    const { Terminal: Fake } = await import('./terminal.testkit')
    const write = Fake.prototype.write
    vi.spyOn(Fake.prototype, 'write').mockImplementation(function (this: Terminal, data: string, read?: () => void) {
      if (data !== '') drawn.push(`${data} at ${String(this.cols)}x${String(this.rows)}`)
      write.call(this, data, read)
    })
    const told = (cols: number, rows: number) =>
      tellGrid('pterm:data', 31, { cols, rows, follow: { answers: true, fresh: false } })
    bridge.answer('pterm:open', () => {
      told(45, 50)
      bridge.emit('pterm:data', { id: 31, data: 'phone' })
      return { id: 31, shell: 'bash', requested: null, problem: null }
    })
    await mountShell(ALPHA, box(), { ...OPTS, key: terminalShellKey(3), join: { id: 31, startedAtMs: 1 } })
    told(100, 20)
    bridge.emit('pterm:data', { id: 31, data: 'here' })
    expect(drawn).toEqual(['phone at 45x50', 'here at 100x20'])

    await disposeShell(terminalShellKey(3), undefined, true)
    expect(bridge.invoked('pterm:close')).toEqual([{ id: 31, keep: true }])
  })

  it('start one shell however often their panel is drawn, and leave none running for a panel that is gone', async () => {
    const key = terminalShellKey(4)
    const pane = box()
    const drawn = await Promise.all([mountShell(ALPHA, pane, { ...OPTS, key }), mountShell(ALPHA, pane, { ...OPTS, key })])
    expect(bridge.invoked('pterm:open')).toHaveLength(1)
    expect(drawn[0]?.host).toBe(drawn[1]?.host)
    await disposeShell(key)

    // Closed before its shell had opened: a new one is ended, one joined runs on.
    for (const join of [undefined, 11]) {
      const closed = box()
      const opening = mountShell(ALPHA, closed, { ...OPTS, key, ...(join === undefined ? {} : { join: { id: join, startedAtMs: 1 } }) })
      closed.remove()
      expect(await opening).toBeNull()
    }
    expect(bridge.invoked('pterm:close')).toEqual([{ id: 11 }, { id: 11 }, { id: 11, keep: true }])
  })

  it('send nothing for a lost shell, whose number may be another’s by then, and leave that one alone when they close', async () => {
    const lost = terminalShellKey(5)
    const pane = box()
    bridge.answer('pterm:open', () => ({ id: 31, shell: 'bash', requested: null, problem: null }))
    await mountShell(ALPHA, pane, { ...OPTS, key: lost, join: { id: 31, startedAtMs: 1 } })
    expect(openedByWindow(lost)).toBe(false)
    bridge.emit('pterm:exit', { id: 31, exitCode: null, lost: true })

    await mountShell(BETA, box(), { ...OPTS, key: terminalShellKey(6) })
    expect(openedByWindow(terminalShellKey(6))).toBe(true)
    bridge.clearRecords()
    layout.set(pane, { width: 1400, height: 350 })
    FakeResizeObserver.notifyAll()
    ;(getShell(lost)!.term as unknown as Terminal).type('ls')
    await disposeShell(lost)
    expect(bridge.sent('pterm:resize')).toEqual([])
    expect(bridge.sent('pterm:input')).toEqual([])
    expect(bridge.invoked('pterm:close')).toEqual([])

    bridge.emit('pterm:data', { id: 31, data: 'still here' })
    expect((getShell(terminalShellKey(6))!.term as unknown as Terminal).written).toContain('still here')
    await disposeShell(terminalShellKey(6))
  })

  it('say that their shell exited, and not that it was lost', async () => {
    const heard: string[][] = []
    const stop = onShellExit((key, host) => heard.push([key, host]))
    await mountShell(ALPHA, box(), { ...OPTS, key: terminalShellKey(8) })
    await mountShell(BETA, box(), { ...OPTS, key: terminalShellKey(9) })
    bridge.emit('pterm:exit', { id: 11, exitCode: null, lost: true })
    bridge.emit('pterm:exit', { id: 12, exitCode: 1 })
    bridge.emit('pterm:exit', { id: 12, exitCode: 1 })
    expect(heard).toEqual([['terminal:9', 'local']])
    stop()
    await disposeShell(terminalShellKey(8))
    await disposeShell(terminalShellKey(9))
  })

  it('hold their place from the press of New shell until it is open, and after one that failed', async () => {
    const key = terminalShellKey(7)
    const pane = box()
    await mountShell(ALPHA, pane, { ...OPTS, key })
    bridge.emit('pterm:exit', { id: 11, exitCode: null, lost: true })
    let answer: (id: number) => void = () => undefined
    bridge.answer(
      'pterm:open',
      () => new Promise((resolve) => (answer = (id) => resolve({ id, shell: 'bash', requested: null, problem: null })))
    )
    const reopened = reopenShell(ALPHA, pane, { ...OPTS, key })
    expect([getShell(key), holdsShell(key)]).toEqual([undefined, true])
    await vi.waitFor(() => expect(bridge.invoked('pterm:open')).toHaveLength(2))
    expect(holdsShell(key)).toBe(true)
    answer(12)
    expect((await reopened)?.id).toBe(12)
    expect(bridge.invoked('pterm:close')).toEqual([])

    bridge.answer('pterm:open', () => Promise.reject(new Error('No shell would start.')))
    await expect(reopenShell(ALPHA, pane, { ...OPTS, key })).rejects.toThrow('No shell')
    expect(holdsShell(key)).toBe(true)
    await disposeShell(key)
    expect(holdsShell(key)).toBe(false)
  })

  it('get a shell each, separate from the project’s, and end with their panel alone', async () => {
    let next = 20
    bridge.answer('pterm:open', () => ({ id: next++, shell: 'C:\\Shells\\pwsh.exe', requested: null, problem: null }))
    await mountShell(ALPHA, box(), OPTS)
    await mountShell(ALPHA, box(), { ...OPTS, key: terminalShellKey(1) })
    await mountShell(ALPHA, box(), { ...OPTS, key: terminalShellKey(2) })

    expect(bridge.invoked('pterm:open')).toEqual([
      { path: ALPHA, cols: 100, rows: 20 },
      { path: ALPHA, cols: 100, rows: 20, separate: true },
      { path: ALPHA, cols: 100, rows: 20, separate: true }
    ])
    expect(new Set([getShell(ALPHA), getShell(terminalShellKey(1)), getShell(terminalShellKey(2))]).size).toBe(3)

    await disposeShell(terminalShellKey(1))
    expect(bridge.invoked('pterm:close')).toEqual([{ id: 21 }])
    expect(getShell(ALPHA)).toBeDefined()
    expect(getShell(terminalShellKey(2))).toBeDefined()
    await disposeShell(terminalShellKey(2))
  })
})

describe('a terminal let go of while its panel stood in a window that has closed', () => {
  it('lives in the window it is shown in next', async () => {
    const frame = document.body.appendChild(document.createElement('iframe'))
    const away = frame.contentWindow as Window & typeof globalThis
    const heard: Element[] = []
    Object.assign(away, { ResizeObserver: class extends FakeResizeObserver {} })
    vi.stubGlobal('ResizeObserver', class extends FakeResizeObserver {
      override observe(target: Element): void {
        heard.push(target)
        super.observe(target)
      }
    })
    const first = box()
    const { host } = (await mountShell(ALPHA, first, OPTS))!
    away.document.body.appendChild(first)
    followTerminals()
    const open = vi.spyOn(host.term, 'open').mockImplementation(() => undefined)
    heard.length = 0

    host.element.remove()
    frame.remove()
    followTerminals()
    expect(open).not.toHaveBeenCalled()

    await mountShell(ALPHA, box(), OPTS)
    expect(open).toHaveBeenCalledTimes(1)
    expect(heard).toEqual([host.element])
  })
})
