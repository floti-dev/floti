import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { useState } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { overlayOpen } from '../lib/overlay'
import { Rail, type RailItem } from './Rail'

const item = (id: string, extra: Partial<RailItem> = {}): RailItem => ({
  id,
  label: id[0]!.toUpperCase() + id.slice(1),
  icon: <span />,
  kind: 'page',
  current: false,
  onSelect: vi.fn(),
  ...extra
})

const GROUPS = [
  [item('sessions'), item('profiles'), item('files'), item('agents')],
  [item('browser')]
]
const FOOTER = [item('settings', { hideable: false })]

/** The rail as `App` holds it: the hidden set is state the menu's ticks change. */
function Workspace({ initial = [] }: { initial?: string[] }): React.JSX.Element {
  const [hidden, setHidden] = useState(() => new Set(initial))
  return (
    <Rail
      groups={GROUPS}
      footer={FOOTER}
      hidden={hidden}
      onToggleHidden={(id) =>
        setHidden((current) => {
          const next = new Set(current)
          if (!next.delete(id)) next.add(id)
          return next
        })
      }
    />
  )
}

const buttons = (): string[] =>
  within(screen.getByRole('navigation', { name: 'Destinations' }))
    .getAllByRole('button')
    .map((button) => button.getAttribute('data-rail') ?? '')

const spaces = (): number => screen.getByRole('navigation', { name: 'Destinations' }).querySelectorAll('span.h-3').length

describe('Rail', () => {
  it('draws the destinations in the order given, with a space between groups and Settings at the foot', () => {
    render(<Workspace />)
    expect(buttons()).toEqual(['sessions', 'profiles', 'files', 'agents', 'browser', 'settings'])
    expect(spaces()).toBe(1)
  })

  it('lists every destination with a tick on right-click, and an untick hides it until it is ticked again', () => {
    render(<Workspace />)
    fireEvent.contextMenu(screen.getByRole('navigation', { name: 'Destinations' }), { clientX: 20, clientY: 40 })
    const menu = screen.getByRole('menu', { name: 'Show on the rail' })
    const ticks = within(menu).getAllByRole('menuitemcheckbox')
    expect(ticks.map((tick) => tick.textContent)).toEqual([
      'Sessions',
      'Profiles',
      'Files',
      'Agents',
      'Browser',
      'Settings'
    ])
    expect(ticks.every((tick) => tick.getAttribute('aria-checked') === 'true')).toBe(true)
    // A browser tab's native view hides while the menu is up, as for a dialog.
    expect(overlayOpen()).toBe(true)

    fireEvent.click(within(menu).getByRole('menuitemcheckbox', { name: 'Agents' }))
    // Several can be changed in one visit, so the menu stays.
    expect(within(menu).getByRole('menuitemcheckbox', { name: 'Agents' }).getAttribute('aria-checked')).toBe('false')
    expect(buttons()).not.toContain('agents')

    fireEvent.click(within(menu).getByRole('menuitemcheckbox', { name: 'Agents' }))
    expect(buttons()).toContain('agents')

    fireEvent.keyDown(menu, { key: 'Escape' })
    expect(screen.queryByRole('menu')).toBeNull()
    expect(overlayOpen()).toBe(false)
  })

  it('is walked with the keys: the arrows and a typed first letter move the row it marks, and Enter unticks that row', async () => {
    render(<Workspace />)
    fireEvent.contextMenu(screen.getByRole('navigation', { name: 'Destinations' }), { clientX: 20, clientY: 40 })
    const menu = screen.getByRole('menu', { name: 'Show on the rail' })
    // The keys go to the menu itself, which names the row it is on.
    await waitFor(() => expect(document.activeElement).toBe(menu))
    const marked = (): string | null | undefined =>
      document.getElementById(menu.getAttribute('aria-activedescendant') ?? '')?.textContent

    expect(marked()).toBe('Sessions')
    fireEvent.keyDown(menu, { key: 'ArrowDown' })
    expect(marked()).toBe('Profiles')
    fireEvent.keyDown(menu, { key: 'b' })
    expect(marked()).toBe('Browser')

    fireEvent.keyDown(menu, { key: 'Enter' })
    expect(within(menu).getByRole('menuitemcheckbox', { name: 'Browser' }).getAttribute('aria-checked')).toBe('false')
    expect(buttons()).not.toContain('browser')
  })

  it('keeps Settings: ticked, disabled, and a click on it changes nothing', () => {
    render(<Workspace />)
    fireEvent.contextMenu(screen.getByRole('navigation', { name: 'Destinations' }))
    const settings = screen.getByRole('menuitemcheckbox', { name: 'Settings' })
    expect(settings.getAttribute('aria-disabled')).toBe('true')
    fireEvent.click(settings)
    expect(buttons()).toContain('settings')
  })

  it('drops a group’s rule along with its last destination, so two rules never touch', () => {
    render(<Workspace initial={['browser']} />)
    expect(buttons()).toEqual(['sessions', 'profiles', 'files', 'agents', 'settings'])
    expect(spaces()).toBe(0)
  })

  it('closes on a press anywhere else', () => {
    render(<Workspace />)
    fireEvent.contextMenu(screen.getByRole('navigation', { name: 'Destinations' }))
    expect(screen.getByRole('menu')).toBeTruthy()
    fireEvent.pointerDown(document.body)
    expect(screen.queryByRole('menu')).toBeNull()
  })
})

describe('Rail: a count on a destination', () => {
  const rail = (badge: number | null | undefined): HTMLElement => {
    render(<Rail groups={[[item('plugin:sample', { label: 'Sample', kind: 'view', badge })]]} />)
    return screen.getByRole('button', { name: /^Sample/ })
  }

  it('is drawn on the button and said in its name', () => {
    const button = rail(3)
    expect(button.querySelector('[data-rail-badge]')?.textContent).toBe('3')
    expect(button.getAttribute('aria-label')).toBe('Sample, 3')
    // The tooltip stays the destination's name.
    expect(button.getAttribute('title')).toBe('Sample')
  })

  it('stops at 99+, which is as much as the mark can hold', () => {
    expect(rail(1234).querySelector('[data-rail-badge]')?.textContent).toBe('99+')
  })

  it.each([0, null, undefined])('is not drawn for %s', (badge) => {
    const button = rail(badge)
    expect(button.querySelector('[data-rail-badge]')).toBeNull()
    expect(button.getAttribute('aria-label')).toBe('Sample')
  })
})
