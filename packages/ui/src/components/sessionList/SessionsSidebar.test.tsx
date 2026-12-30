import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { PANEL_MIME } from '../panels/usePanelDrag'
import type { HostLineProps } from './HostLine'
import { SessionsSidebar, type SessionsSidebarProps } from './SessionsSidebar'
import type { SidebarGroup, SidebarSession } from './types'

const session = (over: Partial<SidebarSession> = {}): SidebarSession => ({
  host: 'local', id: 'session:1', name: 'payroll', project: 'floti', computer: null, kind: 'agent', backend: 'claude-code',
  state: 'idle', note: 'idle', hint: '', outside: false, ended: false, away: false, shown: null, asks: [], drag: null, ...over
})
const group: SidebarGroup = { host: 'local', id: 'g1', name: 'Release', computer: null, sessions: 2, panels: 3, rows: [], ended: [], layout: [], needsYou: false, shown: false, away: false }
const box = (over: Partial<HostLineProps> = {}): HostLineProps => ({
  id: 'h1', name: 'build-box', phase: { kind: 'live' }, floti: null, onReconnect: vi.fn(), onRelist: vi.fn(), onUpdateFloti: vi.fn(), ...over
})
function show(over: Partial<SessionsSidebarProps> = {}): SessionsSidebarProps {
  const props: SessionsSidebarProps = {
    groups: [group], onOpenGroup: vi.fn(), onAddGroup: vi.fn(), onTakeOut: vi.fn(), takesDragged: () => false, onDropIn: vi.fn(), groupMenus: { onRename: vi.fn(), onResume: vi.fn(), onRemove: vi.fn() },
    menus: { entriesOf: () => [{ kind: 'item', id: 'rename', label: 'Rename' }, { kind: 'item', id: 'end-session', label: 'End session' }], onSelect: vi.fn(), onRename: vi.fn() }, sessions: [session()], onOpen: vi.fn(), onOpenBeside: vi.fn(), onAnswer: vi.fn(),
    onClose: vi.fn(), onHistory: vi.fn(), onDragging: vi.fn(), noticeActions: { onAllowMore: vi.fn(), onSettings: vi.fn(), onDismiss: vi.fn() },
    local: { name: 'This PC', phase: { kind: 'live' }, onRelist: vi.fn() }, outsideUnread: null, hosts: [], onAddHost: vi.fn(), onNewSession: vi.fn(), ...over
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

  it('has a group’s sessions under its name, which open it there, are found by name, and have its menu', async () => {
    const [imports, labels] = [session({ id: 'session:2', name: 'imports', project: '' }), session({ id: 'session:3', name: 'labels', project: '' })]
    const props = show({ groups: [{ ...group, rows: [imports, labels] }] })
    const under = within(screen.getByRole('list', { name: 'Sessions of Release' }))
    await userEvent.click(under.getByRole('button', { name: /^labels/ }))
    expect(props.onOpen).toHaveBeenCalledWith('local', 'session:3', 'g1')
    await userEvent.pointer({ keys: '[MouseRight]', target: under.getByRole('button', { name: /^imports/ }) })
    await userEvent.click(screen.getByRole('menuitem', { name: 'End session' }))
    expect(props.menus.onSelect).toHaveBeenCalledWith('local', 'session:2', 'end-session', 'g1')
    await userEvent.type(screen.getByRole('textbox', { name: 'Find group or session' }), 'labels')
    expect(screen.getByRole('button', { name: /^Release/ })).toBeTruthy()
    expect(screen.queryByText('imports')).toBeNull()
    expect(screen.getByText('labels')).toBeTruthy()
  })

  it('takes a session out of its group when its row is let go over Sessions', async () => {
    const drag = { name: 'labels', icon: { kind: 'terminal' } } as unknown as NonNullable<SidebarSession['drag']>
    const props = show({ groups: [{ ...group, rows: [session({ id: 'session:3', name: 'labels', drag })] }] })
    const dataTransfer = { setData: vi.fn(), setDragImage: vi.fn(), effectAllowed: '', dropEffect: '', types: [PANEL_MIME], getData: () => 'session:3' }
    expect(screen.queryByText('Take out of group')).toBeNull()
    fireEvent.dragStart(screen.getByRole('button', { name: /^labels/ }), { dataTransfer })
    const target = document.querySelector('[data-sidebar-sessions] [data-drop-target]')!
    // The drag is known once the browser has it.
    await waitFor(() => expect(target.className).toContain('pointer-events-auto'))
    fireEvent.dragOver(target, { dataTransfer })
    fireEvent.drop(target, { dataTransfer })
    expect(props.onTakeOut).toHaveBeenCalledWith('local', 'g1', 'session:3')
  })

  it('puts a session in a group when its row is let go over the group’s name or a row of it, and has no target on one that cannot take it', () => {
    const rows = [session({ id: 'session:3', name: 'labels' })]
    const props = show({ groups: [{ ...group, rows }, { ...group, id: 'g2', name: 'Shop' }], takesDragged: (_, id) => id === 'g1' })
    const dataTransfer = { dropEffect: '', types: [PANEL_MIME], getData: () => 'session:1' }
    expect(document.querySelector('[data-group="g2"] [data-drop-target]')).toBeNull()
    // One place over all of the group.
    const target = document.querySelector('[data-group="g1"] > [data-drop-target]')!
    fireEvent.dragOver(target, { dataTransfer })
    expect(screen.getByText('Add to Release')).toBeTruthy()
    fireEvent.drop(target, { dataTransfer })
    expect(props.onDropIn).toHaveBeenCalledWith('local', 'g1')
    expect(props.onTakeOut).not.toHaveBeenCalled()
  })

  it('says Unknown of the sessions outside Floti while they cannot be read, and reads them again', async () => {
    const onRetry = vi.fn()
    show({ sessions: [], outsideUnread: { reason: 'It is locked.', onRetry } })
    const outside = within(screen.getByRole('region', { name: 'Outside Floti' }))
    expect(outside.getByText('Unknown').title).toContain('It is locked.')
    expect(screen.queryByText('No sessions yet')).toBeNull()
    await userEvent.click(outside.getByRole('button', { name: 'Try again' }))
    expect(onRetry).toHaveBeenCalledOnce()
  })

  it('has Groups with its + while there is no group, and makes one by its name', async () => {
    const props = show({ groups: [] })
    const groups = within(screen.getByRole('region', { name: 'Groups' }))
    expect(groups.getByText('Drag a session beside another')).toBeTruthy()
    await userEvent.click(groups.getByRole('button', { name: 'New group' }))
    await userEvent.keyboard('{Escape}')
    expect(props.onAddGroup).not.toHaveBeenCalled()
    await userEvent.click(groups.getByRole('button', { name: 'New group' }))
    await userEvent.keyboard('Morning{Enter}')
    expect(props.onAddGroup).toHaveBeenCalledWith('Morning')
  })

  it('has a menu on a session’s row, which renames it in place or does what its panel’s does', async () => {
    const props = show()
    const open = () => userEvent.pointer({ keys: '[MouseRight]', target: screen.getByRole('button', { name: /^payroll/ }) })
    await open()
    expect(screen.queryByRole('menuitem', { name: 'Add computer' })).toBeNull()
    await userEvent.click(screen.getByRole('menuitem', { name: 'End session' }))
    expect(props.menus.onSelect).toHaveBeenCalledWith('local', 'session:1', 'end-session', undefined)
    await open()
    await userEvent.click(screen.getByRole('menuitem', { name: 'Rename' }))
    await userEvent.keyboard('costs{Enter}')
    expect(props.menus.onRename).toHaveBeenCalledWith('local', 'session:1', 'costs')
  })

  it('has a menu on a group’s row, with its ended sessions to resume', async () => {
    const props = show({ groups: [{ ...group, sessions: 0, panels: 0, ended: [{ panel: 4, name: 'payroll', backend: null }] }] })
    const row = screen.getByRole('button', { name: 'Release, 1 ended' })
    await userEvent.pointer({ keys: '[MouseRight]', target: row })
    await userEvent.click(screen.getByRole('menuitem', { name: 'Resume payroll' }))
    expect(props.groupMenus.onResume).toHaveBeenCalledWith('local', 'g1', 4)
    await userEvent.pointer({ keys: '[MouseRight]', target: row })
    await userEvent.click(screen.getByRole('menuitem', { name: 'Remove group' }))
    expect(props.groupMenus.onRemove).toHaveBeenCalledWith('local', 'g1')
  })

  it('only opens or removes what was open before there were panels', async () => {
    show({ groups: [{ ...group, loose: true }] })
    await userEvent.pointer({ keys: '[MouseRight]', target: screen.getByRole('button', { name: /^Release/ }) })
    expect(screen.getAllByRole('menuitem').map((item) => item.textContent)).toEqual(['Open', 'Remove group'])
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

  it('has no line for a computer that is live and current, and ends with Add computer', async () => {
    const props = show({ hosts: [box()] })
    expect(screen.queryByText('build-box')).toBeNull()
    await userEvent.click(screen.getByRole('button', { name: 'Add computer' }))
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

  it('offers Add computer in its right-click menu while this PC is the only one', async () => {
    const props = show()
    await userEvent.pointer({ keys: '[MouseRight]', target: screen.getByRole('navigation') })
    await userEvent.click(screen.getByRole('menuitem', { name: 'Add computer' }))
    expect(props.onAddHost).toHaveBeenCalled()
  })
})
