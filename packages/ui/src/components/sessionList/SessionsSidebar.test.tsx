import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { HostLineProps } from './HostLine'
import { SessionsSidebar, type SessionsSidebarProps } from './SessionsSidebar'
import type { SidebarGroup, SidebarSession } from './types'

const session = (over: Partial<SidebarSession> = {}): SidebarSession => ({
  host: 'local', id: 'session:1', name: 'payroll', project: 'floti', computer: null, kind: 'agent', backend: 'claude-code',
  state: 'idle', note: 'idle', hint: '', outside: false, ended: false, away: false, shown: null, asks: [], drag: null, ...over
})
const group: SidebarGroup = { host: 'local', id: 'g1', name: 'Release', computer: null, sessions: 2, needsYou: false, shown: false, away: false }
const box = (over: Partial<HostLineProps> = {}): HostLineProps => ({
  id: 'h1', name: 'build-box', phase: { kind: 'live' }, floti: null, onReconnect: vi.fn(), onRelist: vi.fn(), onUpdateFloti: vi.fn(), ...over
})
function show(over: Partial<SessionsSidebarProps> = {}): SessionsSidebarProps {
  const props: SessionsSidebarProps = {
    groups: [group], onOpenGroup: vi.fn(), onAddGroup: undefined, sessions: [session()], onOpen: vi.fn(), onAnswer: vi.fn(),
    onClose: vi.fn(), onHistory: vi.fn(), onDragging: vi.fn(), noticeActions: { onAllowMore: vi.fn(), onSettings: vi.fn(), onDismiss: vi.fn() },
    local: { name: 'This PC', phase: { kind: 'live' }, onRelist: vi.fn() }, hosts: [], onAddHost: vi.fn(), onNewSession: vi.fn(), ...over
  }
  render(<SessionsSidebar {...props} />)
  return props
}

describe('SessionsSidebar', () => {
  it('lists the groups, then the sessions, and the filter narrows both', async () => {
    const props = show()
    await userEvent.click(screen.getByRole('button', { name: /Release/ }))
    expect(props.onOpenGroup).toHaveBeenCalledWith('local', 'g1')
    const filter = screen.getByRole('textbox', { name: 'Find group or session' })
    await userEvent.type(filter, 'payroll')
    expect(screen.queryByText('Release')).toBeNull()
    expect(screen.getByText('payroll')).toBeTruthy()
    await userEvent.type(filter, 'x')
    expect(screen.getByText('No match.')).toBeTruthy()
  })

  it('says there are no sessions only once this PC has listed them', async () => {
    const props = show({ groups: [], sessions: [] })
    await userEvent.click(screen.getByRole('button', { name: /New session/ }))
    expect(props.onNewSession).toHaveBeenCalled()
  })

  it.each([
    [{ kind: 'loading' } as const, 'Loading sessions…'],
    [{ kind: 'updating' } as const, 'Updating the host on This PC…'],
    [{ kind: 'waiting' } as const, 'Waiting for the host on This PC…'],
    [{ kind: 'connecting', note: 'Starting the host…' } as const, 'Starting the host…']
  ])('says how this PC stands before that: %o', (phase, text) => {
    show({ sessions: [], local: { name: 'This PC', phase, onRelist: vi.fn() } })
    expect(screen.getByText(text)).toBeTruthy()
    expect(screen.queryByText('No sessions yet')).toBeNull()
  })

  it('says Unknown with Try again when this PC’s sessions could not be listed', async () => {
    const onRelist = vi.fn()
    show({ sessions: [], local: { name: 'This PC', phase: { kind: 'unknown', reason: 'Timed out.' }, onRelist } })
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }))
    expect(onRelist).toHaveBeenCalled()
  })

  it('has no line for a computer that is live and current, and ends with Add a host', async () => {
    const props = show({ hosts: [box()] })
    expect(screen.queryByText('build-box')).toBeNull()
    await userEvent.click(screen.getByRole('button', { name: 'Add a host' }))
    expect(props.onAddHost).toHaveBeenCalled()
  })

  it('says why a computer cannot be reached and what its link last wrote, with Try again only where Floti keeps trying', async () => {
    const failure = { reason: 'Can’t reach build-box', lastLine: 'ssh: timed out', retrying: true }
    const reached = box({ phase: { kind: 'unreachable', failure } })
    show({ hosts: [reached, box({ id: 'h2', name: 'old-box', phase: { kind: 'unreachable', failure: { reason: 'Its key changed', retrying: false } } })] })
    const line = within(screen.getByRole('region', { name: 'build-box' }))
    expect(line.getByText('Can’t reach build-box.')).toBeTruthy()
    expect(line.getByText('ssh: timed out')).toBeTruthy()
    await userEvent.click(line.getByRole('button', { name: 'Try again' }))
    expect(reached.onReconnect).toHaveBeenCalled()
    expect(within(screen.getByRole('region', { name: 'old-box' })).queryByRole('button')).toBeNull()
  })

  it('offers the update of an older host, and none for a newer one', async () => {
    const older = box({ floti: { verdict: 'older', host: '3.4.0', client: '3.5.0' } as HostLineProps['floti'] })
    show({ hosts: [older, box({ id: 'h2', name: 'new-box', floti: { verdict: 'newer', host: '3.6.0', client: '3.5.0' } as HostLineProps['floti'] })] })
    await userEvent.click(screen.getByRole('button', { name: /Update available/ }))
    expect(older.onUpdateFloti).toHaveBeenCalled()
    expect(screen.getByText('Host is newer').tagName).toBe('SPAN')
  })

  it('offers Add a host in its right-click menu while this PC is the only one', async () => {
    const props = show()
    await userEvent.pointer({ keys: '[MouseRight]', target: screen.getByRole('navigation') })
    await userEvent.click(screen.getByRole('menuitem', { name: 'Add a host…' }))
    expect(props.onAddHost).toHaveBeenCalled()
  })
})
