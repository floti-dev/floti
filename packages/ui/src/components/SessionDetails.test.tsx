import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import type { LiveSession, SessionRecord, SessionResources } from '@floti/core'
import { SessionDetails, type SessionDetailsProps } from './SessionDetails'

const LIVE: LiveSession = {
  hostSessionId: null,
  registered: true,
  pid: 5100,
  cwd: 'C:\\work\\api',
  name: 'api',
  activity: 'idle',
  waitingFor: null,
  message: null,
  statusSinceMs: null,
  version: '2.1.999',
  entrypoint: 'cli',
  startedAtMs: Date.now() - 60_000,
  claudeSessionId: null,
  backend: 'claude-code',
  background: null,
  key: '5100',
  sharedProcess: false,
  detailsPending: false
}

const RECORD: SessionRecord = {
  id: 1,
  name: 'shop',
  label: null,
  cwd: 'C:\\work\\shop',
  branch: 'main',
  projectPath: 'C:\\work\\shop',
  profileId: 4,
  argv: ['claude', '-n', 'shop'],
  claudeSessionId: null,
  status: 'running',
  startedAt: new Date().toISOString(),
  endedAt: null,
  durationMs: null,
  exitCode: null,
  agent: 'reviewer',
  launchedAs: {
    agentFile: 'C:\\agents\\reviewer.md',
    model: 'opus',
    effort: null,
    tools: ['floti-browser'],
    allowedTools: [],
    disallowedTools: ['Bash(rm:*)'],
    worktree: false
  }
}

const RESOURCES: SessionResources = {
  id: 1,
  rootPid: 300,
  processes: [
    { pid: 300, parentPid: 4, name: 'claude.exe', commandLine: 'claude', depth: 0, ports: [] },
    { pid: 301, parentPid: 300, name: 'node.exe', commandLine: null, depth: 1, ports: [5173] }
  ],
  rootSeen: true,
  ports: [{ port: 5173, pid: 301, process: 'node.exe', addresses: ['0.0.0.0'] }],
  opaque: 0,
  atMs: 1_000
}

function show(more: Partial<SessionDetailsProps> = {}) {
  const props: SessionDetailsProps = { record: RECORD, live: null, state: 'idle', resources: RESOURCES, onDismiss: vi.fn(), ...more }
  return { ...props, ...render(<SessionDetails {...props} />) }
}

const group = (name: string): HTMLElement => screen.getByRole('region', { name })

it('has a session’s launch, its processes and the ports they listen on', () => {
  show({ profileNames: new Map([[4, 'Work']]), computer: 'build-box', status: 'permission prompt' })
  screen.getByRole('dialog', { name: 'Details of shop' })
  screen.getByText('idle · permission prompt · build-box', { exact: false })
  expect(within(group('Launch')).getByText('Work')).toBeTruthy()
  expect(group('Launch').textContent).toContain('C:\\agents\\reviewer.md')
  expect(group('Launch').textContent).toContain('floti-browser · disallowed Bash(rm:*)')
  expect(group('Command line').textContent).toContain('claude -n shop')
  expect(within(group('Processes')).getAllByRole('listitem').map((row) => row.textContent)).toEqual([
    'claude.exe300claude',
    'node.exe301:5173command line not readable'
  ])
  expect(group('Ports').textContent).toContain('5173')
  expect(group('Ports').textContent).toContain('0.0.0.0')
})

it('says Unknown where they could not be read, and never that there are none', () => {
  show({ resources: null })
  expect(group('Ports').textContent).toContain('Unknown')
  expect(group('Processes').textContent).toContain('Unknown')
})

it('says there are none only when it looked', () => {
  show({ resources: { ...RESOURCES, processes: RESOURCES.processes!.slice(0, 1), ports: [] } })
  expect(screen.queryByText('Unknown')).toBeNull()
  expect(group('Ports').textContent).toContain('No process in this session is listening on a port.')
  expect(group('Processes').textContent).toContain('Only the session itself was running')
})

it('leaves processes and ports out of one that ended, and has what it was launched as', () => {
  show({ record: { ...RECORD, status: 'exited' }, state: 'ended' })
  expect(group('Launch')).toBeTruthy()
  expect(screen.queryByRole('region', { name: 'Ports' })).toBeNull()
})

it('opens a port of another computer’s session, says where it is forwarded, and why it could not be', async () => {
  const onOpen = vi.fn()
  show({ forwards: { forwarded: new Map([[5173, 41000]]), problem: 'The port is in use.', onOpen } })
  expect(group('Ports').textContent).toContain('localhost:41000')
  expect(screen.getByRole('alert').textContent).toBe('The port is in use.')
  await userEvent.click(screen.getByRole('button', { name: 'Open port 5173 in browser' }))
  expect(onOpen).toHaveBeenCalledWith(5173)
})

it('has what is known of a session outside Floti', () => {
  show({ record: null, live: LIVE, resources: null })
  screen.getByText('idle · outside Floti')
  screen.getByText('5100')
  screen.getByText('C:\\work\\api')
  expect(screen.queryByRole('region', { name: 'Ports' })).toBeNull()
})

it('opens and stops a session in the background, and says why one could not be', async () => {
  const live: LiveSession = { ...LIVE, background: { backend: 'claude-code', jobId: 'j1', attached: false } }
  const [onOpenBackground, onStopBackground] = [vi.fn(() => Promise.resolve()), vi.fn(() => Promise.reject(new Error('Not found.')))]
  show({ record: null, live, resources: null, onOpenBackground, onStopBackground })
  await userEvent.click(screen.getByRole('button', { name: 'Open api' }))
  expect(onOpenBackground).toHaveBeenCalledWith(live)
  await userEvent.click(screen.getByRole('button', { name: 'Stop api' }))
  expect((await screen.findByRole('alert')).textContent).toBe('Not found.')
})

it('has the keyboard, and closes on Escape', async () => {
  const { onDismiss } = show()
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Close' }))
  await userEvent.keyboard('{Escape}')
  expect(onDismiss).toHaveBeenCalledOnce()
})

it('gives the keyboard to its facts, so no button is marked before Tab is pressed', async () => {
  render(<SessionDetails record={RECORD} live={null} state="idle" resources={null} onDismiss={vi.fn()} />)
  const facts = document.querySelector('[data-details-body]')
  expect(document.activeElement).toBe(facts)
  await userEvent.tab({ shift: true })
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Close' }))
})
