import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import type { SessionRecord, SessionResources } from '@floti/core/types'
import { bridge, remoteHosts } from './bridge.testkit'
import { SessionDetailsDialog, type SessionDetailsDialogProps } from './SessionDetailsDialog'

vi.mock('./bridge', () => import('./bridge.testkit'))

const record = (status: 'running' | 'exited'): SessionRecord =>
  ({ id: 4, name: 'alpha', label: null, cwd: '/work/alpha', projectPath: null, profileId: null, argv: ['claude'], status, startedAt: '2026-01-01T00:00:00Z', endedAt: null, exitCode: null }) as unknown as SessionRecord
const holding = new Map([[4, { id: 4, ports: [{ port: 5173, pid: 9, process: 'node', addresses: ['127.0.0.1'] }], processes: [], rootSeen: true } as unknown as SessionResources]])

function show(more: Partial<SessionDetailsDialogProps> = {}) {
  const watch = vi.fn()
  const ports = { forwards: [], portProblems: new Map(), openRemotePort: vi.fn() }
  const props: SessionDetailsDialogProps = { host: 'local', record: record('running'), live: null, state: 'idle', here: { resources: holding, watch }, there: undefined, ports, onDismiss: vi.fn(), ...more }
  return { watch, ports, ...render(<SessionDetailsDialog {...props} />) }
}

afterEach(() => {
  bridge.reset()
  vi.restoreAllMocks()
})

it('has the processes and ports read only while it is open, and never for one that has ended', () => {
  const { watch, unmount } = show()
  screen.getByText(/5173/)
  expect(watch.mock.calls).toEqual([[true]])
  unmount()
  expect(watch.mock.calls).toEqual([[true], [false]])
  expect(show({ record: record('exited') }).watch).not.toHaveBeenCalled()
})

it('reads a session on another computer there, and opens its port through this one', () => {
  const there = vi.spyOn(remoteHosts, 'watch').mockImplementation(() => undefined)
  const { watch, ports } = show({ host: 'box', here: { resources: new Map(), watch: vi.fn() }, there: { resources: holding } })
  expect(there.mock.calls).toEqual([[true]])
  expect(watch).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: /5173/ }))
  expect(ports.openRemotePort).toHaveBeenCalledExactlyOnceWith('box', 4, 'box:4', 5173)
})
